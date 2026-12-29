//! What an effect refers to while it resolves (H4): numbers, players,
//! objects, sets of objects, conditions, what it knows of objects it moved
//! (CR 608.2h), and the one filter judge (decided 19).

use smallvec::{SmallVec, smallvec};

use super::{EffectCtx, Known};
use crate::card::effect::{Cond, ObjRef, ObjSet, PlayerSel, Qty, Recipient};
use crate::card::filter::{Filter, FilterZone};
use crate::chars::Chars;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::{GameObject, PlayerState, Step, Target, ZoneId};

impl Game {
    /// A number (CR 107.1). It can be below 0; [`Game::amount`] clamps.
    pub(crate) fn quantity(&self, ctx: &EffectCtx, q: &Qty) -> i64 {
        match q {
            Qty::Fixed(n) => *n,
            Qty::X => i64::from(ctx.x),
            Qty::PowerOf(r) => self
                .object_refs(ctx, r)
                .first()
                .and_then(|id| self.known(ctx, *id))
                .map_or(0, |k| i64::from(k.power)),
            // CR 202.3e: a spell's mana value counts the X chosen for it
            // while it is on the stack, also in what was last known of it
            // there (KD-9: the old engine reads the printed mana value).
            Qty::ManaValueOf(r) => self
                .object_refs(ctx, r)
                .first()
                .and_then(|id| self.known(ctx, *id))
                .map_or(0, |k| i64::from(k.mana_value)),
            Qty::Count(f) => {
                let n = self
                    .filter_zone_objects(f.zone)
                    .into_iter()
                    .filter(|id| self.matches(f, *id, ctx.controller, Some(ctx)))
                    .count();
                i64::try_from(n).unwrap_or(i64::MAX)
            }
            Qty::MostDiscarded => ctx.discarded.iter().copied().max().map_or(0, i64::from),
            Qty::LifeOf(p) => self
                .player_ref(ctx, p)
                .and_then(|p| self.state().player(p))
                .map_or(0, PlayerState::life),
            // CR 401.3
            Qty::CardsInLibrary(p) => self.player_ref(ctx, p).map_or(0, |p| {
                i64::try_from(self.state().zone(ZoneId::Library(p)).len()).unwrap_or(i64::MAX)
            }),
            // The old engine's rounding, which matters only below 0.
            Qty::HalfRoundedUp(q) => {
                let n = self.quantity(ctx, q);
                n / 2 + n % 2
            }
            // "That much" (CR 119.9, CR 119.3): what the trigger saw.
            Qty::TriggeringAmount => ctx.trigger.as_ref().map_or(0, |t| i64::from(t.amount)),
            // CR 122.1: an object that left the battlefield has none (CR
            // 122.2); one that is gone is no object any more (CR 400.7).
            Qty::CountersOn(r, k) => self
                .object_refs(ctx, r)
                .first()
                .and_then(|id| self.state().object(*id))
                .map_or(0, |o| i64::from(o.counter(*k))),
            // S11: the permanents the player controls matching the filter
            // (lowering took the filter's own controller away); the
            // battlefield's list has no phased-out one (CR 702.26b).
            Qty::CountOf { filter, controller } => {
                let Some(p) = self.player_ref(ctx, controller) else {
                    return 0;
                };
                let n = self
                    .state()
                    .zone(ZoneId::Battlefield)
                    .iter()
                    .filter(|id| {
                        self.state()
                            .object(**id)
                            .is_some_and(|o| o.controller() == p)
                            && self.matches(filter, **id, ctx.controller, Some(ctx))
                    })
                    .count();
                i64::try_from(n).unwrap_or(i64::MAX)
            }
            // CR 510.2, decided 6 of plan E4h (S4): the turn's record but
            // the controller, those who have left the game too, as the old
            // engine counts them.
            Qty::OpponentsDealtCombatDamageThisTurn => {
                let damaged = self.state().turn().combat_damaged();
                let n = damaged.iter().filter(|&&p| p != ctx.controller).count();
                i64::try_from(n).unwrap_or(i64::MAX)
            }
        }
    }

    /// CR 107.1b: an amount of cards, life or damage below 0 is 0.
    pub(crate) fn amount(&self, ctx: &EffectCtx, q: &Qty) -> u32 {
        u32::try_from(self.quantity(ctx, q).max(0)).unwrap_or(u32::MAX)
    }

