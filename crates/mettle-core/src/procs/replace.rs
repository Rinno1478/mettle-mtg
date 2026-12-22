//! Replacement effects (CR 614): those that modify how a permanent enters
//! the battlefield (CR 614.1c, CR 614.1d, CR 614.12) and a permanent's own
//! "if this would enter, … instead" (CR 614.1a), judged here and applied
//! at one place of the zone-change pipeline, `move_object_with` (decided
//! 6). The order is fixed and nobody is asked it (decided 7): of the E4c
//! cards, only "enters tapped" and "enters with counters" ever meet on one
//! event, and either order gives the same result.

use smallvec::SmallVec;

use crate::card::{AbilityRef, EnterFilter, Replacement, StaticKinds};
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, EffectTask};
use crate::state::ZoneId;

/// A replacement effect that has applied to an event (CR 614.5, decided 8):
/// the object whose ability it is and the ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ReplacementRef {
    pub(crate) source: ObjectId,
    pub(crate) ability: AbilityRef,
}

/// The replacement effects that have applied to an event and the events it
/// became (CR 614.5): none of them applies again.
pub(crate) type Applied = SmallVec<[ReplacementRef; 1]>;

impl Game {
    /// Decided 6 (1), M3: `id` would enter the battlefield under
    /// `controller`'s control. If its own "if this would enter, … instead"
    /// (the first of its printed ones, CR 614.1a) is not among `applied`,
    /// the move never happens (CR 614.6): `Replaced` is logged and the
    /// replacement's effect is pushed as an effect task, with `id` as its
    /// source, `controller` (who asked the move; the caster, as a spell
    /// resolves) as its controller and `applied` with this replacement
    /// added (CR 614.5, decided 8). Returns whether it was replaced.
    pub(crate) fn replace_entering(
        &mut self,
        id: ObjectId,
        controller: PlayerId,
        applied: &[ReplacementRef],
    ) -> bool {
        let Some(c) = self.chars(id) else {
            return false;
        };
        let Some(slot) = c
            .replacements()
            .iter()
            .find_map(|r| matches!(r.kind, Replacement::EnterInstead(_)).then_some(r.slot))
        else {
            return false;
        };
        let r = ReplacementRef {
            source: id,
            ability: c.ability(slot),
        };
        if applied.contains(&r) {
            return false;
        }
        let mut ctx = EffectCtx::new(id, controller, r.ability);
        ctx.applied = applied.iter().copied().chain([r]).collect();
        self.log(Event::Replaced {
            source: id,
            ability: r.ability,
        });
        self.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
        true
    }

    /// Decided 6 (3), M4: `new` has just entered the battlefield (a card,
    /// or a token as it is created, CR 111.2): it enters tapped if its own
    /// "this enters tapped" says so, or a permanent already there says its
    /// kind enters tapped (CR 614.1d, CR 614.12). That filter is judged on
    /// `new` as it entered, under the control it entered under (CR 110.2),
    /// with the permanent's controller as "you" and the permanent as
    /// "this"; an effect of `new` itself doesn't apply to it (CR 614.12).
    /// No event is logged: it never was untapped there (M4).
    pub(crate) fn enter_tapped(&mut self, new: ObjectId) {
        if self.enters_tapped(new) {
            self.state_mut().set_tapped(new, true);
        }
    }

