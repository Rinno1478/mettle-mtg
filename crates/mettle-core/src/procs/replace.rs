//! Replacement effects (CR 614): those that modify how a permanent enters
//! the battlefield (CR 614.1c, CR 614.1d, CR 614.12) and a permanent's own
//! "if this would enter, … instead" (CR 614.1a), judged here and applied
//! at one place of the zone-change pipeline, `move_object_with` (decided
//! 6). The order is fixed and nobody is asked it (decided 7): of the E4c
//! cards, only "enters tapped" and "enters with counters" ever meet on one
//! event, and either order gives the same result.
//!
//! Draws a replacement effect may change (CR 614.11) are [`DrawTask`]s, one
//! card each (decided 9, M7): one replacement that applies is applied, and
//! when two or more do, the drawing player chooses which first (CR 616.1).

use smallvec::SmallVec;

use crate::card::{AbilityRef, EnterFilter, Replacement, StaticKinds};
use crate::cr;
use crate::decision::{DecisionKind, ReplacementOption};
use crate::engine::Task;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, EffectTask};
use crate::state::{GameObject, TriggerInfo, ZoneId};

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

/// One card `player` draws, which replacement effects may change
/// (CR 614.11, CR 121.2; decided 9): those of `applied` have applied to the
/// event it replaces, and don't again (CR 614.5).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DrawTask {
    pub(crate) player: PlayerId,
    pub(crate) applied: Applied,
}

impl Game {
    /// Decided 6 (1), M3: `id` would enter the battlefield under
    /// `controller`'s control. If its own "if this would enter, … instead"
    /// (the first of its printed ones, CR 614.1a) is not among `applied`,
    /// the move never happens (CR 614.6): `Replaced` is logged and the
    /// replacement's effect is pushed as an effect task, with `id` as its
    /// source, `controller` (who asked the move; the caster, as a spell
    /// resolves) as its controller and `applied` with this replacement
    /// added (CR 614.5, decided 8). A move that was to put it there
    /// `tapped` leaves that to the effect's context, so the effect's own
    /// move of `id` to the battlefield still does (CR 614.1c, CR 616.1f;
    /// decided 11 of plan E4f: the old engine forgets it). Returns whether it
    /// was replaced.
    pub(crate) fn replace_entering(
        &mut self,
        id: ObjectId,
        controller: PlayerId,
        applied: &[ReplacementRef],
        tapped: bool,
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
        ctx.enters_tapped = tapped;
        self.log(Event::Replaced {
            source: id,
            ability: r.ability,
        });
        self.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
        true
    }