    /// The player `p` names; `None` for nobody (an illegal target, CR
    /// 608.2b) or a player who left the game (CR 800.4a).
    pub(crate) fn player_ref(&self, ctx: &EffectCtx, p: &PlayerSel) -> Option<PlayerId> {
        let who = match p {
            PlayerSel::You => Some(ctx.controller),
            PlayerSel::Each => ctx.each,
            PlayerSel::Target(n) => ctx.targets.iter().find_map(|&(slot, t)| match t {
                Target::Player(p) if slot == *n => Some(p),
                _ => None,
            }),
            // From what the effect knows of it (CR 608.2h).
            PlayerSel::ControllerOf(r) => self
                .object_refs(ctx, r)
                .first()
                .and_then(|id| self.known(ctx, *id))
                .map(|k| k.controller),
            // "That player": the one the trigger saw.
            PlayerSel::Triggering => ctx.trigger.as_ref().and_then(|t| t.player),
        };
        who.filter(|p| self.in_game(*p))
    }

    /// The objects `r` names: the source, or a slot's legal object targets.
    pub(crate) fn object_refs(&self, ctx: &EffectCtx, r: &ObjRef) -> SmallVec<[ObjectId; 2]> {
        match r {
            // CR 400.7j: where this effect moved it to, as in the old engine
            // ("this" is the Gemstone Caverns it put onto the battlefield,
            // decided 8 of plan E4g).
            ObjRef::This => smallvec![ctx.source_now()],
            ObjRef::Target(n) => ctx
                .targets
                .iter()
                .filter_map(|&(slot, t)| match t {
                    Target::Object(id) if slot == *n => Some(id),
                    _ => None,
                })
                .collect(),
            // "That spell", "that creature": the object the trigger saw.
            ObjRef::Triggering => ctx
                .trigger
                .as_ref()
                .and_then(|t| t.object)
                .into_iter()
                .collect(),
            // CR 607.2a: all of them; a reference to one takes the first.
            ObjRef::Remembered(name) => self.remembered(ctx, *name),
        }
    }

    /// Who or what `r` names to be dealt damage: a whole target slot,
    /// players and objects, in the order chosen.
    pub(crate) fn recipients(&self, ctx: &EffectCtx, r: &Recipient) -> SmallVec<[Target; 2]> {
        match r {
            Recipient::Target(n) => ctx
                .targets
                .iter()
                .filter(|(slot, _)| slot == n)
                .map(|&(_, t)| t)
                .collect(),
            Recipient::Player(p) => self
                .player_ref(ctx, p)
                .map(Target::Player)
                .into_iter()
                .collect(),
            Recipient::Object(r) => self
                .object_refs(ctx, r)
                .into_iter()
                .map(Target::Object)
                .collect(),
        }
    }

    /// The objects `s` names now (CR 608.2h). A chosen set names none here:
    /// its members are picked (H5).
    pub(crate) fn set_now(&self, ctx: &EffectCtx, s: &ObjSet) -> Vec<ObjectId> {
        match s {
            ObjSet::One(r) => self.object_refs(ctx, r).into_vec(),
            ObjSet::All(f) => self
                .filter_zone_objects(f.zone)
                .into_iter()
                .filter(|id| self.matches(f, *id, ctx.controller, Some(ctx)))
                .collect(),
            // Top first.
            ObjSet::TopOfLibrary { owner, count } => match self.player_ref(ctx, owner) {
                Some(p) => {
                    let n = usize::try_from(self.amount(ctx, count)).unwrap_or(usize::MAX);
                    let library = self.state().zone(ZoneId::Library(p));
                    library.iter().rev().take(n).copied().collect()
                }
                None => Vec::new(),
            },
            ObjSet::ChosenFrom { .. } => Vec::new(),
        }
    }

