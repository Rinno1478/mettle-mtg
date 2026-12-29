//! The static abilities that change the rules (CR 604.1): skipping the draw
//! step, permanents that don't untap, spells that can't be countered and
//! creatures whose entering triggers nothing (decided 5, 10, 11, 13). And
//! the rules a player has, from effects or from static abilities (plan E4e,
//! decided 3).

use smallvec::SmallVec;

use mettle_types::CardType;

use crate::card::{EnterFilter, RuleStatic, StaticKinds};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::EffectCtx;
use crate::state::{GameObject, PlayerRule, PlayerState, RuleEnd, ZoneId};

impl Game {
    /// Design §5.4: the one player-rule query. Effects first, then the static
    /// abilities of the battlefield list (CR 119.7, 119.8, 702.16j).
    pub(crate) fn player_rule(&self, p: PlayerId, rule: PlayerRule) -> bool {
        self.state().player(p).is_some_and(|s| s.has_rule(rule))
            || self
                .runtime()
                .cards()
                .static_kinds()
                .has(StaticKinds::PLAYER_RULES)
                && self.rule_statics().iter().any(|(_, controller, s)| {
                    matches!(s, RuleStatic::Player { who, rule: r }
                        if *r == rule && who.holds(*controller, p))
                })
    }

    /// CR 119.4, 119.8: `n <= 0`, or life at least `n` and life can change.
    pub(crate) fn can_pay_life(&self, p: PlayerId, n: i64) -> bool {
        n <= 0
            || self.state().player(p).map_or(0, PlayerState::life) >= n
                && !self.player_rule(p, PlayerRule::LifeCantChange)
    }

    /// CR 611.2a, CR 514.2: every player's rules that last until `end` end.
    pub(crate) fn end_player_rules(&mut self, end: RuleEnd) {
        for p in self.state().seats() {
            self.state_mut().player_mut(p).end_rules(|e| e == end);
        }
    }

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

    /// CR 723.2, 723.5: the permanent, and its controller, that controls
    /// `searcher`'s search: the latest by timestamp among those an opponent
    /// of the searcher controls (P11).
    pub(crate) fn search_controller(&self, searcher: PlayerId) -> Option<(ObjectId, PlayerId)> {
        let kinds = self.runtime().cards().static_kinds();
        if !kinds.has(StaticKinds::SEARCH_CONTROL) {
            return None;
        }
        self.rule_statics()
            .into_iter()
            .filter(|(_, controller, rule)| {
                matches!(rule, RuleStatic::ControlSearches) && *controller != searcher
            })
            .max_by_key(|(source, ..)| self.state().object(*source).map(GameObject::timestamp))
            .map(|(source, controller, _)| (source, controller))
    }

    /// CR 607.2a, 609.4b: who may play the exiled `card`, and whether mana of
    /// any color pays for it (P12): the controller of the first permanent with
    /// "you may play those cards" that remembers it, under any name.
    pub(crate) fn exile_permission(&self, card: ObjectId) -> Option<(PlayerId, bool)> {
        if !self
            .runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::PLAY_EXILED)
            || self.state().links().is_empty()
            || self.state().zone_of(card) != Some(ZoneId::Exile)
        {
            return None;
        }
        self.rule_statics()
            .into_iter()
            .find_map(|(source, controller, rule)| {
                let RuleStatic::PlayExiled { any_color } = rule else {
                    return None;
                };
                self.state()
                    .links()
                    .holds(source, card)
                    .then_some((controller, *any_color))
            })
    }

    /// The context a static ability's filters are judged in: its
    /// controller is "you" and its source "this". `matches` reads only those
    /// two, so any ability of the source stands for the static.
    fn static_ctx(&self, source: ObjectId, controller: PlayerId) -> Option<EffectCtx> {
        let c = self.chars(source)?;
        let slot = c.statics().first()?.slot;
        Some(EffectCtx::new(source, controller, c.ability(slot)))
    }

    /// CR 101.2, CR 601.3: the source of the first static ability that
    /// stops `p` casting `card`, if any (M10). `who` is read from the static's
    /// controller; the spell filter is judged as for the other statics.
    pub(crate) fn cast_blocker(&self, p: PlayerId, card: ObjectId) -> Option<ObjectId> {
        if !self
            .runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::CANT_CAST)
        {
            return None;
        }
        self.rule_statics()
            .into_iter()
            .find_map(|(source, controller, rule)| {
                let RuleStatic::CantCast { who, spells } = rule else {
                    return None;
                };
                let ctx = self.static_ctx(source, controller)?;
                (who.holds(controller, p) && self.matches(spells, card, controller, Some(&ctx)))
                    .then_some(source)
            })
    }

    /// CR 101.2: the source of the first static ability that stops `p`
    /// activating abilities of `source`, if any (M10). Only battlefield
    /// permanents are judged (CR 109.2, decided 12): a card in hand is never
    /// blocked.
    pub(crate) fn activation_blocker(&self, p: PlayerId, source: ObjectId) -> Option<ObjectId> {
        if !self
            .runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::CANT_ACTIVATE)
            || self.state().zone_of(source) != Some(ZoneId::Battlefield)
        {
            return None;
        }
        self.rule_statics()
            .into_iter()
            .find_map(|(blocker, controller, rule)| {
                let RuleStatic::CantActivate { who, sources } = rule else {
                    return None;
                };
                let ctx = self.static_ctx(blocker, controller)?;
                (who.holds(controller, p) && self.matches(sources, source, controller, Some(&ctx)))
                    .then_some(blocker)
            })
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

    /// The one judge of whether the spell on the stack can't be countered
    /// (CR 101.2): by its own definition (CR 113.6g), or because mana spent
    /// on it said so (CR 106.6; decided 7 of plan E4g). The spell's own
    /// item is read, not an ability of it above it.
    pub(crate) fn cant_be_countered(&self, spell: ObjectId) -> bool {
        self.chars(spell).is_some_and(|c| {
            c.statics()
                .iter()
                .any(|s| matches!(s.rule, RuleStatic::CantBeCountered))
        }) || self
            .state()
            .stack()
            .iter()
            .any(|i| i.is_spell() && i.object() == spell && i.uncounterable())
    }
}

