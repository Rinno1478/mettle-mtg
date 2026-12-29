//! Copies (CR 707; plan E4d, decided 11 and 12): the copiable values of an
//! object, a token that is a copy of a permanent, a copy of a spell, and the
//! choice of new targets for it.

use smallvec::SmallVec;

use crate::card::effect::{CopyExcept, ObjSet};
use crate::card::{AbilityRef, Keywords};
use crate::cr;
use crate::decision::DecisionKind;
use crate::events::Event;
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, EffectTask, Flow, Frame};
use crate::state::{CopyValues, GameObject, LayerEffect, Place, Target, ZoneId};

impl Game {
    /// CR 707.12: a copy of `of` in its zone, owned and controlled by
    /// `controller`; None if `of` is gone, or on the stack or the
    /// battlefield (entering the battlefield goes through
    /// `move_object_with`, with its replacement effects and events, never
    /// through `create_object_with`). It is marked as a copy, which ceases
    /// to exist anywhere but the stack and the battlefield (CR 704.5e).
    pub(crate) fn copy_card(&mut self, of: ObjectId, controller: PlayerId) -> Option<ObjectId> {
        let card = self.state().object(of)?.card();
        let zone = self.state().zone_of(of)?;
        // A stack object comes only with its item (`create_spell_copy`).
        if matches!(zone, ZoneId::Stack | ZoneId::Battlefield) {
            return None;
        }
        let copy = self.create_object_with(card, controller, controller, zone, Place::Top, None)?;
        self.mark_copy(copy);
        self.log(Event::CopyCreated { object: copy, of });
        Some(copy)
    }

    /// CR 707.2, CR 707.9b: the copiable values of `id`: what its newest copy
    /// effect gave it, else its own definition. Not its counters, its
    /// modifications by other effects, the keywords they gave, its control,
    /// tapped state or what it is attached to. `id` is a live object.
    pub(crate) fn copiable_values(&self, id: ObjectId) -> CopyValues {
        let newest = self
            .state()
            .continuous()
            .effects()
            .iter()
            .filter(|e| e.affected.contains(&id))
            .filter_map(|e| match e.effect {
                LayerEffect::Copy(ref cv) => Some((e.timestamp, cv)),
                _ => None,
            })
            .max_by_key(|&(t, _)| t);
        newest.map_or_else(
            || CopyValues {
                card: self.state().object(id).map_or(DefId(0), GameObject::card),
                keywords: Keywords::default(),
                subtypes: Default::default(),
                granted: Default::default(),
            },
            |(_, cv)| cv.clone(),
        )
    }

    /// CR 707.9a, CR 707.9b: the copiable values of `of`, plus the
    /// subtypes `except` adds (once), the keywords it grants, and the
    /// triggered abilities it grants, which are `granter`'s on face `face`
    /// (a copy of a copy keeps its own, so both are there).
    pub(crate) fn copy_values_with(
        &self,
        of: ObjectId,
        except: &CopyExcept,
        granter: DefId,
        face: u8,
    ) -> CopyValues {
        let mut cv = self.copiable_values(of);
        for &s in &except.subtypes {
            if !cv.subtypes.contains(&s) {
                cv.subtypes.push(s);
            }
        }
        cv.keywords = cv.keywords.with(except.keywords);
        cv.granted
            .extend(except.granted.iter().map(|&slot| AbilityRef {
                card: granter,
                face,
                slot,
            }));
        cv
    }

    /// CR 111.2, CR 707.2: a token under `controller`'s control that is a
    /// copy of `of`, as `of` is now: its copiable values with what `except`
    /// grants, its triggered abilities `granter`'s on face `face` (CR
    /// 707.9a; a copy of the token has them too, CR 707.9b). Nothing if `of`
    /// is gone, `controller` has left the game (CR 800.4d), or no card of
    /// the pool makes a token that is a copy.
    pub(crate) fn create_token_copy(
        &mut self,
        of: ObjectId,
        controller: PlayerId,
        except: &CopyExcept,
        granter: DefId,
        face: u8,
    ) -> Option<ObjectId> {
        self.state().object(of)?;
        let def = self.pool().copy_token()?;
        let values = self.copy_values_with(of, except, granter, face);
        self.create_token(def, controller, Some(values))
    }

    /// CR 707.2, CR 111.2: a token under the effect's control that is a copy
    /// of each object of `of`, with what `except` grants, its triggered
    /// abilities those of the effect's ability's face (CR 707.9a). The
    /// tokens made replace what this resolution remembers under `remember`,
    /// even with none; the source's link is left alone (decided 12 of plan
    /// E4h, S10), so each resolution of the ability keeps its own.
    pub(crate) fn token_copies(
        &mut self,
        ctx: &mut EffectCtx,
        of: &ObjSet,
        except: &CopyExcept,
        remember: Option<u8>,
    ) {
        let (you, granter, face) = (ctx.controller, ctx.ability.card, ctx.ability.face);
        let made: SmallVec<[ObjectId; 2]> = self
            .set_now(ctx, of)
            .into_iter()
            .filter_map(|id| self.create_token_copy(id, you, except, granter, face))
            .collect();
        if let Some(name) = remember {
            ctx.set_remembered(name, made);
        }
    }

