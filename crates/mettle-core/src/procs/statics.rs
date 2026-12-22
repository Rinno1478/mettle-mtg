//! The static abilities that change the rules (CR 604.1): skipping the draw
//! step, permanents that don't untap, spells that can't be countered and
//! creatures whose entering triggers nothing (decided 5, 10, 11, 13).

use smallvec::SmallVec;

use mettle_types::CardType;

use crate::card::{EnterFilter, RuleStatic, StaticKinds};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::EffectCtx;
use crate::state::ZoneId;

impl Game {
    /// Decided 5: the rule statics of the battlefield, in battlefield order
    /// and, within a permanent, printed order, whose condition is true now.
    /// `(source, its controller, what it says)`. A game whose cards have no
    /// such ability reads nothing.
    pub(crate) fn rule_statics(&self) -> SmallVec<[(ObjectId, PlayerId, &RuleStatic); 4]> {
        let mut found = SmallVec::new();
        if self.runtime().cards().static_kinds() == StaticKinds::default() {
            return found;
        }
        let active = self.state().turn().active();
        for &id in self.state().zone(ZoneId::Battlefield) {
            let (Some(o), Some(c)) = (self.state().object(id), self.chars(id)) else {
                continue;
            };
            let controller = o.controller();
            // "During your turn" (decided 5).
            found.extend(
                c.statics()
                    .iter()
                    .filter(|s| !s.your_turn || controller == active)
                    .map(|s| (id, controller, &s.rule)),
            );
        }
        found
    }

    /// The context a static ability's filters are judged in: its
    /// controller is "you" and its source "this". `matches` reads only those
    /// two, so any ability of the source stands for the static.
    fn static_ctx(&self, source: ObjectId, controller: PlayerId) -> Option<EffectCtx> {
        let c = self.chars(source)?;
        let slot = c.statics().first()?.slot;
        Some(EffectCtx::new(source, controller, c.ability(slot)))
    }

    /// CR 614.10: whether `p`'s draw step is skipped. Only the statics
    /// without a condition count (M8; `lower` refuses the others).
    pub(crate) fn skips_draw(&self, p: PlayerId) -> bool {
        self.runtime().cards().static_kinds().has(StaticKinds::SKIP_DRAW)
            && self.rule_statics().iter().any(
                |(_, controller, rule)| matches!(rule, RuleStatic::SkipDraw { who } if who.holds(*controller, p)),
            )
    }