#[cfg(test)]
mod tests {
    use crate::card::AbilitySlot;
    use crate::decision::Action;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::priority::Refusal;
    use crate::state::{GameObject, PlayerRule, RuleEnd, Step, ZoneId};
    use crate::testing::{
        FOREST, ISLAND, MOUNTAIN, MURDER, PLAINS, SWAMP, WALL, cast, choose, def_e4c, def_e4e, e4c,
        e4c_with, e4e, e4e_with, main_phase_in, pass_until, pass_until_resolved, put, ready,
        zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);
    const BOTH: [PlayerRule; 2] = [
        PlayerRule::LifeCantChange,
        PlayerRule::ProtectionFromEverything,
    ];

    fn has_both(g: &Game, p: PlayerId) -> [bool; 2] {
        BOTH.map(|rule| g.player_rule(p, rule))
    }

    fn effect_rule(g: &Game, p: PlayerId, rule: PlayerRule) -> bool {
        g.state().player(p).is_some_and(|s| s.has_rule(rule))
    }

    fn give_rule(g: &mut Game, p: PlayerId, rule: PlayerRule, end: RuleEnd) {
        g.state_mut().player_mut(p).add_rule(rule, end);
        g.ask_again();
    }

    fn offers(g: &Game, label: &str) -> bool {
        g.option_labels().iter().any(|l| l == label)
    }