    pub(crate) fn condition(&self, ctx: &EffectCtx, c: &Cond) -> bool {
        match c {
            Cond::AtLeast(a, b) => self.quantity(ctx, a) >= self.quantity(ctx, b),
            Cond::Not(c) => !self.condition(ctx, c),
            // CR 903.3d, decided 10 of plan E4f.
            Cond::ControlCommander => self.controls_commander(ctx.controller),
            // CR 702.33d: the spell whose effect this is was kicked.
            Cond::Kicked => self
                .state()
                .stack_item(ctx.source)
                .is_some_and(|i| i.is_spell() && i.cast().kicked()),
            // Decided 17, L9: this ability of its source hasn't added mana
            // this turn.
            Cond::UnusedThisTurn => !self
                .state()
                .turn()
                .activated_this_turn(ctx.source, ctx.ability.slot),
            // CR 702.24a, decided 15: "if this permanent is on the
            // battlefield"; one that left and came back is a new object (CR
            // 400.7), so it is not.
            // CR 702.26b: not there while phased out.
            Cond::OnBattlefield(r) => self
                .object_refs(ctx, r)
                .first()
                .is_some_and(|id| self.on_battlefield(*id)),
            // Decided 10 of plan E4g: the source while it is still the same
            // object, on the battlefield phased out or not (as the old
            // engine reads it), else what it last was (CR 608.2h; the old
            // engine reads false, a KD candidate).
            Cond::ThisTapped => match self.state().object(ctx.source) {
                Some(o) => o.tapped(),
                None => self.known(ctx, ctx.source).is_some_and(|k| k.tapped),
            },
            // CR 506.1, decided 5 of plan E4h: a step of the combat phase,
            // in anyone's turn.
            Cond::InCombat => matches!(
                self.state().turn().step(),
                Step::BeginCombat
                    | Step::DeclareAttackers
                    | Step::DeclareBlockers
                    | Step::FirstStrikeDamage
                    | Step::CombatDamage
                    | Step::EndCombat
            ),
            // Decided 8 of plan E4h, S7: the top card of the player's
            // library matches (its filter has no zone); an empty library
            // doesn't.
            Cond::TopOfLibraryMatches { who, filter } => self
                .player_ref(ctx, who)
                .and_then(|p| self.state().zone(ZoneId::Library(p)).last().copied())
                .is_some_and(|top| self.matches(filter, top, ctx.controller, Some(ctx))),
        }
    }

    /// What the effect knows of `id` (CR 608.2h): its values now while it
    /// exists, else what was recorded as the effect moved it, else what its
    /// dies trigger saw it last was (CR 603.10a), else nothing.
    pub(crate) fn known(&self, ctx: &EffectCtx, id: ObjectId) -> Option<Known> {
        self.known_of(id)
            .or_else(|| ctx.lki.iter().find(|(k, _)| *k == id).map(|&(_, k)| k))
            .or_else(|| ctx.looked_back_at(id))
    }

    /// What `id` is now, while it exists: what will be its last known
    /// information once it is gone (CR 608.2h, CR 603.10a).
    pub(crate) fn known_of(&self, id: ObjectId) -> Option<Known> {
        let o = self.state().object(id)?;
        let c = self.chars(id);
        // CR 202.3e: X is the number chosen for a spell on the stack, and 0
        // elsewhere.
        let x = match self.state().zone_of(id) {
            Some(ZoneId::Stack) => self
                .state()
                .stack_item(id)
                .filter(|i| i.is_spell())
                .map_or(0, |i| i.cast().x()),
            _ => 0,
        };
        let now = c.unwrap_or_else(|| Chars::printed(self.pool(), o.card()));
        Some(Known {
            power: c.and_then(|c| c.power()).unwrap_or(0),
            toughness: c.and_then(|c| c.toughness()).unwrap_or(0),
            controller: o.controller(),
            owner: o.owner(),
            card: o.card(),
            mana_value: c.map_or(0, |c| c.mana_value(x)),
            copiable: now.def_id(),
            types: now.types(),
            supertypes: now.supertypes(),
            colors: now.colors(),
            abilities: now.has_abilities(),
            keywords: now.keywords(),
            tapped: o.tapped(),
        })
    }

    /// Records what the effect knows of `id` before it moves it (CR 608.2h).
    pub(crate) fn record_known(&self, ctx: &mut EffectCtx, id: ObjectId) {
        if let Some(k) = self.known(ctx, id) {
            ctx.lki.push((id, k));
        }
    }