    /// CR 707.10: a copy of the spell `of`, under `controller`'s control, put
    /// on top of the stack with the choices `of` was cast with, and not cast
    /// (no `SpellCast`, no `BecameTarget`; N15). `None` if `of` is no spell
    /// on the stack.
    pub(crate) fn copy_spell(&mut self, of: ObjectId, controller: PlayerId) -> Option<ObjectId> {
        let copy = self.create_spell_copy(of, controller)?;
        self.log(Event::CopyCreated { object: copy, of });
        Some(copy)
    }

    /// CR 707.10c: target number `index` of the copy `copy` becomes `target`.
    pub(crate) fn change_target(&mut self, copy: ObjectId, index: u8, target: Target) {
        if let Some(item) = self.state_mut().stack_item_mut(copy) {
            item.cast_mut().change_target(usize::from(index), target);
        }
    }

    /// CR 707.10c, CR 115.7d: asks `chooser` whether to keep target number
    /// `index` of the copy `copy`, or change it to another legal target (the
    /// old engine's `change_targets_step`, N15). Not asked if no other target
    /// is legal, nor once the copy has no target `index`. The answer pushes
    /// the frame of the next target, so asking again asks this one again.
    ///
    /// CR 115.7d's "must not make an unchanged target illegal" is not checked
    /// (old-engine N15); it matters only for multi-target spells with
    /// distinctness rules.
    pub(crate) fn change_target_step(
        &mut self,
        t: &mut EffectTask,
        copy: ObjectId,
        index: u8,
        chooser: PlayerId,
    ) -> Flow {
        let Some(item) = self
            .state()
            .stack()
            .iter()
            .rev()
            .find(|i| i.is_spell() && i.object() == copy)
        else {
            return Flow::Continue;
        };
        let (you, i) = (item.controller(), usize::from(index));
        let (Some(&current), Some(&slot)) =
            (item.cast().targets().get(i), item.cast().slots().get(i))
        else {
            return Flow::Continue;
        };
        // What the copy's slot asks for, as its controller sees it (the
        // copy is on the stack, so its definition is its card's).
        let options: Vec<Target> = match (self.chars(copy), self.state().object(copy)) {
            (Some(c), Some(o)) => c
                .spell_targets()
                .get(usize::from(slot))
                .map(|spec| self.legal_targets(spec, you, Some(copy), o.card()))
                .unwrap_or_default()
                .into_iter()
                .filter(|&x| x != current && x != Target::Object(copy))
                .collect(),
            _ => Vec::new(),
        };
        if options.is_empty() {
            t.frames.push(Frame::ChangeTargets {
                copy,
                index: index.saturating_add(1),
                chooser,
            });
            return Flow::Continue;
        }
        let frame = Frame::ChangeTargets {
            copy,
            index,
            chooser,
        };
        let kind = DecisionKind::ChangeTarget {
            spell: copy,
            index,
            current,
            options,
        };
        self.effect_ask(t, frame, chooser, kind, cr::CHANGE_TARGET)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::card::{AbilityRef, AbilitySlot, CardPool, Keywords};
    use crate::counters::CounterKind;
    use crate::decision::{DecisionKind, Purpose};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{DefId, ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{
        CastCost, CastInfo, CopyValues, Duration, GameObject, LayerEffect, Place, PlayerState,
        StackItem, StackItemKind, Target, ZoneId,
    };
    use crate::testing::{
        BOLT, ISLAND, MOUNTAIN, MURDER, cast, choose, def_e4d, def_e4e, e4d, e4d_with, e4e,
        e4e_with, main_phase_in, pass_until, pass_until_resolved, put, stack_library, zone_names,
    };
    use mettle_types::CardType;

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const BF: ZoneId = ZoneId::Battlefield;

    const NEEDLE: &str = "
- name: Test Plain Reflection
  cost: \"{R}\"
  types: Sorcery
  abilities:
    - spell:
        targets: [{ what: { object: { types: [creature] } } }]
        effect:
          create_token_copy:
            of: { one: { target: 0 } }
            except: {}
- name: Test Needle
  cost: \"{R}\"
  types: Instant
  abilities:
    - spell:
        targets: [{ what: { player: opponent } }]
        effect: { lose_life: { who: { target: 0 }, amount: 1 } }
";

    fn game(extra: &str) -> Game {
        let pool = if extra.is_empty() {
            e4d()
        } else {
            e4d_with(extra)
        };
        main_phase_in(pool, 2, vec![MURDER; 20])
    }

    fn card(g: &Game, name: &str) -> crate::ids::DefId {
        g.pool()
            .by_name(name)
            .unwrap_or_else(|| panic!("no {name} in the pool"))
    }

    fn mountains(g: &mut Game, n: usize) {
        for _ in 0..n {
            put(g, MOUNTAIN, P1, BF);
        }
    }

    /// The objects on the battlefield that are tokens of the Copy token
    /// definition, in battlefield order.
    fn token_copies(g: &Game) -> Vec<ObjectId> {
        let def = g.pool().copy_token();
        g.state()
            .zone(BF)
            .iter()
            .copied()
            .filter(|&id| g.state().object(id).map(GameObject::card) == def)
            .collect()
    }

    fn name(g: &Game, id: ObjectId) -> String {
        let def = g
            .copiable_def(id)
            .unwrap_or_else(|| panic!("{id} has no definition"));
        g.pool().card_name(def).to_owned()
    }

    fn copy_effects(g: &Game) -> Vec<(Vec<ObjectId>, CopyValues, u64)> {
        g.state()
            .continuous()
            .effects()
            .iter()
            .filter_map(|e| match &e.effect {
                LayerEffect::Copy(cv) => Some((e.affected.to_vec(), cv.clone(), e.timestamp)),
                _ => None,
            })
            .collect()
    }

    #[test] // CR 707.2, Review Focus: only the copiable values are copied
    fn a_token_copy_takes_copiable_values_only() {
        let mut g = game("");
        let bear = put(&mut g, def_e4d("Test Bear"), P1, BF);
        let bear_def = def_e4d("Test Bear");
        g.put_counters(bear, CounterKind::PLUS_ONE, 1);
        // Test Growth: +3/+3 until end of turn.
        put(&mut g, def_e4d("Test Growth"), P1, ZoneId::Hand(P1));
        put(&mut g, crate::testing::FOREST, P1, BF);
        cast(&mut g, "Test Growth", &["Target Test Bear (P1)"]);
        pass_until_resolved(&mut g);
        let bear_pt = |g: &Game| {
            let c = g.chars(bear).unwrap_or_else(|| panic!("no chars"));
            (c.power(), c.toughness())
        };
        assert_eq!(bear_pt(&g), (Some(6), Some(6)));

        put(&mut g, def_e4d("Test Reflection"), P1, ZoneId::Hand(P1));
        mountains(&mut g, 3);
        cast(&mut g, "Test Reflection", &["Target Test Bear (P1)"]);
        pass_until_resolved(&mut g);

        let tokens = token_copies(&g);
        assert_eq!(tokens.len(), 1, "{:?}", g.events());
        let token = tokens[0];
        // What it is: Test Bear, 2/2 with the haste the effect gives it
        // (CR 707.9a), a token owned and controlled by P1, whose definition
        // is the Copy token (CR 111.1).
        assert_eq!(name(&g, token), "Test Bear");
        let o = g.state().object(token).unwrap_or_else(|| panic!("gone"));
        assert_eq!(Some(o.card()), g.pool().copy_token());
        assert_eq!((o.owner(), o.controller()), (P1, P1));
        assert!(o.counters().is_empty());
        let c = g.chars(token).unwrap_or_else(|| panic!("no chars"));
        assert_eq!((c.power(), c.toughness()), (Some(2), Some(2)));
        assert!(c.keywords().has(Keywords::HASTE));
        assert!(c.has_type(CardType::Creature));
        // What it is not: no pump, no counter of the Bear is copied (CR
        // 707.2); the Bear keeps its own (6/6).
        assert_eq!(bear_pt(&g), (Some(6), Some(6)));
        assert!(
            !g.chars(bear)
                .is_some_and(|c| c.keywords().has(Keywords::HASTE))
        );
        // The effect that makes it a Bear is the one value set, made after
        // the token (CR 613.7b), permanent (CR 707.2).
        let copies = copy_effects(&g);
        assert_eq!(
            copies
                .iter()
                .map(|(a, cv, _)| (a.clone(), cv.clone()))
                .collect::<Vec<_>>(),
            [(
                vec![token],
                CopyValues {
                    card: bear_def,
                    keywords: Keywords::HASTE,
                    subtypes: Default::default(),
                    granted: Default::default(),
                }
            )]
        );
        assert!(copies[0].2 > o.timestamp());
        assert!(
            g.state()
                .continuous()
                .effects()
                .iter()
                .filter(|e| matches!(e.effect, LayerEffect::ModifyPt { .. }))
                .all(|e| e.affected.as_slice() == [bear] && e.duration == Duration::EndOfTurn)
        );
        // The copy was there when the token was announced.
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::TokenCreated { object, card, .. }
                if *object == token && Some(*card) == g.pool().copy_token()))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 707.9b, Review Focus: the copy of a copy keeps the exception
    fn a_copy_of_a_copy_keeps_the_exception() {
        let mut g = game(NEEDLE);
        // P2's Bear, so the token (P1's) is told apart by its label.
        put(&mut g, def_e4d("Test Bear"), P2, BF);
        put(&mut g, def_e4d("Test Reflection"), P1, ZoneId::Hand(P1));
        let plain = card(&g, "Test Plain Reflection");
        put(&mut g, plain, P1, ZoneId::Hand(P1));
        mountains(&mut g, 4);
        cast(&mut g, "Test Reflection", &["Target Test Bear (P2)"]);
        pass_until_resolved(&mut g);
        let first = token_copies(&g)[0];
        assert!(
            g.chars(first)
                .is_some_and(|c| c.keywords().has(Keywords::HASTE))
        );
        // The second effect has no exception of its own.
        cast(&mut g, "Test Plain Reflection", &["Target Test Bear (P1)"]);
        pass_until_resolved(&mut g);
        let tokens = token_copies(&g);
        assert_eq!(tokens.len(), 2, "{:?}", g.events());
        let second = tokens[1];
        assert_eq!(name(&g, second), "Test Bear");
        assert!(
            g.chars(second)
                .is_some_and(|c| c.keywords().has(Keywords::HASTE))
        );
        assert_eq!(
            g.copiable_values(second),
            CopyValues {
                card: def_e4d("Test Bear"),
                keywords: Keywords::HASTE,
                subtypes: Default::default(),
                granted: Default::default(),
            }
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 603.6a, CR 707.2: the copied "enters" ability triggers
    fn a_token_copy_triggers_as_it_enters() {
        let mut g = game("");
        put(&mut g, def_e4d("Test Usurper"), P1, BF);
        put(&mut g, def_e4d("Test Reflection"), P1, ZoneId::Hand(P1));
        mountains(&mut g, 3);
        cast(&mut g, "Test Reflection", &["Target Test Usurper (P1)"]);
        pass_until_resolved(&mut g);
        let token = token_copies(&g)[0];
        // The token's trigger waits for a target.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
        choose(&mut g, "Target Test Usurper (P1)");
        assert!(g.state().stack().iter().any(|i| {
            i.object() == token && matches!(i.kind(), StackItemKind::Triggered { .. })
        }));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 614.1d, KD-11: a token copy enters tapped under Frost Orb
    fn a_token_copy_enters_tapped_under_frost_orb() {
        let mut g = game("");
        put(&mut g, def_e4d("Test Frost Orb"), P2, BF);
        put(&mut g, def_e4d("Test Bear"), P1, BF);
        put(&mut g, def_e4d("Test Reflection"), P1, ZoneId::Hand(P1));
        mountains(&mut g, 3);
        cast(&mut g, "Test Reflection", &["Target Test Bear (P1)"]);
        pass_until_resolved(&mut g);
        let token = token_copies(&g)[0];
        assert!(g.state().object(token).is_some_and(GameObject::tapped));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// P1 casts a Test Kicker Bolt at P2, `kicked` or not, and, in response,
    /// a Test Echo Mage, whose trigger targets the Bolt and resolves: the
    /// game waits for P1 to change the copy's target.
    fn mage_copies_bolt(kicked: bool) -> Game {
        let mut g = game("");
        put(&mut g, def_e4d("Test Kicker Bolt"), P1, ZoneId::Hand(P1));
        put(&mut g, def_e4d("Test Echo Mage"), P1, ZoneId::Hand(P1));
        mountains(&mut g, 6);
        choose(&mut g, "Cast Test Kicker Bolt");
        if g.pending().map(|d| d.kind.tag()) == Some("Optional") {
            choose(&mut g, if kicked { "Kick" } else { "Don't kick" });
        }
        choose(&mut g, "Target P2");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("PayMana"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        cast(&mut g, "Test Echo Mage", &[]);
        pass_until(&mut g, |g| {
            g.pending().is_some_and(|d| d.kind.tag() == "ChooseTarget")
        });
        choose(&mut g, "Target Test Kicker Bolt");
        pass_until(&mut g, |g| {
            g.pending().is_some_and(|d| d.kind.tag() == "ChangeTarget")
        });
        g
    }

    fn life(g: &Game, p: PlayerId) -> i64 {
        g.state()
            .player(p)
            .map_or(0, crate::state::PlayerState::life)
    }

    #[test] // CR 707.2, CR 707.10, KD-12: the copy is kicked, as the Bolt is
    fn echo_mage_copies_a_kicked_bolt_kicked() {
        let mut g = mage_copies_bolt(true);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Keep target P2");
        // The copy is on top of the stack, above the Bolt.
        let stack: Vec<_> = g.state().stack().iter().map(StackItem::object).collect();
        assert_eq!(stack.len(), 2, "{stack:?}");
        let copy = stack[1];
        assert!(g.state().object(copy).is_some_and(GameObject::is_copy));
        let item = &g.state().stack()[1];
        assert!(item.cast().kicked());
        assert_eq!(item.cast().targets(), [Target::Player(P2)]);
        let before = life(&g, P2);
        pass_until(&mut g, |g| g.state().stack().len() == 1);
        assert_eq!(life(&g, P2), before - 4);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 707.10: the copy is not cast, so nothing triggers on a cast
    fn a_spell_copy_is_not_cast() {
        let mut g = game("");
        put(&mut g, def_e4d("Test Leech"), P2, BF);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Stack);
        g.state_mut()
            .stack_item_mut(bolt)
            .unwrap_or_else(|| panic!("no item"))
            .cast_mut()
            .add_target(Target::Player(P2), 0);
        let from = g.events().len();
        let copy = g.copy_spell(bolt, P1).unwrap_or_else(|| panic!("no copy"));
        let events = &g.events()[from..];
        assert!(
            events.iter().any(
                |e| matches!(e, Event::CopyCreated { object, of } if *object == copy && *of == bolt)
            ),
            "{events:?}"
        );
        assert!(!events.iter().any(|e| matches!(e, Event::SpellCast { .. })));
        assert!(g.state().pending_triggers().is_empty());
        // Above the spell, with its choices, under its new controller.
        let stack: Vec<_> = g.state().stack().iter().map(StackItem::object).collect();
        assert_eq!(stack, [bolt, copy]);
        assert_eq!(
            g.state().stack()[1].cast().targets(),
            g.state().stack()[0].cast().targets()
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 707.10: only a spell on the stack is copied
    fn a_spell_off_the_stack_is_not_copied() {
        let mut g = game("");
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let bear = put(&mut g, def_e4d("Test Bear"), P1, BF);
        assert_eq!(g.copy_spell(bolt, P1), None);
        assert_eq!(g.copy_spell(bear, P1), None);
    }

    #[test] // CR 707.10c, CR 115.7d: the copy's controller chooses
    fn change_target_offers_the_other_legal_targets() {
        let mut g = mage_copies_bolt(false);
        let d = g
            .pending()
            .cloned()
            .unwrap_or_else(|| panic!("no decision"));
        assert_eq!((d.player, d.cr.to_string()), (P1, "115.7d".to_owned()));
        // Not the current target, and not the copy itself.
        assert_eq!(
            g.option_labels(),
            [
                "Keep target P2",
                "New target P1",
                "New target Test Echo Mage (P1)"
            ]
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "New target P1");
        let copy_item = &g.state().stack()[1];
        let bolt_item = &g.state().stack()[0];
        assert_eq!(copy_item.cast().targets(), [Target::Player(P1)]);
        assert_eq!(bolt_item.cast().targets(), [Target::Player(P2)]);
        let before = life(&g, P1);
        pass_until(&mut g, |g| g.state().stack().len() == 1);
        // Not kicked: 2.
        assert_eq!(life(&g, P1), before - 2);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 115.7d: with no other legal target, nothing is asked
    fn change_target_is_not_asked_without_another_target() {
        let mut g = game(NEEDLE);
        let needle = card(&g, "Test Needle");
        put(&mut g, needle, P1, ZoneId::Hand(P1));
        put(&mut g, def_e4d("Test Echo Mage"), P1, ZoneId::Hand(P1));
        mountains(&mut g, 4);
        cast(&mut g, "Test Needle", &["Target P2"]);
        cast(&mut g, "Test Echo Mage", &[]);
        pass_until(&mut g, |g| {
            g.pending().is_some_and(|d| d.kind.tag() == "ChooseTarget")
        });
        choose(&mut g, "Target Test Needle");
        let copied = |g: &Game| {
            g.state().stack().iter().any(|i| {
                g.state()
                    .object(i.object())
                    .is_some_and(GameObject::is_copy)
            })
        };
        pass_until(&mut g, copied);
        // The copy is on the stack, with no question about its target.
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(g.state().stack().len(), 2);
        assert!(copied(&g));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5e: a copy that left the stack ceases to exist
    fn a_spell_copy_ceases_to_exist_off_the_stack() {
        let mut g = game("");
        let bolt = put(&mut g, BOLT, P1, ZoneId::Stack);
        let copy = g.copy_spell(bolt, P1).unwrap_or_else(|| panic!("no copy"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        let from = g.events().len();
        let moved = g
            .move_object(MoveRequest::new(copy, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        assert!(g.events()[from..].iter().any(|e| matches!(
            e,
            Event::ZoneChange { from: ZoneId::Stack, to: ZoneId::Graveyard(P1), old, new, .. }
                if *old == copy && *new == moved
        )));
        // Until the next check of state-based actions it is in the graveyard
        // and no card of P1's deck (7), and the cache holds it.
        assert_eq!(g.runtime().caches().copies_left(), [moved]);
        assert!(g.state().object(moved).is_some_and(GameObject::is_copy));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        g.ask_again();
        assert!(g.state().object(moved).is_none());
        assert!(g.runtime().caches().copies_left().is_empty());
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5e: a copy the cache lost breaks the invariant
    fn a_spell_copy_the_cache_lost_breaks_the_invariant() {
        let mut g = game("");
        let bolt = put(&mut g, BOLT, P1, ZoneId::Stack);
        let copy = g.copy_spell(bolt, P1).unwrap_or_else(|| panic!("no copy"));
        g.move_object(MoveRequest::new(copy, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.runtime_mut().caches_mut().take_copies_left();
        let e = g.check_invariants().err().unwrap_or_default();
        assert!(e.contains("the copies off the stack"), "{e}");
    }

    #[test] // Q55: no object is created on the stack without its item
    fn an_object_on_the_stack_comes_with_its_item() {
        let mut g = game("");
        let before = g.state().zone(ZoneId::Stack).len();
        let made = g.create_object_with(BOLT, P1, P1, ZoneId::Stack, Place::Top, None);
        assert_eq!(made, None);
        assert_eq!(g.state().zone(ZoneId::Stack).len(), before);
        // And an item belongs to the stack alone.
        let made = g.create_object_with(
            BOLT,
            P1,
            P1,
            ZoneId::Hand(P1),
            Place::Top,
            Some(CastInfo::new(ZoneId::Hand(P1), 0)),
        );
        assert_eq!(made, None);
        assert!(g.state().stack().is_empty());
    }

    /// P1's Test Scepter has imprinted a Test Bolt, and its activated ability
    /// is resolving: the outer "may" is asked.
    fn scepter_resolving(extra: &str) -> (Game, ObjectId) {
        let pool = if extra.is_empty() {
            crate::testing::e4e()
        } else {
            crate::testing::e4e_with(extra)
        };
        let scepter_card = pool
            .by_name("Test Scepter")
            .unwrap_or_else(|| panic!("no Test Scepter"));
        let mut g = main_phase_in(pool, 2, vec![MURDER; 20]);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, scepter_card, P1, ZoneId::Hand(P1));
        mountains(&mut g, 4);
        cast(&mut g, "Test Scepter", &[]);
        pass_until_resolved(&mut g);
        choose(&mut g, "Yes");
        let bolt = g.state().zone(ZoneId::Exile)[0];
        if !extra.is_empty() {
            let rule = card(&g, "Test Hush");
            put(&mut g, rule, P2, BF);
        }
        let label = g
            .option_labels()
            .into_iter()
            .find(|l| l.starts_with("Activate Test Scepter"))
            .unwrap_or_else(|| panic!("no activation in {:?}", g.option_labels()));
        choose(&mut g, &label);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        assert_eq!(g.option_labels(), ["No", "Yes"]);
        (g, bolt)
    }

    fn may(g: &mut Game, label: &str) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(g, label);
    }

    /// The copy the outer "may" made of `of`.
    fn copy_made(g: &Game, of: ObjectId) -> ObjectId {
        g.events()
            .iter()
            .find_map(|e| match e {
                Event::CopyCreated { object, of: o } if *o == of => Some(*object),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no copy: {:?}", g.events()))
    }

    #[test] // CR 707.12, CR 608.2g, CR 118.9
    fn the_scepter_casts_a_copy_without_paying() {
        let (mut g, bolt) = scepter_resolving("");
        may(&mut g, "Yes");
        let copy = copy_made(&g, bolt);
        let o = g.state().object(copy).unwrap_or_else(|| panic!("no copy"));
        assert_eq!((o.owner(), o.controller(), o.is_copy()), (P1, P1, true));
        assert_eq!(g.state().zone_of(copy), Some(ZoneId::Exile));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        let priority = g.state().turn().priority();
        may(&mut g, "Yes");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.cr.to_string()),
            ("ChooseTarget", "601.2c".to_owned())
        );
        // CR 608.2g: casting during resolution gives nobody priority.
        assert_eq!(g.state().turn().priority(), priority);
        let from = g.events().len();
        may(&mut g, "Target P2");
        let events = &g.events()[from..];
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::SpellCast { player: P1, .. })),
            "{events:?}"
        );
        // The ability has finished; the copy is the only item, paid nothing.
        let items = g.state().stack();
        assert_eq!(items.len(), 1);
        assert!(items[0].is_spell());
        assert_eq!(items[0].cast().cost(), CastCost::WithoutPaying);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        let before = life(&g, P2);
        pass_until_resolved(&mut g);
        assert_eq!(life(&g, P2), before - 3);
        // The copy ceased to exist in the graveyard (CR 704.5e); the
        // imprinted card stays in exile.
        assert!(g.state().zone(ZoneId::Graveyard(P1)).is_empty());
        assert_eq!(g.state().zone(ZoneId::Exile), [bolt]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 704.5e: a copy of a card left in exile ceases to exist
    fn an_uncast_copy_ceases_to_exist() {
        let (mut g, bolt) = scepter_resolving("");
        may(&mut g, "Yes");
        let copy = copy_made(&g, bolt);
        let from = g.events().len();
        may(&mut g, "No");
        assert!(g.state().object(copy).is_none());
        assert_eq!(g.state().zone(ZoneId::Exile), [bolt]);
        assert!(
            !g.events()[from..]
                .iter()
                .any(|e| matches!(e, Event::ZoneChange { .. } | Event::SpellCast { .. }))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    const HUSH: &str = "
- name: Test Hush
  cost: \"{W}\"
  types: Enchantment
  abilities:
    - static: { effect: { cant_cast: { who: opponent, spells: { types: [instant] } } } }
";

    #[test] // CR 101.2, CR 601.3: the inner "may" is asked, and nothing is cast
    fn a_cast_blocked_by_a_rule_does_nothing() {
        let (mut g, bolt) = scepter_resolving(HUSH);
        may(&mut g, "Yes");
        let copy = copy_made(&g, bolt);
        let from = g.events().len();
        may(&mut g, "Yes");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert!(g.state().stack().is_empty());
        assert!(g.state().object(copy).is_none());
        assert!(
            !g.events()[from..]
                .iter()
                .any(|e| matches!(e, Event::SpellCast { .. }))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    /// A warded Mimic: one printed ability, and the one it makes, before the
    /// granted ability.
    const WARDED_MIMIC: &str = "
- name: Test Warded Mimic
  cost: \"{1}{U}\"
  types: Creature — Shapeshifter
  pt: [0, 0]
  abilities:
    - keyword: { ward: [{ mana: \"{2}\" }] }
    - replacement:
        event: { would_enter: { this: true } }
        instead:
          enter_as_copy:
            of: { types: [creature] }
            except:
              abilities:
                - triggered:
                    trigger: { becomes_target: { by: any, what: { this: true } } }
                    effect: { sacrifice: { who: you, what: { one: this } } }
";

    const GATE: &str = "
- name: Test Gate
  cost: \"{2}\"
  types: Artifact
  abilities:
    - replacement:
        event: { would_enter: { types: [artifact], controller: opponent } }
        instead: enters_tapped
";

    /// A mimic that lives as itself, and a search that puts it onto the
    /// battlefield tapped.
    const TAPPED_MIMIC: &str = "
- name: Test Tough Mimic
  cost: \"{1}{U}\"
  types: Creature — Shapeshifter
  pt: [1, 1]
  abilities:
    - replacement:
        event: { would_enter: { this: true } }
        instead:
          enter_as_copy:
            of: { types: [creature] }
            except: {}

- name: Test Diver
  cost: \"{U}\"
  types: Sorcery
  abilities:
    - spell:
        effect:
          seq:
            - search: { who: you, filter: { types: [creature] }, count: 1, to: battlefield_tapped, reveal: false }
            - shuffle: you
";

    fn e4e_game(pool: Arc<CardPool>) -> Game {
        main_phase_in(pool, 2, vec![MURDER; 20])
    }

    fn by_name(g: &Game, name: &str) -> DefId {
        card(g, name)
    }

    /// P1 casts `mimic` with two Islands and passes until it resolves.
    fn cast_mimic(g: &mut Game, mimic: &str) {
        let def = by_name(g, mimic);
        put(g, def, P1, ZoneId::Hand(P1));
        put(g, ISLAND, P1, BF);
        put(g, ISLAND, P1, BF);
        cast(g, mimic, &[]);
        pass_until_resolved(g);
    }

    /// The battlefield object of card `def`.
    fn of_card(g: &Game, def: DefId) -> ObjectId {
        g.state()
            .zone(BF)
            .iter()
            .copied()
            .rev()
            .find(|&id| g.state().object(id).map(GameObject::card) == Some(def))
            .unwrap_or_else(|| panic!("not on the battlefield: {}", g.pool().card_name(def)))
    }

    /// P1's Mimic enters as a copy of P2's Test Herald, and the copied
    /// "enters" trigger resolves.
    fn mimic_of_herald(pool: Arc<CardPool>, mimic: &str) -> (Game, ObjectId) {
        let mut g = e4e_game(pool);
        let herald = by_name(&g, "Test Herald");
        put(&mut g, herald, P2, BF);
        cast_mimic(&mut g, mimic);
        choose(&mut g, "Copy Test Herald (P2)");
        choose(&mut g, "Target P2");
        pass_until_resolved(&mut g);
        let def = by_name(&g, mimic);
        let id = of_card(&g, def);
        (g, id)
    }

    /// P1 passes and P2 casts Test Bolt at what `target` names.
    fn p2_bolts(g: &mut Game, target: &str) {
        put(g, BOLT, P2, ZoneId::Hand(P2));
        put(g, MOUNTAIN, P2, BF);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        cast(g, "Test Bolt", &[target]);
    }

    /// The abilities of the triggered items on the stack.
    fn triggers_on_stack(g: &Game) -> Vec<AbilityRef> {
        g.state()
            .stack()
            .iter()
            .filter_map(|i| match i.kind() {
                StackItemKind::Triggered { ability, .. } => Some(ability),
                _ => None,
            })
            .collect()
    }

    fn granted_at(card: DefId, i: u16) -> AbilityRef {
        AbilityRef {
            card,
            face: 0,
            slot: AbilitySlot::Granted(i),
        }
    }

    #[test] // CR 707.5, CR 614.12a: asked even with one choice; none, unasked
    fn a_mimic_asks_what_to_copy_even_with_one_choice() {
        let mut g = e4e_game(e4e());
        let herald = put(&mut g, def_e4e("Test Herald"), P2, BF);
        cast_mimic(&mut g, "Test Mimic");
        let d = g.pending().unwrap_or_else(|| panic!("no decision"));
        let DecisionKind::ChooseCard {
            source,
            purpose,
            cards,
        } = &d.kind
        else {
            panic!("{:?}", d.kind);
        };
        let mimic = *source;
        assert_eq!(d.player, P1);
        assert_eq!(*purpose, Purpose::Copy);
        assert_eq!(cards.as_slice(), [None, Some(herald)]);
        assert_eq!(d.cr.to_string(), "608.2d");
        assert_eq!(g.option_labels(), ["Stop", "Copy Test Herald (P2)"]);
        // A permanent is no card to copy (CR 707.12).
        assert_eq!(g.copy_card(herald, P1), None);
        // The object stays where it was meanwhile (CR 614.6).
        assert_eq!(g.state().zone_of(mimic), Some(ZoneId::Stack));
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::Replaced { source, .. } if *source == mimic))
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(&mut g, "Stop");
        // As itself, a 0/0 (CR 704.5f).
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Mimic"]);

        let mut g = e4e_game(e4e());
        cast_mimic(&mut g, "Test Mimic");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Mimic"]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 707.9a, CR 613.1a
    fn a_mimic_copy_has_illusion_and_the_granted_trigger() {
        let (mut g, mimic) = mimic_of_herald(e4e(), "Test Mimic");
        let c = g.chars(mimic).unwrap_or_else(|| panic!("no chars"));
        assert_eq!(c.name(), "Test Herald");
        assert!(c.has_subtype(g.pool().subtype_id("Illusion")));
        assert!(c.has_subtype(g.pool().subtype_id("Soldier")));
        let granted = granted_at(def_e4e("Test Mimic"), 1);
        assert_eq!(c.granted(), [granted]);
        p2_bolts(&mut g, "Target Test Herald (P1)");
        assert_eq!(triggers_on_stack(&g), [granted]);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        pass_until(&mut g, |g| triggers_on_stack(g).is_empty());
        assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Mimic"]);
        assert!(
            g.events()
                .iter()
                .any(|e| matches!(e, Event::Sacrificed { object } if *object == mimic))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 707.9a: the old engine's hidden index follows every ability
    fn a_granted_abilitys_slot_follows_the_granters_abilities() {
        // Ward is printed ability 0 and the replacement 1; ward's trigger is
        // the old engine's ability 2 (the printed count), so the granted one
        // is ability 3.
        let (mut g, mimic) = mimic_of_herald(e4e_with(WARDED_MIMIC), "Test Warded Mimic");
        let granted = granted_at(by_name(&g, "Test Warded Mimic"), 3);
        assert_eq!(
            g.chars(mimic).map(|c| c.granted().to_vec()),
            Some(vec![granted])
        );
        p2_bolts(&mut g, "Target Test Herald (P1)");
        assert_eq!(triggers_on_stack(&g), [granted]);
    }

    #[test] // CR 707.5, CR 603.6a: the copied "enters" ability triggers
    fn the_copied_enters_trigger_fires() {
        let (g, mimic) = mimic_of_herald(e4e(), "Test Mimic");
        assert_eq!(g.state().player(P2).map(PlayerState::life), Some(18));
        assert_eq!(name(&g, mimic), "Test Herald");
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 614.1c, CR 616.1f, decided 11 of plan E4f
    fn an_outer_tapped_move_keeps_an_entering_copy_tapped() {
        for (pick, enters_as) in [
            ("Copy Test Wall (P2)", "Test Wall"),
            ("Stop", "Test Tough Mimic"),
        ] {
            let mut g = e4e_game(e4e_with(TAPPED_MIMIC));
            let wall = by_name(&g, "Test Wall");
            put(&mut g, wall, P2, BF);
            stack_library(&mut g, P1, &["Test Tough Mimic"]);
            let diver = by_name(&g, "Test Diver");
            put(&mut g, diver, P1, ZoneId::Hand(P1));
            put(&mut g, ISLAND, P1, BF);
            cast(&mut g, "Test Diver", &[]);
            pass_until_resolved(&mut g);
            choose(&mut g, "Find Test Tough Mimic");
            let from = g.events().len();
            choose(&mut g, pick);
            let mimic = of_card(&g, by_name(&g, "Test Tough Mimic"));
            assert_eq!(name(&g, mimic), enters_as);
            assert!(
                g.state().object(mimic).is_some_and(GameObject::tapped),
                "{pick}"
            );
            // It never was untapped there: nothing tapped it.
            assert!(
                !g.events()[from..]
                    .iter()
                    .any(|e| matches!(e, Event::Tapped { .. }))
            );
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test] // CR 614.12, CR 707.5: judged as the copy
    fn entering_replacements_judge_the_copy() {
        for (pick, tapped) in [("Copy Test Sentinel (P2)", true), ("Stop", false)] {
            let mut g = e4e_game(e4e_with(GATE));
            let gate = by_name(&g, "Test Gate");
            put(&mut g, gate, P2, BF);
            let sentinel = by_name(&g, "Test Sentinel");
            put(&mut g, sentinel, P2, BF);
            cast_mimic(&mut g, "Test Mimic");
            choose(&mut g, pick);
            if tapped {
                let mimic = of_card(&g, by_name(&g, "Test Mimic"));
                assert!(g.state().object(mimic).is_some_and(GameObject::tapped));
            } else {
                // As itself it is no artifact; a 0/0 (CR 704.5f).
                assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Mimic"]);
            }
            g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test] // CR 707.9b: a copy of a copy has the granted ability twice
    fn a_copy_of_a_mimic_copy_has_the_trigger_twice() {
        let (mut g, first) = mimic_of_herald(e4e(), "Test Mimic");
        cast_mimic(&mut g, "Test Mimic");
        choose(&mut g, "Copy Test Herald (P1)");
        choose(&mut g, "Target P2");
        pass_until_resolved(&mut g);
        let second = of_card(&g, def_e4e("Test Mimic"));
        assert_ne!(first, second);
        let granted = granted_at(def_e4e("Test Mimic"), 1);
        assert_eq!(
            g.copiable_values(second).granted.as_slice(),
            [granted, granted]
        );
        assert_eq!(g.copiable_values(second).subtypes.len(), 1);
        // Only the second Mimic is a Test Herald of P1's now.
        g.move_object(MoveRequest::new(first, ZoneId::Graveyard(P1)));
        g.ask_again();
        p2_bolts(&mut g, "Target Test Herald (P1)");
        let d = g.pending().unwrap_or_else(|| panic!("no decision"));
        assert_eq!(d.player, P1);
        assert!(
            matches!(&d.kind, DecisionKind::OrderTriggers { triggers }
                if triggers.as_slice() == [(second, granted), (second, granted)]),
            "{:?}",
            d.kind
        );
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(triggers_on_stack(&g), [granted, granted]);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