    #[test] // CR 611.2a, CR 702.26, CR 119.7, CR 702.16j
    fn shelter_shields_its_caster_until_their_next_turn() {
        let mut g = main_phase_in(e4e(), 3, vec![MURDER; 20]);
        let plains = put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        let bear = put(&mut g, def_e4e("Test Bear"), P1, ZoneId::Battlefield);
        put(&mut g, def_e4e("Test Shelter"), P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Shelter", &[]);
        pass_until_resolved(&mut g);
        let out: Vec<ObjectId> = g.state().phased_out().iter().map(|p| p.id).collect();
        assert_eq!(out, [plains, bear]);
        assert!(g.state().zone(ZoneId::Battlefield).is_empty());
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Shelter"]);
        assert_eq!(has_both(&g, P1), [true, true]);
        assert_eq!(has_both(&g, P2), [false, false]);
        // Through the turns of P2 and P3.
        while g.state().turn().number() < 4 {
            assert_eq!(has_both(&g, P1), [true, true]);
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
        // P1's untap step has begun and gone (CR 502.4: no priority in it).
        assert_eq!(g.state().turn().step(), Step::Upkeep);
        assert_eq!(has_both(&g, P1), [false, false]);
        assert_eq!(g.state().zone(ZoneId::Battlefield), [plains, bear]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 514.2
    fn end_of_turn_rules_end_in_cleanup() {
        let prayer = "- name: Test Ward Prayer\n  cost: \"{W}\"\n  types: Instant\n  abilities:\n    - spell: { effect: { player_rule: { who: you, rule: life_cant_change, until_end_of_turn: true } } }\n";
        let pool = e4e_with(prayer);
        let card = pool
            .by_name("Test Ward Prayer")
            .unwrap_or_else(|| panic!("no card"));
        let mut g = main_phase_in(pool, 2, vec![MURDER; 20]);
        put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        put(&mut g, card, P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Ward Prayer", &[]);
        pass_until_resolved(&mut g);
        give_rule(
            &mut g,
            P1,
            PlayerRule::ProtectionFromEverything,
            RuleEnd::NextTurnOf(P1),
        );
        pass_until(&mut g, |g| g.state().turn().step() == Step::End);
        assert_eq!(has_both(&g, P1), [true, true]);
        pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(has_both(&g, P1), [false, true]);
    }

    #[test] // CR 604.1 (design 5.4, decided 3)
    fn a_static_player_rule_works() {
        let pool = e4e_with(
            "- name: Test Ward Stone\n  cost: \"{1}\"\n  types: Artifact\n  abilities:\n    - static: { effect: { player_rule: { who: you, rule: protection_from_everything } } }\n",
        );
        let card = pool
            .by_name("Test Ward Stone")
            .unwrap_or_else(|| panic!("no card"));
        let mut g = main_phase_in(pool, 2, vec![MURDER; 20]);
        assert_eq!(has_both(&g, P1), [false, false]);
        let stone = put(&mut g, card, P1, ZoneId::Battlefield);
        assert_eq!(has_both(&g, P1), [false, true]);
        assert_eq!(has_both(&g, P2), [false, false]);
        g.phase_out_all(&[stone]);
        assert_eq!(has_both(&g, P1), [false, false]);
    }

    #[test] // CR 800.4a
    fn a_leaving_players_rules_are_cleared() {
        let mut g = main_phase_in(e4e(), 3, vec![MURDER; 20]);
        for p in [P2, P3] {
            give_rule(
                &mut g,
                p,
                PlayerRule::LifeCantChange,
                RuleEnd::NextTurnOf(p),
            );
        }
        assert!(g.concede(P2));
        assert!(!effect_rule(&g, P2, PlayerRule::LifeCantChange));
        assert!(effect_rule(&g, P3, PlayerRule::LifeCantChange));
    }

    #[test] // CR 119.4, CR 119.8
    fn paying_life_is_refused_while_life_cannot_change() {
        let pool = e4e_with(
            "- name: Test Blood Well\n  cost: \"{1}\"\n  types: Artifact\n  abilities:\n    - activated: { cost: [{ pay_life: 1 }], effect: { draw: { who: you, amount: 1 } } }\n",
        );
        let def = |name: &str| pool.by_name(name).unwrap_or_else(|| panic!("no {name}"));
        let (well, will, probe, bolt) = (
            def("Test Blood Well"),
            def("Test Will"),
            def("Test Probe"),
            def("Test Bolt"),
        );
        // A sorcery needs an empty stack and a counterspell a spell on it,
        // so two tables: P1, who has no land, with the Well in play.
        let table = |spell_on_stack: bool| {
            let mut g = main_phase_in(pool.clone(), 2, vec![MURDER; 20]);
            put(&mut g, well, P1, ZoneId::Battlefield);
            if spell_on_stack {
                // Two blue cards, so that each Will has the other to exile.
                put(&mut g, will, P1, ZoneId::Hand(P1));
                put(&mut g, will, P1, ZoneId::Hand(P1));
                put(&mut g, bolt, P2, ZoneId::Stack);
            } else {
                put(&mut g, probe, P1, ZoneId::Hand(P1));
            }
            g
        };
        let well_ability = "Activate Test Blood Well ability 1";
        for (spell_on_stack, offered) in [
            (false, ["Cast Test Probe", well_ability]),
            (true, ["Cast Test Will", well_ability]),
        ] {
            let mut g = table(spell_on_stack);
            for label in offered {
                assert!(offers(&g, label), "{label}: {:?}", g.option_labels());
            }
            assert!(g.can_pay_life(P1, 1));
            give_rule(&mut g, P1, PlayerRule::LifeCantChange, RuleEnd::EndOfTurn);
            assert!(g.can_pay_life(P1, 0));
            assert!(!g.can_pay_life(P1, 1));
            assert!(g.can_pay_life(P2, 1));
            for label in offered {
                assert!(!offers(&g, label), "{label}: {:?}", g.option_labels());
            }
        }
    }

    #[test] // CR 119.8, CR 601.2b
    fn a_phyrexian_symbol_offers_no_life_while_life_cannot_change() {
        let cast_probe = |rule: bool| {
            let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
            put(&mut g, ISLAND, P1, ZoneId::Battlefield);
            put(&mut g, def_e4e("Test Probe"), P1, ZoneId::Hand(P1));
            if rule {
                give_rule(&mut g, P1, PlayerRule::LifeCantChange, RuleEnd::EndOfTurn);
            }
            choose(&mut g, "Cast Test Probe");
            g.pending().map(|d| d.kind.tag())
        };
        assert_eq!(cast_probe(false), Some("ChooseSymbolPay"));
        assert_eq!(cast_probe(true), Some("PayMana"));
    }

    /// P1's first main phase in an E4c game of two decks of Murder.
    fn game() -> Game {
        main_phase_in(e4c(), 2, vec![MURDER; 20])
    }

    /// Some player has priority in `step` of turn `turn`.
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
        g.ask_again();
        let start = g.events().len();
        pass_until(&mut g, |g| at(g, 3, Step::Upkeep));
        let tapped = |id: ObjectId| g.state().object(id).map(GameObject::tapped);
        assert_eq!((tapped(land), tapped(vault)), (Some(false), Some(true)));
        let untapped = |id: ObjectId| g.events()[start..].contains(&Event::Untapped { object: id });
        assert!(untapped(land));
        assert!(!untapped(vault));
    }

    /// CR 502.3, M8: "permanents of this kind don't untap" (`Other(f)`)
    /// keeps the permanents the filter names tapped through their
    /// controller's untap step, and no others. The card is the test's own:
    /// no E4c card has this form.
    #[test]
    fn a_filter_keeps_the_permanents_it_names_tapped() {
        let cards = e4c_with(
            r#"
- name: Test Freezer
  cost: "{1}"
  types: Artifact
  abilities:
    - static: { effect: { doesnt_untap: { types: [land], controller: opponent } } }
"#,
        );
        let freezer = cards
            .by_name("Test Freezer")
            .unwrap_or_else(|| panic!("the test's own card"));
        let mut g = main_phase_in(cards, 2, vec![MURDER; 20]);
        put(&mut g, freezer, P1, ZoneId::Battlefield);
        let mine = put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        let theirs = put(&mut g, PLAINS, P2, ZoneId::Battlefield);
        g.state_mut().set_tapped(mine, true);
        g.state_mut().set_tapped(theirs, true);
        g.ask_again();
        let start = g.events().len();
        // Through P2's untap step (turn 2) and P1's (turn 3).
        pass_until(&mut g, |g| at(g, 3, Step::Upkeep));
        let tapped = |id: ObjectId| g.state().object(id).map(GameObject::tapped);
        assert_eq!((tapped(mine), tapped(theirs)), (Some(false), Some(true)));
        let untapped = |id: ObjectId| g.events()[start..].contains(&Event::Untapped { object: id });
        assert!(untapped(mine));
        assert!(!untapped(theirs));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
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

    /// P1's Test Abolisher is on the battlefield and P2 has priority in
    /// P1's turn-3 upkeep. P2 holds a Test Bolt and has a Mountain, a Test
    /// Rock, a ready Test Elf and a ready Test Pinger. Returns the game, the
    /// Abolisher, and P2's Bolt, Elf and Pinger.
    fn abolished() -> (Game, ObjectId, ObjectId, ObjectId, ObjectId) {
        let mut g = game();
        let abolisher = put(&mut g, def_e4c("Test Abolisher"), P1, ZoneId::Battlefield);
        let bolt = put(&mut g, def_e4c("Test Bolt"), P2, ZoneId::Hand(P2));
        put(&mut g, MOUNTAIN, P2, ZoneId::Battlefield);
        put(&mut g, def_e4c("Test Rock"), P2, ZoneId::Battlefield);
        let elf = put(&mut g, def_e4c("Test Elf"), P2, ZoneId::Battlefield);
        ready(&mut g, elf);
        let pinger = put(&mut g, def_e4c("Test Pinger"), P2, ZoneId::Battlefield);
        ready(&mut g, pinger);
        pass_until(&mut g, |g| at(g, 3, Step::Upkeep));
        choose(&mut g, "Pass");
        (g, abolisher, bolt, elf, pinger)
    }

    #[test] // CR 101.2, CR 601.3
    fn abolisher_stops_opponents_casting_on_its_controllers_turn() {
        let (mut g, ..) = abolished();
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!((d.kind.tag(), d.player), ("Priority", P2));
        // Neither the Bolt nor the Rock, the Elf or the Pinger.
        assert_eq!(g.option_labels(), ["Pass", "Tap Test Mountain for {R}"]);
        // P2's own turn: the condition no longer holds.
        pass_until(&mut g, |g| at(g, 4, Step::Upkeep));
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(d.player, P2);
        let labels = g.option_labels();
        for want in ["Cast Test Bolt", "Tap Test Rock for {C}{C}"] {
            assert!(labels.iter().any(|l| l == want), "{want}: {labels:?}");
        }
    }

    #[test] // CR 101.2
    fn abolisher_does_not_stop_its_controller() {
        let mut g = game();
        put(&mut g, def_e4c("Test Abolisher"), P1, ZoneId::Battlefield);
        let bolt = put(&mut g, def_e4c("Test Bolt"), P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let rock = put(&mut g, def_e4c("Test Rock"), P1, ZoneId::Battlefield);
        assert_eq!(g.cast_blocker(P1, bolt), None);
        assert_eq!(g.activation_blocker(P1, rock), None);
        assert!(
            g.check_action(
                P1,
                &Action::Cast {
                    card: bolt,
                    face: 0
                }
            )
            .is_empty()
        );
        let labels = g.option_labels();
        assert!(labels.iter().any(|l| l == "Cast Test Bolt"), "{labels:?}");
    }

    #[test] // CR 101.2, CR 601.2h
    fn abolisher_removes_mana_sources_from_payment_plans() {
        let mut g = game();
        let elf = put(&mut g, def_e4c("Test Elf"), P2, ZoneId::Battlefield);
        ready(&mut g, elf);
        put(&mut g, PLAINS, P2, ZoneId::Battlefield);
        let bird = put(&mut g, def_e4c("Test Prism Bird"), P2, ZoneId::Hand(P2));
        pass_until(&mut g, |g| at(g, 3, Step::Upkeep));
        // Without the Abolisher the Elf's {G} pays for the Bird.
        let sources =
            |g: &Game| -> Vec<ObjectId> { g.mana_sources(P2).iter().map(|s| s.object).collect() };
        assert!(sources(&g).contains(&elf));
        assert!(!g.cost_options(P2, bird).is_empty());
        put(&mut g, def_e4c("Test Abolisher"), P1, ZoneId::Battlefield);
        // With it, the Elf is no source and the Plains alone can't pay {G}.
        assert!(!sources(&g).contains(&elf));
        assert_eq!(sources(&g).len(), 1);
        assert!(g.cost_options(P2, bird).is_empty());
    }

    #[test] // CR 101.2, CR 601.3
    fn check_action_names_the_blocking_source() {
        let (g, abolisher, bolt, _, pinger) = abolished();
        let cast = g.check_action(
            P2,
            &Action::Cast {
                card: bolt,
                face: 0,
            },
        );
        assert_eq!(cast, [Refusal::CantCast { source: abolisher }]);
        let ability = g
            .chars(pinger)
            .unwrap_or_else(|| panic!("no Pinger"))
            .ability(AbilitySlot::Printed(0));
        let activate = g.check_action(
            P2,
            &Action::Activate {
                source: pinger,
                ability,
            },
        );
        assert!(
            activate.contains(&Refusal::CantActivate { source: abolisher }),
            "{activate:?}"
        );
    }

    #[test] // CR 101.2, CR 605.1a
    fn a_blocked_mana_ability_is_refused() {
        let (g, abolisher, _, elf, _) = abolished();
        let ability = g
            .chars(elf)
            .unwrap_or_else(|| panic!("no Elf"))
            .ability(AbilitySlot::Printed(0));
        assert_eq!(
            g.mana_refusal(elf, ability),
            Some(Refusal::CantActivate { source: abolisher })
        );
        assert_eq!(
            g.check_action(
                P2,
                &Action::ActivateMana {
                    source: elf,
                    ability
                }
            ),
            [Refusal::CantActivate { source: abolisher }]
        );
    }

    #[test] // CR 109.2
    fn cant_activate_ignores_cards_in_hand() {
        let (mut g, abolisher, ..) = abolished();
        let in_hand = put(&mut g, def_e4c("Test Elf"), P2, ZoneId::Hand(P2));
        assert_eq!(g.activation_blocker(P2, in_hand), None);
        let on_battlefield = put(&mut g, def_e4c("Test Elf"), P2, ZoneId::Battlefield);
        assert_eq!(g.activation_blocker(P2, on_battlefield), Some(abolisher));
    }
}