    /// The one filter judge (decided 19): whether object `id` matches `f`
    /// for a spell or ability controlled by `you`. Types, supertypes and
    /// subtypes match any one listed, and "not" fields none of theirs (the old
    /// `matches_filter`). The zone is checked only when the filter names one
    /// (R6). A name store needs the effect's context: without it, or with no
    /// name in the store, nothing matches. "This" and "other" are about the
    /// context's source (E4b decided 10): without a context there is no
    /// source, so "this" matches nothing and "other" excludes nothing, as
    /// the old `matches_filter` with no source. An object that is gone
    /// matches nothing, but the one a dies trigger looks back at (CR
    /// 603.10a) or a trigger on tapping for mana sees its cost take away
    /// (CR 113.7a): it is judged on what it last was, its printed
    /// characteristics and last controller (decided 6, the old
    /// `def_matches`), on the battlefield.
    pub(crate) fn matches(
        &self,
        f: &Filter,
        id: ObjectId,
        you: PlayerId,
        ctx: Option<&EffectCtx>,
    ) -> bool {
        let (c, controller, owner, card, gone) = match (self.state().object(id), self.chars(id)) {
            (Some(o), Some(c)) => (c, o.controller(), o.owner(), o.card(), false),
            _ => match ctx.and_then(|ctx| ctx.looked_back_at(id)) {
                Some(k) => {
                    let printed = Chars::looked_back(self.pool(), &k);
                    (printed, k.controller, k.owner, k.card, true)
                }
                None => return false,
            },
        };
        if !self.relation_fits(f, id, ctx.map(|ctx| ctx.source)) {
            return false;
        }
        // The characteristics and the controller (CR 109.5).
        if !c.fits(f, controller, you) {
            return false;
        }
        if f.owner.is_some_and(|r| !r.holds(you, owner)) {
            return false;
        }
        // CR 202.3e: what a filter with a limit looks at is not on the
        // stack, so X is 0.
        if f.max_mana_value.is_some_and(|max| c.mana_value(0) > max) {
            return false;
        }
        // CR 506.4, decided 5 of plan E4h: one of the combat's attackers,
        // whoever controls it; one that has left is not.
        if f.attacking
            && !self
                .state()
                .combat()
                .is_some_and(|combat| combat.attacker(id).is_some())
        {
            return false;
        }
        if let Some(z) = f.zone {
            let at = if gone {
                Some(ZoneId::Battlefield)
            } else {
                self.state().zone_of(id)
            };
            if !in_filter_zone(z, at) {
                return false;
            }
        }
        if let Some(store) = f.named {
            let chosen = ctx
                .and_then(|ctx| ctx.names.iter().find(|(s, _)| *s == store))
                .and_then(|&(_, name)| name);
            if chosen != Some(card) {
                return false;
            }
        }
        true
    }

    /// The part of the one filter judge that is about the source (decided 4,
    /// 10): "this", "other" and "attached" (CR 301.5a, CR 303.4b). With no
    /// source, "this" and "attached" match nothing and "other" excludes
    /// nothing. Layer filters call it too.
    pub(crate) fn relation_fits(&self, f: &Filter, id: ObjectId, source: Option<ObjectId>) -> bool {
        if (f.this && source != Some(id)) || (f.other && source == Some(id)) {
            return false;
        }
        if f.attached {
            let host = source
                .and_then(|s| self.state().object(s))
                .and_then(GameObject::attached_to);
            if host != Some(id) {
                return false;
            }
        }
        true
    }

    /// The objects of `ids` matching `f` for the effect's controller, in order.
    pub(super) fn matching<'a>(
        &'a self,
        ctx: &'a EffectCtx,
        ids: &'a [ObjectId],
        f: &'a Filter,
    ) -> impl Iterator<Item = ObjectId> + 'a {
        ids.iter()
            .copied()
            .filter(move |id| self.matches(f, *id, ctx.controller, Some(ctx)))
    }

    /// The objects a filter looks among (R6): those of its zone, every
    /// player's in seat order, or the battlefield's when it names none.
    fn filter_zone_objects(&self, zone: Option<FilterZone>) -> Vec<ObjectId> {
        let each_player = |z: fn(PlayerId) -> ZoneId| -> Vec<ObjectId> {
            self.state()
                .seats()
                .flat_map(|p| self.state().zone(z(p)).iter().copied())
                .collect()
        };
        match zone {
            None | Some(FilterZone::Battlefield) => self.state().zone(ZoneId::Battlefield).to_vec(),
            Some(FilterZone::Library) => each_player(ZoneId::Library),
            Some(FilterZone::Graveyard) => each_player(ZoneId::Graveyard),
            Some(FilterZone::Hand) => each_player(ZoneId::Hand),
        }
    }
}