    /// CR 502.3: the permanents that don't untap during their controller's
    /// untap step: the source of "this doesn't untap", and the battlefield's
    /// permanents a filter names, judged with the static's controller as
    /// "you" and its source as "this" (M8).
    pub(crate) fn untap_exempt(&self) -> SmallVec<[ObjectId; 4]> {
        let mut exempt = SmallVec::new();
        if !self
            .runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::DOESNT_UNTAP)
        {
            return exempt;
        }
        for (source, controller, rule) in self.rule_statics() {
            let Some(ctx) = self.static_ctx(source, controller) else {
                continue;
            };
            match rule {
                RuleStatic::DoesntUntap(EnterFilter::This) => exempt.push(source),
                RuleStatic::DoesntUntap(EnterFilter::Other(f)) => exempt.extend(
                    self.state()
                        .zone(ZoneId::Battlefield)
                        .iter()
                        .copied()
                        .filter(|id| self.matches(f, *id, controller, Some(&ctx))),
                ),
                _ => {}
            }
        }
        exempt
    }

    /// CR 604.1: whether abilities that trigger on `entered` entering do:
    /// not if it is a creature now and a permanent says creatures entering
    /// don't cause abilities to trigger, whoever controls either (M11).
    pub(crate) fn entering_triggers(&self, entered: ObjectId) -> bool {
        if !self
            .runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::NO_ENTER_TRIGGERS)
        {
            return true;
        }
        !self
            .chars(entered)
            .is_some_and(|c| c.has_type(CardType::Creature))
            || !self
                .rule_statics()
                .iter()
                .any(|(_, _, rule)| matches!(rule, RuleStatic::CreaturesEnteringDontTrigger))
    }

    /// CR 113.6g: whether the spell on the stack can't be countered, by its
    /// own definition.
    pub(crate) fn cant_be_countered(&self, spell: ObjectId) -> bool {
        self.chars(spell).is_some_and(|c| {
            c.statics()
                .iter()
                .any(|s| matches!(s.rule, RuleStatic::CantBeCountered))
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{GameObject, Step, ZoneId};
    use crate::testing::{
        FOREST, ISLAND, MOUNTAIN, MURDER, PLAINS, SWAMP, WALL, cast, choose, def_e4c, e4c,
        main_phase_in, pass_until, pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    /// P1's first main phase in an E4c game of two decks of Murder.
    fn game() -> Game {
        main_phase_in(e4c(), 2, vec![MURDER; 20])
    }

    /// `p` has priority in `step` of turn `turn`.
    fn at(g: &Game, turn: u32, step: Step) -> bool {
        g.state().turn().number() == turn
            && g.state().turn().step() == step
            && g.pending().is_some_and(|d| d.kind.tag() == "Priority")
    }

    fn draw_steps(g: &Game, from: usize) -> usize {
        g.events()[from..]
            .iter()
            .filter(|e| matches!(e, Event::StepBegan { step: Step::Draw }))
            .count()
    }

    fn drew(g: &Game, p: PlayerId) -> usize {
        g.events()
            .iter()
            .filter(|e| matches!(e, Event::Drew { player, .. } if *player == p))
            .count()
    }

    fn hand(g: &Game, p: PlayerId) -> usize {
        g.state().zone(ZoneId::Hand(p)).len()
    }

    fn countered(g: &Game) -> bool {
        g.events()
            .iter()
            .any(|e| matches!(e, Event::Countered { .. }))
    }

    fn triggered(g: &Game) -> bool {
        g.events()
            .iter()
            .any(|e| matches!(e, Event::Triggered { .. }))
    }

    #[test] // CR 614.10
    fn abstainer_skips_the_draw_step() {
        let mut g = game();
        let (start, hand1) = (g.events().len(), hand(&g, P1));
        put(&mut g, def_e4c("Test Abstainer"), P1, ZoneId::Battlefield);
        let drew2 = drew(&g, P2);
        pass_until(&mut g, |g| at(g, 3, Step::PrecombatMain));
        // Only P2's draw step (`who: you`) came; P1's turn 3 had none.
        assert_eq!(draw_steps(&g, start), 1);
        assert_eq!(drew(&g, P2), drew2 + 1);
        assert_eq!(hand(&g, P1), hand1);
        assert!(
            !g.events()[start..]
                .iter()
                .any(|e| matches!(e, Event::Drew { player, .. } if *player == P1))
        );
    }

    #[test] // CR 614.10
    fn a_skip_waits_for_the_next_draw_step() {
        let mut g = game();
        pass_until(&mut g, |g| at(g, 3, Step::Draw));
        let hand_then = hand(&g, P1);
        // Ruling R6: an enchantment can't be cast now; it is put there.
        put(&mut g, def_e4c("Test Abstainer"), P1, ZoneId::Battlefield);
        assert!(at(&g, 3, Step::Draw));
        let start = g.events().len();
        pass_until(&mut g, |g| at(g, 3, Step::PrecombatMain));
        assert_eq!(draw_steps(&g, start), 0);
        assert_eq!(hand(&g, P1), hand_then);
        // The next one of P1's is skipped: only P2's turn 4 has a draw step.
        pass_until(&mut g, |g| at(g, 5, Step::PrecombatMain));
        assert_eq!(draw_steps(&g, start), 1);
    }

    #[test] // CR 502.3
    fn vault_stays_tapped() {
        let mut g = game();
        let vault = put(&mut g, def_e4c("Test Vault"), P1, ZoneId::Battlefield);
        let land = put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        g.state_mut().set_tapped(vault, true);
        g.state_mut().set_tapped(land, true);
        let start = g.events().len();
        pass_until(&mut g, |g| at(g, 3, Step::Upkeep));
        let tapped = |id: ObjectId| g.state().object(id).map(GameObject::tapped);
        assert_eq!((tapped(land), tapped(vault)), (Some(false), Some(true)));
        let untapped = |id: ObjectId| g.events()[start..].contains(&Event::Untapped { object: id });
        assert!(untapped(land));
        assert!(!untapped(vault));
    }

    /// P1 casts Test Decay at P2's Test Wall; P2 answers with `answer` (a
    /// card of P2's hand and the lands to cast it) aimed at Decay. P1 has
    /// `spare` lands besides the Swamp and the Forest Decay costs.
    fn decay_answered(
        answer: &str,
        p2_lands: &[crate::ids::DefId],
        spare: &[crate::ids::DefId],
    ) -> Game {
        let mut g = game();
        put(&mut g, def_e4c("Test Decay"), P1, ZoneId::Hand(P1));
        for land in [SWAMP, FOREST].iter().chain(spare) {
            put(&mut g, *land, P1, ZoneId::Battlefield);
        }
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        put(&mut g, def_e4c(answer), P2, ZoneId::Hand(P2));
        for land in p2_lands {
            put(&mut g, *land, P2, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Decay", &["Target Test Wall (P2)"]);
        choose(&mut g, "Pass");
        cast(&mut g, answer, &["Target Test Decay"]);
        g
    }

    #[test] // CR 113.6g, CR 101.2
    fn decay_cannot_be_countered() {
        let mut g = decay_answered("Test Counterspell", &[ISLAND, ISLAND], &[]);
        pass_until_resolved(&mut g);
        assert!(!countered(&g));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Decay"]);
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P2)),
            ["Test Counterspell", "Test Wall"]
        );
        assert!(g.state().stack().is_empty());
    }

    #[test] // CR 118.12a, CR 113.6g
    fn decay_still_asks_the_unless_payment() {
        let mut g = decay_answered("Test Pierce", &[ISLAND], &[PLAINS, PLAINS]);
        pass_until_resolved(&mut g);
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.kind.tag(), d.player), ("Optional", P1));
        assert_eq!(g.option_labels(), ["Don't pay", "Pay"]);
        choose(&mut g, "Don't pay");
        pass_until_resolved(&mut g);
        assert!(!countered(&g));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Decay"]);
        assert_eq!(
            zone_names(&g, ZoneId::Graveyard(P2)),
            ["Test Pierce", "Test Wall"]
        );
    }

    /// P1 casts Test Herald (a creature that triggers as it enters) with
    /// Test Orb on the battlefield of `orb`, if anyone's.
    fn herald_with_orb(orb: Option<PlayerId>) -> Game {
        let mut g = game();
        if let Some(p) = orb {
            put(&mut g, def_e4c("Test Orb"), p, ZoneId::Battlefield);
        }
        put(&mut g, def_e4c("Test Herald"), P1, ZoneId::Hand(P1));
        for _ in 0..3 {
            put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        }
        cast(&mut g, "Test Herald", &[]);
        pass_until_resolved(&mut g);
        g
    }

    #[test] // CR 604.1, CR 603.6a
    fn orb_stops_creature_enters_triggers() {
        for orb in [Some(P1), Some(P2)] {
            let g = herald_with_orb(orb);
            assert_eq!(
                zone_names(&g, ZoneId::Battlefield)
                    .last()
                    .map(String::as_str),
                Some("Test Herald")
            );
            assert!(!triggered(&g), "{orb:?}");
        }
        assert!(triggered(&herald_with_orb(None)));
    }

    /// The objects of the `TokenCreated` events after `from`, in order.
    fn tokens_after(g: &Game, from: usize) -> Vec<ObjectId> {
        g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::TokenCreated { object, .. } => Some(*object),
                _ => None,
            })
            .collect()
    }

    #[test] // CR 604.1
    fn entering_triggers_looks_at_the_entered_object() {
        for orb in [true, false] {
            let mut g = game();
            if orb {
                put(&mut g, def_e4c("Test Orb"), P2, ZoneId::Battlefield);
            }
            put(&mut g, def_e4c("Test Vault"), P2, ZoneId::Battlefield);
            put(&mut g, def_e4c("Test Beast Gift"), P1, ZoneId::Hand(P1));
            put(&mut g, def_e4c("Test Treasure Maker"), P1, ZoneId::Hand(P1));
            for land in [FOREST, MOUNTAIN, MOUNTAIN] {
                put(&mut g, land, P1, ZoneId::Battlefield);
            }
            let start = g.events().len();
            cast(&mut g, "Test Beast Gift", &["Target Test Vault (P2)"]);
            pass_until_resolved(&mut g);
            let beast = tokens_after(&g, start);
            let start = g.events().len();
            cast(&mut g, "Test Treasure Maker", &[]);
            pass_until_resolved(&mut g);
            let treasures = tokens_after(&g, start);
            assert_eq!((beast.len(), treasures.len()), (1, 2));
            // A creature token enters as a creature; a Treasure does not.
            assert_eq!(g.entering_triggers(beast[0]), !orb, "orb: {orb}");
            assert!(treasures.iter().all(|t| g.entering_triggers(*t)));
        }
    }
}