    fn enters_tapped(&self, new: ObjectId) -> bool {
        let Some(c) = self.chars(new) else {
            return false;
        };
        if c.replacements()
            .iter()
            .any(|r| matches!(r.kind, Replacement::EntersTapped(EnterFilter::This)))
        {
            return true;
        }
        if !self
            .runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::ENTERS_TAPPED_OTHER)
        {
            return false;
        }
        self.state()
            .zone(ZoneId::Battlefield)
            .iter()
            .filter(|&&source| source != new)
            .any(|&source| {
                let (Some(o), Some(c)) = (self.state().object(source), self.chars(source)) else {
                    return false;
                };
                let you = o.controller();
                c.replacements().iter().any(|r| match &r.kind {
                    Replacement::EntersTapped(EnterFilter::Other(f)) => {
                        let ctx = EffectCtx::new(source, you, c.ability(r.slot));
                        self.matches(f, new, you, Some(&ctx))
                    }
                    _ => false,
                })
            })
    }

    /// Decided 6 (4), M5: `new` has just entered the battlefield, not as a
    /// token: its own "this enters with [amount] counters" (the first of
    /// its printed ones) puts them on it (CR 614.1c, CR 122.6), with `x` as
    /// X: the X of the spell it was, else 0 (CR 107.3m). `CountersPut` is
    /// logged, before the zone change.
    pub(crate) fn enter_with_counters(&mut self, new: ObjectId, x: u32) {
        let (Some(o), Some(c)) = (self.state().object(new), self.chars(new)) else {
            return;
        };
        let Some((slot, counter, amount)) = c.replacements().iter().find_map(|r| match &r.kind {
            Replacement::EntersWithCounters { counter, amount } => {
                Some((r.slot, *counter, amount.clone()))
            }
            _ => None,
        }) else {
            return;
        };
        let mut ctx = EffectCtx::new(new, o.controller(), c.ability(slot));
        ctx.x = x;
        let n = self.amount(&ctx, &amount);
        self.put_counters(new, counter, n);
    }
}