/// Whether `at` is a zone of the kind `z` names.
fn in_filter_zone(z: FilterZone, at: Option<ZoneId>) -> bool {
    matches!(
        (z, at),
        (FilterZone::Battlefield, Some(ZoneId::Battlefield))
            | (FilterZone::Library, Some(ZoneId::Library(_)))
            | (FilterZone::Graveyard, Some(ZoneId::Graveyard(_)))
            | (FilterZone::Hand, Some(ZoneId::Hand(_)))
    )
}

#[cfg(test)]
mod tests {
    use mettle_types::{CardType, Color, Colors, Supertype};
    use smallvec::smallvec;

    use super::super::{EffectCtx, Known};
    use crate::card::effect::{Cond, ObjRef, ObjSet, PlayerSel, Qty, Recipient};
    use crate::card::filter::{Filter, FilterZone, Rel};
    use crate::card::{AbilityRef, AbilitySlot, supertype_bit, type_bit};
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::state::{Target, ZoneId};
    use crate::testing::{BOLT, INSIGHT, MURDER, PLAINS, WALL, main_phase, put};

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    fn ctx(g: &Game, you: PlayerId) -> EffectCtx {
        let source = g.state().zone(ZoneId::Library(you))[0];
        let ability = AbilityRef {
            card: BOLT,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        EffectCtx::new(source, you, ability)
    }

    fn creatures() -> Filter {
        Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        }
    }