    /// Decided 6 (3), M4: `new` has just entered the battlefield (a card,
    /// or a token as it is created, CR 111.2): it enters tapped if the move
    /// says so (`by_the_move`, CR 110.5b), if its own "this enters tapped"
    /// says so, or if a permanent already there says its kind enters tapped
    /// (CR 614.1d, CR 614.12). That filter is judged on
    /// `new` as it entered, under the control it entered under (CR 110.2),
    /// with the permanent's controller as "you" and the permanent as
    /// "this"; an effect of `new` itself doesn't apply to it (CR 614.12).
    /// No event is logged: it never was untapped there (M4).
    pub(crate) fn enter_tapped(&mut self, new: ObjectId, by_the_move: bool) {
        if by_the_move || self.enters_tapped(new) {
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

    /// Decided 9, M7: the replacement effects that would apply to `p`
    /// drawing a card now, in battlefield order and, within a permanent,
    /// printed order. `by` is read from the source's controller; those of
    /// `applied` are left out (CR 614.5), and so is "except the first one"
    /// for the first card `p` draws in their draw step. A condition is judged
    /// in the replacement's context; the library's size is not looked at
    /// otherwise (CR 614.11). A game whose cards have no draw replacement
    /// reads nothing.
    pub(crate) fn draw_replacements(
        &self,
        p: PlayerId,
        applied: &[ReplacementRef],
    ) -> SmallVec<[ReplacementRef; 2]> {
        let mut found = SmallVec::new();
        if !self.runtime().cards().static_kinds().has(StaticKinds::DRAW) {
            return found;
        }
        let first = self.state().turn().is_first_draw_in_draw_step(p);
        for &source in self.state().zone(ZoneId::Battlefield) {
            let (Some(o), Some(c)) = (self.state().object(source), self.chars(source)) else {
                continue;
            };
            let you = o.controller();
            for def in c.replacements() {
                let Replacement::Draw {
                    by,
                    except_first_in_draw_step,
                    condition,
                    ..
                } = &def.kind
                else {
                    continue;
                };
                let r = ReplacementRef {
                    source,
                    ability: c.ability(def.slot),
                };
                if applied.contains(&r)
                    || !by.holds(you, p)
                    || (*except_first_in_draw_step && first)
                {
                    continue;
                }
                if let Some(cond) = condition
                    && !self.condition(&draw_ctx(r, you, p, applied), cond)
                {
                    continue;
                }
                found.push(r);
            }
        }
        found
    }

    /// Decided 9, M7: `t.player` draws a card, unless they left the game.
    /// With no replacement that applies, they draw (an empty library flags
    /// them, CR 704.5b), a commander's owner asked first (CR 903.9b); one is
    /// applied; of two or more, they choose which first (CR 616.1,
    /// CR 616.1e).
    pub(crate) fn draw_task_step(&mut self, t: DrawTask) {
        if !self.in_game(t.player) {
            return;
        }
        let found = self.draw_replacements(t.player, &t.applied);
        match found.as_slice() {
            // CR 903.9b: a commander drawn may go to the command zone; a
            // replaced draw draws nothing and asks nothing.
            [] => match self.draw_question(t.player) {
                Some((owner, kind)) => {
                    self.decide(owner, kind, cr::COMMANDER_INSTEAD, Task::Draw(t));
                }
                None => {
                    self.draw(t.player);
                }
            },
            [r] => self.apply_draw_replacement(&t, *r),
            _ => {
                let options = found
                    .iter()
                    .map(|r| ReplacementOption {
                        source: r.source,
                        ability: r.ability,
                    })
                    .collect();
                let player = t.player;
                self.decide(
                    player,
                    DecisionKind::ChooseReplacement { options },
                    cr::CHOOSE_REPLACEMENT,
                    Task::Draw(t),
                );
            }
        }
    }

    /// CR 903.9b for `p`'s next draw: their top card is a commander.
    pub(crate) fn draw_question(&self, p: PlayerId) -> Option<(PlayerId, DecisionKind)> {
        if self.state().commanders().is_empty() {
            return None;
        }
        let &top = self.state().zone(ZoneId::Library(p)).last()?;
        self.commander_question(top, ZoneId::Hand(p))
    }

    /// The answer to a draw task's question. `CommanderZone` (CR 903.9b):
    /// recorded, then the task runs again and draws. `ChooseReplacement`:
    /// the replacements are found again and the chosen one is applied (M7).
    /// Its effect is a new event, to which the others may apply
    /// (CR 616.1f).
    pub(crate) fn draw_answer(&mut self, t: &DrawTask, kind: &DecisionKind, option: usize) {
        if let DecisionKind::CommanderZone { commander, .. } = kind {
            self.state_mut()
                .commanders_mut()
                .answer(*commander, option == 1);
            self.push_task(Task::Draw(t.clone()));
            return;
        }
        let found = self.draw_replacements(t.player, &t.applied);
        if let Some(r) = found.get(option) {
            self.apply_draw_replacement(t, *r);
        }
    }

    /// CR 614.6: the draw never happens. `Replaced` is logged and the
    /// replacement's effect is pushed as an effect task, controlled by the
    /// source's controller, with the drawing player as "that player" and
    /// `applied` with this replacement added (CR 614.5, decided 8): the
    /// draws it makes carry it.
    fn apply_draw_replacement(&mut self, t: &DrawTask, r: ReplacementRef) {
        let controller = self
            .state()
            .object(r.source)
            .map_or(t.player, GameObject::controller);
        let ctx = draw_ctx(r, controller, t.player, &t.applied);
        self.log(Event::Replaced {
            source: r.source,
            ability: r.ability,
        });
        self.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
    }
}

/// The context of draw replacement `r` (M7): `controller`'s, with the
/// drawing player `drawer` as "that player" and `applied` with `r` added
/// (CR 614.5, decided 8).
fn draw_ctx(
    r: ReplacementRef,
    controller: PlayerId,
    drawer: PlayerId,
    applied: &[ReplacementRef],
) -> EffectCtx {
    let info = TriggerInfo {
        player: Some(drawer),
        ..TriggerInfo::default()
    };
    let mut ctx = EffectCtx::triggered(r.source, controller, r.ability, info);
    ctx.applied = applied.iter().copied().chain([r]).collect();
    ctx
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
    use crate::procs::MoveRequest;
    use crate::procs::effect::{EffectCtx, EffectTask};
    use crate::state::{GameObject, GameResult, PlayerState, Step, ZoneId};
    use crate::testing::{
        FOREST, MURDER, PLAINS, STUDY, SWAMP, cast, choose, def_e4c, e4c, main_phase_in,
        pass_until, pass_until_resolved, put, setup, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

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

    /// Decided 6: whether a permanent that is not a token enters tapped is
    /// judged under the control it enters under (CR 110.2, 614.12), where the
    /// old engine judges it under the controller it had before the move
    /// (M4). A card moved straight onto the battlefield under another
    /// player's control shows the difference, which parity cannot see.
    #[test] // CR 614.12, CR 110.2
    fn entering_tapped_is_judged_under_the_entering_controller() {
        // (owner, enters under, enters tapped): P1's Test Frost Orb taps the
        // creatures P1's opponents control as they enter.
        for (owner, under, taps) in [(P1, P2, true), (P2, P1, false), (P1, P1, false)] {
            let mut g = game(2);
            put(&mut g, def_e4c("Test Frost Orb"), P1, ZoneId::Battlefield);
            let bear = put(&mut g, def_e4c("Test Bear"), owner, ZoneId::Hand(owner));
            let start = g.events().len();
            g.move_object(MoveRequest {
                controller: Some(under),
                ..MoveRequest::new(bear, ZoneId::Battlefield)
            });
            let new = entered(&g, start)
                .pop()
                .unwrap_or_else(|| panic!("the Bear entered"));
            assert_eq!(
                tapped(&g, new),
                Some(taps),
                "owned by {owner:?}, entering under {under:?}"
            );
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        }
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

    /// A draw or a replaced draw, as logged.
    #[derive(Debug, PartialEq, Eq)]
    enum Seen {
        /// `Drew`: the player and whether it was the first card of their
        /// draw step.
        Drew(PlayerId, bool),
        /// `Replaced`: the replacement effect's source.
        Replaced(ObjectId),
    }

    /// The draws and replaced events logged after the `from`th event.
    fn draws_seen(g: &Game, from: usize) -> Vec<Seen> {
        g.events()[from..]
            .iter()
            .filter_map(|e| match e {
                Event::Drew {
                    player,
                    first_in_draw_step,
                    ..
                } => Some(Seen::Drew(*player, *first_in_draw_step)),
                Event::Replaced { source, .. } => Some(Seen::Replaced(*source)),
                _ => None,
            })
            .collect()
    }

    fn hand(g: &Game, p: PlayerId) -> usize {
        g.state().zone(ZoneId::Hand(p)).len()
    }

    /// Test Probe: "Draw a card."
    fn probe() -> DefId {
        def_e4c("Test Probe")
    }

    /// `p` draws as `card`'s spell says ("draw N"), at once: the effect
    /// runs over the priority that was asked, which performs state-based
    /// actions again (CR 117.5) and is asked again once the effect is done.
    fn effect_draw(g: &mut Game, card: DefId, p: PlayerId) {
        let source = put(g, card, p, ZoneId::Graveyard(p));
        let slot = g.pool().get(card).faces()[0]
            .spell
            .as_ref()
            .map(|s| s.slot)
            .unwrap_or_else(|| panic!("{card:?} is no spell"));
        let ability = AbilityRef {
            card,
            face: 0,
            slot,
        };
        let ctx = EffectCtx::new(source, p, ability);
        g.state_mut().procedure_mut().recheck_top_priority();
        g.push_task(Task::Effect(Box::new(EffectTask::new(ctx))));
        g.ask_again();
    }

    /// Moves every card of `p`'s library to their graveyard.
    fn empty_library(g: &mut Game, p: PlayerId) {
        for id in g.state().zone(ZoneId::Library(p)).to_vec() {
            g.move_object(MoveRequest::new(id, ZoneId::Graveyard(p)));
        }
    }

    /// `p` has priority in `step` of turn `turn`.
    fn priority_in(g: &Game, turn: u32, step: Step, p: PlayerId) -> bool {
        g.state().turn().number() == turn
            && g.state().turn().step() == step
            && g.pending()
                .is_some_and(|d| d.player == p && d.kind.tag() == "Priority")
    }

    /// A two-player E4c game P2 starts, at P2's priority in turn 1's draw
    /// step: their draw was skipped (CR 103.8a), so the first card they
    /// draw in this step is still to come.
    fn p2_draw_step() -> Game {
        let mut g = Game::new(e4c(), &setup(vec![vec![MURDER; 20]; 2], Some(P2)))
            .unwrap_or_else(|e| panic!("{e}"));
        pass_until(&mut g, |g| priority_in(g, 1, Step::Draw, P2));
        assert!(priority_in(&g, 1, Step::Draw, P2), "over");
        g
    }

    fn pending_tag(g: &Game) -> Option<(&'static str, PlayerId)> {
        g.pending().map(|d| (d.kind.tag(), d.player))
    }

    #[test] // CR 614.11, CR 614.6, CR 121.2
    fn thief_draws_instead_of_an_opponent() {
        let mut g = game(2);
        let thief = put(&mut g, def_e4c("Test Thief"), P1, ZoneId::Battlefield);
        let (mine, theirs) = (hand(&g, P1), hand(&g, P2));
        let start = g.events().len();
        effect_draw(&mut g, probe(), P2);
        assert_eq!(
            draws_seen(&g, start),
            [Seen::Replaced(thief), Seen::Drew(P1, false)]
        );
        let ability = AbilityRef {
            card: def_e4c("Test Thief"),
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        assert!(g.events()[start..].contains(&Event::Replaced {
            source: thief,
            ability
        }));
        assert_eq!((hand(&g, P1), hand(&g, P2)), (mine + 1, theirs));
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 504.1, CR 614.11 (decided 9, M7)
    fn thief_skips_the_first_draw_of_the_draw_step() {
        let mut g = game(2);
        let thief = put(&mut g, def_e4c("Test Thief"), P1, ZoneId::Battlefield);
        let start = g.events().len();
        pass_until(&mut g, |g| priority_in(g, 2, Step::Draw, P2));
        assert!(priority_in(&g, 2, Step::Draw, P2), "over");
        assert_eq!(draws_seen(&g, start), [Seen::Drew(P2, true)]);
        // The next card P2 draws in the step is replaced.
        let (mine, theirs) = (hand(&g, P1), hand(&g, P2));
        let start = g.events().len();
        effect_draw(&mut g, probe(), P2);
        assert_eq!(
            draws_seen(&g, start),
            [Seen::Replaced(thief), Seen::Drew(P1, false)]
        );
        assert_eq!((hand(&g, P1), hand(&g, P2)), (mine + 1, theirs));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 121.4, CR 504.1 (M7)
    fn an_empty_draw_keeps_the_first_draw_mark() {
        let mut g = p2_draw_step();
        assert!(g.state().turn().is_first_draw_in_draw_step(P2));
        assert!(!g.state().turn().is_first_draw_in_draw_step(P1));
        empty_library(&mut g, P2);
        let start = g.events().len();
        assert_eq!(g.draw(P2), None);
        assert!(
            g.state()
                .player(P2)
                .is_some_and(PlayerState::drew_from_empty)
        );
        assert!(g.state().turn().is_first_draw_in_draw_step(P2));
        assert_eq!(draws_seen(&g, start), []);
        // A card drawn uses the mark up.
        let back = g.state().zone(ZoneId::Graveyard(P2))[0];
        g.move_object(MoveRequest::new(back, ZoneId::Library(P2)));
        assert!(g.draw(P2).is_some());
        assert!(!g.state().turn().is_first_draw_in_draw_step(P2));
        assert_eq!(draws_seen(&g, start), [Seen::Drew(P2, true)]);
    }

    #[test] // CR 616.1, CR 616.1e, CR 616.1f, CR 614.5
    fn two_thieves_each_apply_once() {
        let thief = def_e4c("Test Thief");
        for option in [0, 1] {
            let mut g = game(3);
            let thieves = [
                put(&mut g, thief, P1, ZoneId::Battlefield),
                put(&mut g, thief, P2, ZoneId::Battlefield),
            ];
            let before = [P1, P2, P3].map(|p| hand(&g, p));
            let start = g.events().len();
            effect_draw(&mut g, probe(), P3);
            let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
            assert_eq!((d.player, d.cr.to_string()), (P3, "616.1".to_owned()));
            let DecisionKind::ChooseReplacement { options } = &d.kind else {
                panic!("{d:?}");
            };
            let sources: Vec<ObjectId> = options.iter().map(|o| o.source).collect();
            assert_eq!(sources, thieves, "battlefield order");
            assert_eq!(g.option_labels(), ["Apply Test Thief ability 1"; 2]);
            assert_eq!(draws_seen(&g, start), []);
            g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
            g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
            // The chosen Thief's controller would draw; the other Thief
            // replaces that, and the card is drawn once both applied.
            let i = usize::try_from(option).unwrap_or(0);
            let (chosen, other) = (thieves[i], thieves[1 - i]);
            let last = [P2, P1][i];
            assert_eq!(
                draws_seen(&g, start),
                [
                    Seen::Replaced(chosen),
                    Seen::Replaced(other),
                    Seen::Drew(last, false)
                ],
                "option {option}"
            );
            let after = [P1, P2, P3].map(|p| hand(&g, p));
            let expected = [P1, P2, P3].map(|p| usize::from(p == last));
            for k in 0..3 {
                assert_eq!(after[k], before[k] + expected[k], "option {option}");
            }
            assert_eq!(pending_tag(&g), Some(("Priority", P1)));
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        }
    }

    /// The turn's own draw goes through the same draw task as an effect's
    /// (CR 504.1): with P1's library empty at their draw step, Test Maniac
    /// replaces it, so no empty-library draw is flagged and P1 wins (the
    /// scenario `replace-draw-empty-library`).
    #[test] // CR 614.11, CR 121.6a, CR 504.1, CR 104.2a
    fn a_turn_draw_is_replaced_through_the_draw_task() {
        let mut g = game(2);
        let maniac = put(&mut g, def_e4c("Test Maniac"), P1, ZoneId::Battlefield);
        empty_library(&mut g, P1);
        let start = g.events().len();
        // Past P2's turn, into P1's draw step of turn 3.
        pass_until(&mut g, |g| g.result().is_some());
        assert_eq!(draws_seen(&g, start).first(), Some(&Seen::Drew(P2, true)));
        let mine: Vec<Seen> = draws_seen(&g, start)
            .into_iter()
            .filter(|s| matches!(s, Seen::Replaced(_) | Seen::Drew(PlayerId(0), _)))
            .collect();
        assert_eq!(mine, [Seen::Replaced(maniac)]);
        assert!(
            !g.state()
                .player(P1)
                .is_some_and(PlayerState::drew_from_empty)
        );
        assert!(matches!(
            g.result(),
            Some(GameResult::Win {
                winner: P1,
                turn: 3
            })
        ));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 614.11, CR 121.6a, CR 104.2a
    fn maniac_wins_instead_of_drawing_from_an_empty_library() {
        let mut g = game(2);
        let maniac = put(&mut g, def_e4c("Test Maniac"), P1, ZoneId::Battlefield);
        empty_library(&mut g, P1);
        let start = g.events().len();
        effect_draw(&mut g, probe(), P1);
        assert_eq!(draws_seen(&g, start), [Seen::Replaced(maniac)]);
        assert_eq!(
            g.result(),
            Some(&GameResult::Win {
                winner: P1,
                turn: 1
            })
        );
    }

    #[test] // CR 614.11
    fn maniac_does_nothing_with_cards_in_the_library() {
        let mut g = game(2);
        put(&mut g, def_e4c("Test Maniac"), P1, ZoneId::Battlefield);
        let mine = hand(&g, P1);
        let start = g.events().len();
        effect_draw(&mut g, probe(), P1);
        assert_eq!(draws_seen(&g, start), [Seen::Drew(P1, false)]);
        assert_eq!(hand(&g, P1), mine + 1);
        assert!(g.result().is_none());
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
    }

    #[test] // CR 616.1, CR 616.1e, CR 614.11
    fn thief_and_maniac_ask_for_the_order() {
        for label in ["Apply Test Maniac ability 1", "Apply Test Thief ability 1"] {
            let mut g = game(2);
            let maniac = put(&mut g, def_e4c("Test Maniac"), P1, ZoneId::Battlefield);
            let thief = put(&mut g, def_e4c("Test Thief"), P2, ZoneId::Battlefield);
            empty_library(&mut g, P1);
            let theirs = hand(&g, P2);
            let start = g.events().len();
            effect_draw(&mut g, probe(), P1);
            assert_eq!(pending_tag(&g), Some(("ChooseReplacement", P1)));
            assert_eq!(
                g.option_labels(),
                ["Apply Test Maniac ability 1", "Apply Test Thief ability 1"]
            );
            g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
            choose(&mut g, label);
            if label.contains("Maniac") {
                assert_eq!(draws_seen(&g, start), [Seen::Replaced(maniac)]);
                assert!(matches!(
                    g.result(),
                    Some(GameResult::Win { winner: P1, .. })
                ));
            } else {
                // P2 draws instead; the Maniac is about P1's draws only.
                assert_eq!(
                    draws_seen(&g, start),
                    [Seen::Replaced(thief), Seen::Drew(P2, false)]
                );
                assert_eq!(hand(&g, P2), theirs + 1);
                assert!(g.result().is_none());
                assert!(g.state().player(P1).is_some_and(PlayerState::in_game));
                g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
            }
        }
    }

    #[test] // CR 614.6, CR 704.5b, CR 121.4
    fn a_replaced_draw_from_an_empty_library_loses_nothing() {
        let mut g = game(2);
        let thief = put(&mut g, def_e4c("Test Thief"), P1, ZoneId::Battlefield);
        empty_library(&mut g, P2);
        let start = g.events().len();
        effect_draw(&mut g, probe(), P2);
        assert_eq!(
            draws_seen(&g, start),
            [Seen::Replaced(thief), Seen::Drew(P1, false)]
        );
        assert!(g.result().is_none());
        assert!(g.state().player(P2).is_some_and(PlayerState::in_game));
        assert!(
            !g.state()
                .player(P2)
                .is_some_and(PlayerState::drew_from_empty)
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        // Without the Thief, the same draw loses the game (CR 704.5b).
        let mut g = game(2);
        empty_library(&mut g, P2);
        effect_draw(&mut g, probe(), P2);
        assert!(matches!(
            g.result(),
            Some(GameResult::Win { winner: P1, .. })
        ));
    }

    #[test] // CR 614.11a, CR 121.2, CR 504.1
    fn draws_resume_after_a_replacement() {
        let mut g = p2_draw_step();
        let thief = put(&mut g, def_e4c("Test Thief"), P1, ZoneId::Battlefield);
        let start = g.events().len();
        effect_draw(&mut g, STUDY, P2);
        // The first card is P2's first in the step; each later one is
        // replaced, and the next is drawn once the replacement is done.
        assert_eq!(
            draws_seen(&g, start),
            [
                Seen::Drew(P2, true),
                Seen::Replaced(thief),
                Seen::Drew(P1, false),
                Seen::Replaced(thief),
                Seen::Drew(P1, false),
            ]
        );
        assert_eq!(pending_tag(&g), Some(("Priority", P2)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // Q55, CR 616.1, CR 800.4a
    fn choose_replacement_is_asked_again_unchanged() {
        let mut g = game(3);
        let thief = def_e4c("Test Thief");
        put(&mut g, thief, P1, ZoneId::Battlefield);
        put(&mut g, thief, P2, ZoneId::Battlefield);
        let start = g.events().len();
        effect_draw(&mut g, probe(), P3);
        assert_eq!(pending_tag(&g), Some(("ChooseReplacement", P3)));
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        // The drawing player leaves: their draw is gone (CR 800.4a).
        assert!(g.concede(P3));
        assert_eq!(draws_seen(&g, start), []);
        assert_eq!(pending_tag(&g), Some(("Priority", P1)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