#[cfg(test)]
mod tests {
    use super::ReplacementRef;
    use crate::card::{AbilityRef, AbilitySlot};
    use crate::counters::CounterKind;
    use crate::decision::{DecisionKind, OptionalKind};
    use crate::engine::Task;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::state::{GameObject, Step, ZoneId};
    use crate::testing::{
        FOREST, MURDER, PLAINS, SWAMP, cast, choose, def_e4c, e4c, main_phase_in, pass_until,
        pass_until_resolved, put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    /// P1's first main phase in an E4c game of `players` decks of Murder.
    fn game(players: usize) -> Game {
        main_phase_in(e4c(), players, vec![MURDER; 20])
    }

    /// `p` has priority in the precombat main phase of turn `turn`.
    fn main_of(g: &Game, turn: u32, p: PlayerId) -> bool {
        g.state().turn().number() == turn
            && g.state().turn().step() == Step::PrecombatMain
            && g.pending()
                .is_some_and(|d| d.player == p && d.kind.tag() == "Priority")
    }

    fn tapped(g: &Game, id: ObjectId) -> Option<bool> {
        g.state().object(id).map(GameObject::tapped)
    }

    fn plus_ones(g: &Game, id: ObjectId) -> Option<u32> {
        g.state()
            .object(id)
            .map(|o| o.counter(CounterKind::PLUS_ONE))
    }

    /// The objects that entered the battlefield by a zone change after the
    /// `from`th event, in order.
    fn entered(g: &Game, from: usize) -> Vec<ObjectId> {
        g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    to: ZoneId::Battlefield,
                    new,
                    ..
                } => Some(*new),
                _ => None,
            })
            .collect()
    }

    /// The tokens created after the `from`th event: (player, token).
    fn created(g: &Game, from: usize) -> Vec<(PlayerId, ObjectId)> {
        g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::TokenCreated { player, object, .. } => Some((*player, *object)),
                _ => None,
            })
            .collect()
    }

    /// Whether a `Tapped` event of `id` was logged after the `from`th event.
    fn logged_tapped(g: &Game, from: usize, id: ObjectId) -> bool {
        g.events()[from..]
            .iter()
            .any(|e| matches!(e, Event::Tapped { object } if *object == id))
    }

    /// The events from the first `Resolved` of `card` on.
    fn from_resolved(g: &Game, card: DefId) -> &[Event] {
        let at = g
            .events()
            .iter()
            .position(|e| matches!(e, Event::Resolved { card: c, .. } if *c == card));
        &g.events()[at.unwrap_or_else(|| panic!("{card:?} did not resolve: {:?}", g.events()))..]
    }

    fn replaced_events(g: &Game) -> usize {
        g.events()
            .iter()
            .filter(|e| matches!(e, Event::Replaced { .. }))
            .count()
    }

    /// Applies the first payment plan if one is asked (a spell that costs
    /// nothing asks none).
    fn pay_if_asked(g: &mut Game) {
        if g.pending().is_some_and(|d| d.kind.tag() == "PayMana") {
            g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test] // CR 614.1d, CR 614.12, CR 305.1
    fn tapland_enters_tapped() {
        let mut g = game(2);
        put(&mut g, def_e4c("Test Tapland"), P1, ZoneId::Hand(P1));
        let start = g.events().len();
        choose(&mut g, "Play Test Tapland");
        let land = entered(&g, start);
        assert_eq!(land.len(), 1);
        assert_eq!(tapped(&g, land[0]), Some(true));
        assert!(
            !logged_tapped(&g, start, land[0]),
            "{:?}",
            &g.events()[start..]
        );
        // Tapped, it offers no mana this turn.
        let labels = g.option_labels();
        assert!(
            !labels.iter().any(|l| l.starts_with("Tap Test Tapland")),
            "{labels:?}"
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 614.1d, CR 614.12, CR 110.2
    fn frost_orb_taps_opponents_creatures_only() {
        let mut g = game(2);
        let bear = def_e4c("Test Bear");
        put(&mut g, def_e4c("Test Frost Orb"), P1, ZoneId::Battlefield);
        put(&mut g, bear, P1, ZoneId::Hand(P1));
        for _ in 0..2 {
            put(&mut g, FOREST, P1, ZoneId::Battlefield);
        }
        let start = g.events().len();
        cast(&mut g, "Test Bear", &[]);
        pass_until_resolved(&mut g);
        let mine = entered(&g, start);
        assert_eq!(mine.len(), 1);
        assert_eq!(tapped(&g, mine[0]), Some(false), "the Orb's own creature");
        // P2's turn: their land enters untapped, their creature tapped.
        pass_until(&mut g, |g| main_of(g, 2, P2));
        put(&mut g, bear, P2, ZoneId::Hand(P2));
        put(&mut g, FOREST, P2, ZoneId::Hand(P2));
        for _ in 0..2 {
            put(&mut g, FOREST, P2, ZoneId::Battlefield);
        }
        let start = g.events().len();
        choose(&mut g, "Play Test Forest");
        let land = entered(&g, start);
        assert_eq!(land.len(), 1);
        assert_eq!(tapped(&g, land[0]), Some(false), "an opponent's land");
        let start = g.events().len();
        cast(&mut g, "Test Bear", &[]);
        pass_until_resolved(&mut g);
        let theirs = entered(&g, start);
        assert_eq!(theirs.len(), 1);
        assert_eq!(tapped(&g, theirs[0]), Some(true), "an opponent's creature");
        assert!(
            !logged_tapped(&g, start, theirs[0]),
            "{:?}",
            &g.events()[start..]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1's Test Frost Orb is on the battlefield and P1 casts Test Beast
    /// Gift at the Test Vault of `vault`: the Beast token made, and the
    /// events from the cast on.
    fn beast_gift_with_frost_orb(vault: PlayerId) -> (Game, Vec<(PlayerId, ObjectId)>, usize) {
        let mut g = game(2);
        put(&mut g, def_e4c("Test Frost Orb"), P1, ZoneId::Battlefield);
        put(&mut g, def_e4c("Test Vault"), vault, ZoneId::Battlefield);
        put(&mut g, def_e4c("Test Beast Gift"), P1, ZoneId::Hand(P1));
        put(&mut g, FOREST, P1, ZoneId::Battlefield);
        let start = g.events().len();
        let target = format!("Target Test Vault ({vault})");
        cast(&mut g, "Test Beast Gift", &[&target]);
        pass_until_resolved(&mut g);
        let tokens = created(&g, start);
        (g, tokens, start)
    }

    #[test] // CR 111.2, CR 614.1d (KD-11)
    fn frost_orb_taps_an_opponents_creature_token() {
        let (g, tokens, start) = beast_gift_with_frost_orb(P2);
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].0, P2);
        assert_eq!(tapped(&g, tokens[0].1), Some(true));
        assert!(
            !logged_tapped(&g, start, tokens[0].1),
            "{:?}",
            &g.events()[start..]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // The Orb's controller's own Beast enters untapped.
        let (g, tokens, _) = beast_gift_with_frost_orb(P1);
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].0, P1);
        assert_eq!(tapped(&g, tokens[0].1), Some(false));
    }

    #[test] // CR 111.2, CR 614.1d, CR 701.47a (KD-11)
    fn frost_orb_taps_an_opponents_army() {
        let mut g = game(2);
        put(&mut g, def_e4c("Test Frost Orb"), P1, ZoneId::Battlefield);
        pass_until(&mut g, |g| main_of(g, 2, P2));
        put(&mut g, def_e4c("Test Muster"), P2, ZoneId::Hand(P2));
        put(&mut g, SWAMP, P2, ZoneId::Battlefield);
        let start = g.events().len();
        cast(&mut g, "Test Muster", &[]);
        pass_until_resolved(&mut g);
        let tokens = created(&g, start);
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].0, P2);
        assert_eq!(tapped(&g, tokens[0].1), Some(true));
        assert_eq!(plus_ones(&g, tokens[0].1), Some(2));
        assert!(
            !logged_tapped(&g, start, tokens[0].1),
            "{:?}",
            &g.events()[start..]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1 casts Test Ballista with X = `x`, with 2X Plains, and everyone
    /// passes until it resolves.
    fn ballista(x: u32) -> Game {
        let mut g = game(2);
        put(&mut g, def_e4c("Test Ballista"), P1, ZoneId::Hand(P1));
        for _ in 0..2 * x {
            put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        }
        choose(&mut g, "Cast Test Ballista");
        choose(&mut g, &format!("Choose {x}"));
        pay_if_asked(&mut g);
        assert_eq!(g.state().stack().len(), 1, "Ballista was not cast");
        pass_until_resolved(&mut g);
        g
    }

    #[test] // CR 614.1c, CR 107.3m, CR 122.6
    fn ballista_enters_with_x_counters() {
        let g = ballista(2);
        let events = from_resolved(&g, def_e4c("Test Ballista"));
        let [
            Event::Resolved { .. },
            Event::CountersPut {
                object,
                counter: CounterKind::PLUS_ONE,
                amount: 2,
            },
            Event::ZoneChange {
                from: ZoneId::Stack,
                to: ZoneId::Battlefield,
                new,
                ..
            },
            ..,
        ] = events
        else {
            panic!("{events:?}");
        };
        assert_eq!(object, new);
        assert_eq!(plus_ones(&g, *new), Some(2));
        assert_eq!(tapped(&g, *new), Some(false));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 107.3m, CR 704.5f
    fn ballista_with_x_zero_dies() {
        let g = ballista(0);
        let events = from_resolved(&g, def_e4c("Test Ballista"));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::CountersPut { .. })),
            "{events:?}"
        );
        let entered = events.iter().position(|e| {
            matches!(
                e,
                Event::ZoneChange {
                    from: ZoneId::Stack,
                    to: ZoneId::Battlefield,
                    ..
                }
            )
        });
        let died = events.iter().position(|e| {
            matches!(
                e,
                Event::ZoneChange {
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(P1),
                    ..
                }
            )
        });
        assert!(entered.is_some() && entered < died, "{events:?}");
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Ballista"]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// `players` players; P1 holds Test Diamond and, if `land`, a Test
    /// Forest, casts the Diamond and everyone passes until it resolves.
    fn diamond(players: usize, land: bool) -> Game {
        let mut g = game(players);
        put(&mut g, def_e4c("Test Diamond"), P1, ZoneId::Hand(P1));
        if land {
            put(&mut g, FOREST, P1, ZoneId::Hand(P1));
        }
        choose(&mut g, "Cast Test Diamond");
        pay_if_asked(&mut g);
        assert_eq!(g.state().stack().len(), 1, "Diamond was not cast");
        pass_until_resolved(&mut g);
        g
    }

    /// The Diamond's replacement: its first printed ability.
    fn diamond_replacement(spell: ObjectId) -> ReplacementRef {
        ReplacementRef {
            source: spell,
            ability: AbilityRef {
                card: def_e4c("Test Diamond"),
                face: 0,
                slot: AbilitySlot::Printed(0),
            },
        }
    }

    /// The Diamond spell the pending `Optional { IfDoes }` is about.
    fn asked_about(g: &Game) -> ObjectId {
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        let DecisionKind::Optional {
            source,
            kind: OptionalKind::IfDoes,
        } = d.kind
        else {
            panic!("{d:?}");
        };
        assert_eq!(d.player, P1);
        source
    }

    #[test] // CR 614.1a, CR 614.5, CR 614.6, CR 608.2d
    fn diamond_asks_and_enters_when_paid() {
        let mut g = diamond(2, true);
        let spell = asked_about(&g);
        // The spell waits on the stack while its controller is asked (M3).
        assert_eq!(g.state().zone_of(spell), Some(ZoneId::Stack));
        assert_eq!(g.state().stack().len(), 1);
        let r = diamond_replacement(spell);
        let events = from_resolved(&g, r.ability.card);
        assert!(
            matches!(
                events,
                [
                    Event::Resolved { object, .. },
                    Event::Replaced { source, ability },
                ] if *object == spell && *source == spell && *ability == r.ability
            ),
            "{events:?}"
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(g.option_labels(), ["No", "Yes"]);
        choose(&mut g, "Yes");
        // The only land is discarded unasked, and the Diamond enters: its
        // replacement doesn't apply to the move it made (CR 614.5).
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Forest"]);
        assert_eq!(
            zone_names(&g, ZoneId::Battlefield)
                .last()
                .map(String::as_str),
            Some("Test Diamond")
        );
        assert!(g.state().stack().is_empty());
        assert_eq!(replaced_events(&g), 1);
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 614.1a, CR 614.6, CR 118.12
    fn diamond_goes_to_the_graveyard_when_declined() {
        let mut g = diamond(2, true);
        asked_about(&g);
        choose(&mut g, "No");
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Diamond"]);
        assert!(
            zone_names(&g, ZoneId::Hand(P1))
                .iter()
                .any(|n| n == "Test Forest")
        );
        assert!(
            !zone_names(&g, ZoneId::Battlefield)
                .iter()
                .any(|n| n == "Test Diamond")
        );
        assert!(g.state().stack().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // With no land to discard, nobody is asked (H7): to the graveyard.
        let g = diamond(2, false);
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P1))
        );
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Diamond"]);
        assert!(g.state().stack().is_empty());
        assert_eq!(replaced_events(&g), 1);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 800.4a, decided 6
    fn a_concession_during_diamonds_question_removes_the_spell() {
        let mut g = diamond(3, true);
        let spell = asked_about(&g);
        let logged = g.events().len();
        assert!(g.concede(P1));
        assert!(g.state().object(spell).is_none());
        assert!(g.state().stack().is_empty());
        assert_eq!(
            g.pending().map(|d| (d.kind.tag(), d.player)),
            Some(("Priority", P2))
        );
        assert!(
            !g.state_mut()
                .procedure_mut()
                .tasks()
                .iter()
                .any(|t| matches!(t, Task::Effect(_))),
            "the instead effect is dropped"
        );
        assert!(
            !g.events()[logged..]
                .iter()
                .any(|e| matches!(e, Event::ZoneChange { old, .. } if *old == spell)),
            "{:?}",
            &g.events()[logged..]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 614.5, decided 8
    fn applied_travels_with_the_instead_effect() {
        let g = diamond(2, true);
        let spell = asked_about(&g);
        let Some(Task::Effect(t)) = g.state().top_task() else {
            panic!("no effect task under the question");
        };
        assert_eq!((t.ctx.source, t.ctx.controller), (spell, P1));
        assert_eq!(t.ctx.ability, diamond_replacement(spell).ability);
        assert_eq!(t.ctx.applied.as_slice(), [diamond_replacement(spell)]);
    }
}