    #[test] // decided 19, R6, CR 109.5
    fn matches_judges_the_whole_filter() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let plains = put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        let buried = put(&mut g, WALL, P1, ZoneId::Graveyard(P1));
        let wall_type = g.pool().get(WALL).front().subtypes[0];
        let land = type_bit(CardType::Land);
        let basic = supertype_bit(Supertype::Basic);
        let cases = [
            // Any of the types; none of the "not" types.
            (creatures(), wall, true),
            (creatures(), plains, false),
            (
                Filter {
                    types: land | type_bit(CardType::Creature),
                    ..Filter::default()
                },
                plains,
                true,
            ),
            (
                Filter {
                    not_types: land,
                    ..Filter::default()
                },
                plains,
                false,
            ),
            (
                Filter {
                    supertypes: basic,
                    ..Filter::default()
                },
                plains,
                true,
            ),
            (
                Filter {
                    supertypes: basic,
                    ..Filter::default()
                },
                wall,
                false,
            ),
            (
                Filter {
                    not_supertypes: basic,
                    ..Filter::default()
                },
                wall,
                true,
            ),
            (
                Filter {
                    subtypes: smallvec![wall_type],
                    ..Filter::default()
                },
                wall,
                true,
            ),
            (
                Filter {
                    subtypes: smallvec![wall_type],
                    ..Filter::default()
                },
                plains,
                false,
            ),
            // Relations to P1, the controller of the spell.
            (
                Filter {
                    controller: Some(Rel::Opponent),
                    ..creatures()
                },
                wall,
                true,
            ),
            (
                Filter {
                    controller: Some(Rel::You),
                    ..creatures()
                },
                wall,
                false,
            ),
            (
                Filter {
                    owner: Some(Rel::You),
                    ..Filter::default()
                },
                plains,
                true,
            ),
            // The zone only when the filter names one (R6).
            (creatures(), buried, true),
            (
                Filter {
                    zone: Some(FilterZone::Graveyard),
                    ..creatures()
                },
                buried,
                true,
            ),
            (
                Filter {
                    zone: Some(FilterZone::Battlefield),
                    ..creatures()
                },
                buried,
                false,
            ),
            (
                Filter {
                    zone: Some(FilterZone::Battlefield),
                    ..creatures()
                },
                wall,
                true,
            ),
        ];
        for (i, (f, id, expected)) in cases.into_iter().enumerate() {
            assert_eq!(g.matches(&f, id, P1, None), expected, "case {i}: {f:?}");
        }
        // A name store needs the effect's context and a name in it.
        let named = Filter {
            named: Some(0),
            ..Filter::default()
        };
        let mut c = ctx(&g, P1);
        assert!(!g.matches(&named, wall, P1, None));
        assert!(!g.matches(&named, wall, P1, Some(&c)));
        c.names.push((0, Some(WALL)));
        assert!(g.matches(&named, wall, P1, Some(&c)));
        assert!(!g.matches(&named, plains, P1, Some(&c)));
        c.names[0].1 = None;
        assert!(!g.matches(&named, wall, P1, Some(&c)));
        let gone = ObjectId {
            index: 9999,
            generation: 0,
        };
        assert!(!g.matches(&Filter::default(), gone, P1, None));
    }

    #[test] // H4, CR 608.2h
    fn count_and_at_least_read_the_filter_zone() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        put(&mut g, WALL, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P1, ZoneId::Battlefield);
        put(&mut g, WALL, P2, ZoneId::Battlefield);
        put(&mut g, WALL, P1, ZoneId::Graveyard(P1));
        let c = ctx(&g, P1);
        let count = |f: Filter| g.quantity(&c, &Qty::Count(f));
        assert_eq!(count(creatures()), 3);
        assert_eq!(
            count(Filter {
                controller: Some(Rel::You),
                ..creatures()
            }),
            2
        );
        assert_eq!(
            count(Filter {
                zone: Some(FilterZone::Graveyard),
                ..creatures()
            }),
            1
        );
        let mine = Qty::Count(Filter {
            controller: Some(Rel::You),
            ..creatures()
        });
        assert!(g.condition(&c, &Cond::AtLeast(mine.clone(), Qty::Fixed(2))));
        assert!(!g.condition(&c, &Cond::AtLeast(mine, Qty::Fixed(3))));
    }

    #[test] // H4, CR 107.1b, CR 608.2b, CR 800.4a
    fn references_name_legal_targets_and_players_in_the_game() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let mut c = ctx(&g, P1);
        c.targets = smallvec![
            (0, Target::Player(P3)),
            (1, Target::Object(wall)),
            (0, Target::Object(wall))
        ];
        assert_eq!(g.player_ref(&c, &PlayerSel::You), Some(P1));
        assert_eq!(g.player_ref(&c, &PlayerSel::Target(0)), Some(P3));
        assert_eq!(g.player_ref(&c, &PlayerSel::Target(1)), None);
        assert_eq!(g.player_ref(&c, &PlayerSel::Each), None);
        let controller = PlayerSel::ControllerOf(ObjRef::Target(1));
        assert_eq!(g.player_ref(&c, &controller), Some(P2));
        assert_eq!(g.object_refs(&c, &ObjRef::Target(1)).as_slice(), [wall]);
        assert_eq!(g.object_refs(&c, &ObjRef::This).as_slice(), [c.source]);
        assert_eq!(
            g.recipients(&c, &Recipient::Target(0)).as_slice(),
            [Target::Player(P3), Target::Object(wall)]
        );
        assert_eq!(
            g.recipients(&c, &Recipient::Player(PlayerSel::You))
                .as_slice(),
            [Target::Player(P1)]
        );
        // Top first.
        let top = ObjSet::TopOfLibrary {
            owner: PlayerSel::You,
            count: Qty::Fixed(2),
        };
        let library = g.state().zone(ZoneId::Library(P1));
        let expected = [library[library.len() - 1], library[library.len() - 2]];
        assert_eq!(g.set_now(&c, &top), expected);
        assert_eq!(g.set_now(&c, &ObjSet::All(creatures())), [wall]);
        // Numbers: an amount below 0 is 0.
        assert_eq!(g.quantity(&c, &Qty::LifeOf(PlayerSel::Target(0))), 20);
        let half = |n| Qty::HalfRoundedUp(Box::new(Qty::Fixed(n)));
        assert_eq!((g.quantity(&c, &half(5)), g.quantity(&c, &half(4))), (3, 2));
        assert_eq!(g.amount(&c, &Qty::Fixed(-3)), 0);
        c.discarded = smallvec![2, 5, 1];
        assert_eq!(g.quantity(&c, &Qty::MostDiscarded), 5);
        c.each = Some(P2);
        assert_eq!(g.player_ref(&c, &PlayerSel::Each), Some(P2));
        // A player who left is nobody.
        assert!(g.concede(P3));
        assert_eq!(g.player_ref(&c, &PlayerSel::Target(0)), None);
        assert_eq!(g.quantity(&c, &Qty::LifeOf(PlayerSel::Target(0))), 0);
    }

    #[test] // CR 608.2h
    fn known_falls_back_to_what_was_recorded() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
        g.state_mut().set_tapped(wall, true);
        let mut c = ctx(&g, P1);
        let printed = crate::chars::Chars::printed(g.pool(), WALL);
        let now = Known {
            power: 0,
            toughness: 4,
            controller: P2,
            owner: P2,
            card: WALL,
            mana_value: 2,
            copiable: WALL,
            types: printed.types(),
            supertypes: printed.supertypes(),
            colors: printed.colors(),
            abilities: true,
            keywords: printed.keywords(),
            tapped: true,
        };
        assert_eq!(g.known(&c, wall), Some(now));
        g.record_known(&mut c, wall);
        let moved = g.move_object(MoveRequest::new(wall, ZoneId::Graveyard(P2)));
        assert!(moved.moved().is_some_and(|m| m != wall));
        assert_eq!(g.known(&c, wall), Some(now));
        c.targets = smallvec![(0, Target::Object(wall))];
        let controller = PlayerSel::ControllerOf(ObjRef::Target(0));
        assert_eq!(g.player_ref(&c, &controller), Some(P2));
        // Nothing recorded, nothing known.
        assert_eq!(g.known(&ctx(&g, P1), wall), None);
    }

    /// The context of an ability of `source`, controlled by `you`.
    fn ctx_of(source: ObjectId, you: PlayerId) -> EffectCtx {
        let ability = AbilityRef {
            card: WALL,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        EffectCtx::new(source, you, ability)
    }

    #[test] // decided 10, the old `matches_filter`'s `this` argument
    fn this_matches_only_the_source() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let mine = put(&mut g, WALL, P1, ZoneId::Battlefield);
        let theirs = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let this = Filter {
            this: true,
            ..creatures()
        };
        let c = ctx_of(mine, P1);
        assert!(g.matches(&this, mine, P1, Some(&c)));
        assert!(!g.matches(&this, theirs, P1, Some(&c)));
        // The rest of the filter still counts.
        let this_land = Filter {
            this: true,
            types: type_bit(CardType::Land),
            ..Filter::default()
        };
        assert!(!g.matches(&this_land, mine, P1, Some(&c)));
        // With no context there is no source: "this" names nothing.
        assert!(!g.matches(&this, mine, P1, None));
        assert_eq!(
            g.set_now(&c, &ObjSet::All(this)),
            [mine],
            "the source alone"
        );
    }

    #[test] // decided 10: "each other creature"
    fn other_excludes_the_source_in_an_object_set() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let mine = put(&mut g, WALL, P1, ZoneId::Battlefield);
        let theirs = put(&mut g, WALL, P2, ZoneId::Battlefield);
        let also_mine = put(&mut g, WALL, P1, ZoneId::Battlefield);
        let other = Filter {
            other: true,
            ..creatures()
        };
        let c = ctx_of(mine, P1);
        assert_eq!(
            g.set_now(&c, &ObjSet::All(other.clone())),
            [theirs, also_mine]
        );
        assert_eq!(
            g.set_now(&c, &ObjSet::All(creatures())),
            [mine, theirs, also_mine]
        );
        assert_eq!(g.quantity(&c, &Qty::Count(other.clone())), 2);
        // With no context, "other" excludes nothing.
        assert!(g.matches(&other, mine, P1, None));
    }

    #[test] // CR 105.2: a color filter takes any of its colors, as the old engine's
    fn a_color_filter_matches_any_of_its_colors() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let insight = put(&mut g, INSIGHT, P1, ZoneId::Hand(P1));
        let murder = put(&mut g, MURDER, P1, ZoneId::Hand(P1));
        let land = put(&mut g, PLAINS, P1, ZoneId::Battlefield);
        let colored = |letters: &str| Filter {
            color: Some(
                letters
                    .chars()
                    .filter_map(Color::from_letter)
                    .fold(Colors::COLORLESS, |all, c| all.union(Colors::single(c))),
            ),
            ..Filter::default()
        };
        let m = |f: &Filter, id| g.matches(f, id, P1, None);
        assert!(m(&colored("U"), insight) && !m(&colored("U"), murder));
        assert!(m(&colored("UB"), insight) && m(&colored("UB"), murder));
        // No color at all matches nothing; a land has no color.
        assert!(!m(&colored(""), insight) && !m(&colored("WUBRG"), land));
        assert!(m(&Filter::default(), land));
    }
}
