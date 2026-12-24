//! The layers (CR 613): the characteristics of everything on the battlefield
//! once the continuous effects have applied, computed together for the whole
//! battlefield as the old engine does (plan E4d, decided 3; N2 to N5).
//!
//! The computation reads the state and the pool and nothing else: it never
//! calls `Game::chars` or `Game::matches` (the result is cached behind a
//! `OnceLock` that `chars` fills, so re-entering it would deadlock, decided
//! 5). Its filters are judged by [`Characteristics::fits`] on the working
//! values and by [`Game::relation_fits`].

use mettle_types::{CardType, Colors};
use smallvec::SmallVec;

use crate::card::filter::Filter;
use crate::card::{
    AbilityRef, BasePt, CardPool, Keywords, Layer, LayerChange, LayerPart, ManaType, StaticKinds,
    type_bit,
};
use crate::game::Game;
use crate::ids::{DefId, ObjectId, PlayerId};
use crate::state::{ContinuousEffect, CopyValues, LayerEffect, ZoneId};

/// The characteristics of one object while the layers apply, and once they
/// have (decided 4). Counters are not in the power and toughness: `Chars`
/// adds them after layer 7c (CR 613.4c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Characteristics {
    /// The definition after layer 1 (CR 707.2) and the face of it.
    pub(crate) card: DefId,
    pub(crate) face: u8,
    pub(crate) types: u16,
    pub(crate) supertypes: u8,
    /// Sorted.
    pub(crate) subtypes: SmallVec<[u32; 4]>,
    pub(crate) colors: Colors,
    /// Whether it still has the abilities `card` prints (CR 613.1f, CR 305.7).
    pub(crate) abilities: bool,
    /// The mana abilities basic land types gave it (CR 305.6), in the order
    /// they were added.
    pub(crate) intrinsic: SmallVec<[ManaType; 1]>,
    pub(crate) keywords: Keywords,
    pub(crate) power: Option<i32>,
    pub(crate) toughness: Option<i32>,
    /// The triggered abilities a copy effect granted (CR 707.9a), in the
    /// order granted.
    pub(crate) granted: SmallVec<[AbilityRef; 1]>,
}

impl Characteristics {
    /// What face `face` of `card` prints.
    pub(crate) fn printed(pool: &CardPool, card: DefId, face: u8) -> Characteristics {
        let def = pool.get(card);
        let f = def.faces().get(usize::from(face)).unwrap_or(def.front());
        Characteristics {
            card,
            face,
            types: f.types,
            supertypes: f.supertypes,
            subtypes: f.subtypes.iter().copied().collect(),
            colors: f.colors,
            abilities: true,
            intrinsic: SmallVec::new(),
            keywords: f.keywords,
            power: f.power,
            toughness: f.toughness,
            granted: SmallVec::new(),
        }
    }

    /// The characteristics part of a filter, for an object controlled by
    /// `controller` and a filter read from `you` (decided 4): the one body
    /// is [`Filter::fits_chars`].
    pub(crate) fn fits(&self, f: &Filter, controller: PlayerId, you: PlayerId) -> bool {
        f.fits_chars(
            self.types,
            self.supertypes,
            &self.subtypes,
            self.colors,
            controller,
            you,
        )
    }

    /// CR 702.9 to CR 702.20 as layer 6 sees them: nothing is kept.
    fn lose_abilities(&mut self) {
        self.abilities = false;
        self.intrinsic.clear();
        self.keywords = Keywords::default();
        self.granted.clear();
    }

    fn add_subtype(&mut self, s: u32) {
        if let Err(at) = self.subtypes.binary_search(&s) {
            self.subtypes.insert(at, s);
        }
    }

    fn has_subtype(&self, s: u32) -> bool {
        self.subtypes.binary_search(&s).is_ok()
    }
}

/// The battlefield objects the layers changed, by `ObjectId` (decided 4);
/// every other object has what its definition prints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LayerState {
    changed: Vec<(ObjectId, Characteristics)>,
}

impl LayerState {
    pub(crate) fn get(&self, id: ObjectId) -> Option<&Characteristics> {
        self.changed
            .binary_search_by_key(&id, |(k, _)| *k)
            .ok()
            .and_then(|i| self.changed.get(i))
            .map(|(_, c)| c)
    }
}

/// One part of a continuous effect, in one layer (CR 613.1).
#[derive(Debug, Clone, Copy)]
enum Part<'a> {
    Static(&'a LayerPart),
    Stored(&'a LayerEffect),
}

impl Part<'_> {
    /// The layer it applies in; layers 1 and 2 are applied elsewhere.
    fn layer(self) -> Option<Layer> {
        match self {
            Part::Static(p) => Some(p.change.layer()),
            Part::Stored(e) => match e {
                LayerEffect::AddSubtype(_) => Some(Layer::Type),
                LayerEffect::GrantKeywords(_) => Some(Layer::Ability),
                LayerEffect::ModifyPt { .. } => Some(Layer::ModifyPt),
                LayerEffect::Copy(_) | LayerEffect::Control { .. } => None,
            },
        }
    }
}

/// A continuous effect as the layers see it: a stored one, or a static
/// ability of a permanent (CR 611.3).
struct Live<'a> {
    timestamp: u64,
    /// The permanent whose ability it is (CR 613.7a); none for a stored one.
    source: Option<ObjectId>,
    /// The source's controller, who "you" in its filters is.
    controller: PlayerId,
    /// In printed order.
    parts: SmallVec<[Part<'a>; 2]>,
    /// Fixed once it starts applying (CR 613.6, CR 611.2c).
    set: Option<SmallVec<[ObjectId; 8]>>,
}

impl Live<'_> {
    fn part_in(&self, layer: Layer) -> Option<Part<'_>> {
        self.parts
            .iter()
            .copied()
            .find(|p| p.layer() == Some(layer))
    }
}

/// The working values: the battlefield in its order.
struct Board {
    ids: Vec<ObjectId>,
    controllers: Vec<PlayerId>,
    chars: Vec<Characteristics>,
    touched: Vec<bool>,
    /// `(id, position)` sorted by id.
    index: Vec<(ObjectId, usize)>,
}

impl Board {
    fn pos(&self, id: ObjectId) -> Option<usize> {
        self.index
            .binary_search_by_key(&id, |(k, _)| *k)
            .ok()
            .map(|i| self.index[i].1)
    }
}

impl Game {
    /// Decided 5: whether the layers can change anything in this game, a
    /// layer static ability among its cards or a saved effect but a change
    /// of control. If not, every object has what its definition prints.
    pub(crate) fn layers_live(&self) -> bool {
        self.runtime()
            .cards()
            .static_kinds()
            .has(StaticKinds::LAYERS)
            || self.state().continuous().has_layer_effects()
    }

    /// CR 613.1 to CR 613.8: applies the layers to the whole battlefield.
    /// N2: reads only the state and the pool, never `chars` or `matches`
    /// (decided 5).
    pub(crate) fn compute_layers(&self) -> LayerState {
        let (state, pool) = (self.state(), self.pool());
        let mut board = Board {
            ids: Vec::new(),
            controllers: Vec::new(),
            chars: Vec::new(),
            touched: Vec::new(),
            index: Vec::new(),
        };
        for &id in state.zone(ZoneId::Battlefield) {
            let Some(o) = state.object(id) else { continue };
            board.ids.push(id);
            board.controllers.push(o.controller());
            board
                .chars
                .push(Characteristics::printed(pool, o.card(), o.face().face));
        }
        board.touched = vec![false; board.ids.len()];
        board.index = board.ids.iter().copied().zip(0..).collect();
        board.index.sort_unstable();

        // Layer 1 (CR 613.2a): copy effects in timestamp order; a later one
        // replaces an earlier one whole (CR 707.2).
        let mut copies: SmallVec<[&ContinuousEffect; 4]> = state
            .continuous()
            .effects()
            .iter()
            .filter(|e| matches!(e.effect, LayerEffect::Copy(_)))
            .collect();
        copies.sort_by_key(|e| e.timestamp);
        for e in copies {
            let LayerEffect::Copy(cv) = &e.effect else {
                continue;
            };
            for id in &e.affected {
                if let Some(i) = board.pos(*id) {
                    self.apply_copy(&mut board.chars[i], cv);
                    board.touched[i] = true;
                }
            }
        }

        // The static abilities come from what the objects are after layer 1.
        let mut live = self.live_effects(&board);
        for layer in [Layer::Type, Layer::Ability, Layer::SetPt, Layer::ModifyPt] {
            let mut done: SmallVec<[usize; 8]> = SmallVec::new();
            loop {
                let cands: SmallVec<[usize; 8]> = (0..live.len())
                    .filter(|i| !done.contains(i))
                    .filter(|&i| live[i].part_in(layer).is_some())
                    .filter(|&i| live[i].set.is_some() || Self::exists(&board, &live[i]))
                    .collect();
                if cands.is_empty() {
                    break;
                }
                let pick = self.next_to_apply(&board, &live, &cands, layer);
                let set = match live[pick].set.clone() {
                    Some(s) => s,
                    None => self.affected_set(&board, &live[pick], layer),
                };
                self.apply_parts(&mut board, &live[pick], layer, &set);
                live[pick].set = Some(set);
                done.push(pick);
            }
        }

        let Board {
            ids,
            chars,
            touched,
            ..
        } = board;
        let mut changed: Vec<(ObjectId, Characteristics)> = ids
            .into_iter()
            .zip(chars)
            .zip(touched)
            .filter_map(|((id, c), t)| t.then_some((id, c)))
            .collect();
        changed.sort_by_key(|(id, _)| *id);
        LayerState { changed }
    }

    /// CR 707.2: `c` takes on the copiable values `cv` gives: the copied
    /// definition's front face and the exceptions' keywords, subtypes and
    /// abilities (CR 707.9a).
    fn apply_copy(&self, c: &mut Characteristics, cv: &CopyValues) {
        let mut copied = Characteristics::printed(self.pool(), cv.card, 0);
        copied.keywords = copied.keywords.with(cv.keywords);
        for &s in &cv.subtypes {
            copied.add_subtype(s);
        }
        copied.granted.clone_from(&cv.granted);
        *c = copied;
    }

    /// The continuous effects to apply after layer 1, in timestamp order
    /// (CR 613.7): the saved ones but copies and changes of control, then the
    /// layer static abilities of every battlefield object. A tie goes to the
    /// saved effects, then the battlefield order, then the ability order (N2).
    fn live_effects<'a>(&'a self, board: &Board) -> Vec<Live<'a>> {
        let (state, pool) = (self.state(), self.pool());
        let mut out: Vec<Live<'a>> = Vec::new();
        for e in state.continuous().effects() {
            let part = Part::Stored(&e.effect);
            if part.layer().is_none() {
                continue;
            }
            out.push(Live {
                timestamp: e.timestamp,
                source: None,
                controller: PlayerId(0),
                parts: SmallVec::from_elem(part, 1),
                set: Some(e.affected.iter().copied().collect()),
            });
        }
        for (i, &id) in board.ids.iter().enumerate() {
            let c = &board.chars[i];
            let Some(o) = state.object(id) else { continue };
            let def = pool.get(c.card);
            let face = def.faces().get(usize::from(c.face)).unwrap_or(def.front());
            for ability in face.layers() {
                out.push(Live {
                    timestamp: o.timestamp(),
                    source: Some(id),
                    controller: board.controllers[i],
                    parts: ability.parts.iter().map(Part::Static).collect(),
                    set: None,
                });
            }
        }
        out.sort_by_key(|l| l.timestamp);
        out
    }

    /// Whether a static ability's effect still exists: its source has its
    /// abilities still (CR 611.3a, CR 613.6; checked only before it starts
    /// applying). A stored effect always does.
    fn exists(board: &Board, l: &Live<'_>) -> bool {
        match l.source {
            None => true,
            Some(s) => board.pos(s).is_some_and(|i| board.chars[i].abilities),
        }
    }

    /// The objects an effect's part in `layer` applies to, judged on the
    /// working values now (CR 613.6).
    fn affected_set(&self, board: &Board, l: &Live<'_>, layer: Layer) -> SmallVec<[ObjectId; 8]> {
        let Some(Part::Static(part)) = l.part_in(layer) else {
            return SmallVec::new();
        };
        board
            .ids
            .iter()
            .enumerate()
            .filter(|&(i, &id)| {
                board.chars[i].fits(&part.affected, board.controllers[i], l.controller)
                    && self.relation_fits(&part.affected, id, l.source)
            })
            .map(|(_, &id)| id)
            .collect()
    }

    /// CR 613.8: the next effect to apply among `cands` (all in `layer`, in
    /// timestamp order). Only layers 4 and 6 have dependencies (the old
    /// engine's rule): the earliest candidate that depends on no other one,
    /// or the earliest if each depends on another (CR 613.8b). In layers 7b
    /// and 7c it is the timestamp order only. N3.
    fn next_to_apply(
        &self,
        board: &Board,
        live: &[Live<'_>],
        cands: &[usize],
        layer: Layer,
    ) -> usize {
        if cands.len() < 2 || !matches!(layer, Layer::Type | Layer::Ability) {
            return cands[0];
        }
        for &a in cands {
            let depends = cands
                .iter()
                .any(|&b| b != a && self.depends_on(board, &live[a], &live[b], layer));
            if !depends {
                return a;
            }
        }
        cands[0]
    }

    /// CR 613.8a: whether applying `b` in `layer` would change whether `a`'s
    /// source has the ability or whether `a` applies to an object. Once `a`
    /// started it keeps its objects (CR 613.6), so it depends on nothing.
    fn depends_on(&self, board: &Board, a: &Live<'_>, b: &Live<'_>, layer: Layer) -> bool {
        if a.set.is_some() {
            return false;
        }
        let set_b = b
            .set
            .clone()
            .unwrap_or_else(|| self.affected_set(board, b, layer));
        let filter_a = match a.part_in(layer) {
            Some(Part::Static(p)) => Some(&p.affected),
            _ => None,
        };
        for id in set_b {
            let Some(i) = board.pos(id) else { continue };
            let before = &board.chars[i];
            let mut after = before.clone();
            for part in b.parts.iter().filter(|p| p.layer() == Some(layer)) {
                self.apply_part(&mut after, *part);
            }
            if a.source == Some(id) && before.abilities != after.abilities {
                return true;
            }
            if let Some(f) = filter_a {
                let ctrl = board.controllers[i];
                if self.relation_fits(f, id, a.source)
                    && before.fits(f, ctrl, a.controller) != after.fits(f, ctrl, a.controller)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Applies an effect's parts in `layer` to the objects of `set`.
    fn apply_parts(&self, board: &mut Board, l: &Live<'_>, layer: Layer, set: &[ObjectId]) {
        for part in l.parts.iter().filter(|p| p.layer() == Some(layer)) {
            for &id in set {
                if let Some(i) = board.pos(id) {
                    board.touched[i] = true;
                    self.apply_part(&mut board.chars[i], *part);
                }
            }
        }
    }

    /// One effect part on one object's working values (N5).
    fn apply_part(&self, c: &mut Characteristics, part: Part<'_>) {
        match part {
            Part::Stored(e) => match *e {
                LayerEffect::AddSubtype(s) => c.add_subtype(s),
                LayerEffect::GrantKeywords(k) => c.keywords = c.keywords.with(k),
                LayerEffect::ModifyPt { power, toughness } => modify(c, power, toughness),
                LayerEffect::Copy(_) | LayerEffect::Control { .. } => {}
            },
            Part::Static(p) => match p.change {
                // CR 305.7: a land whose land type is set to a basic land
                // type loses its other land types and its abilities, and
                // has the intrinsic mana ability of the new one (CR 305.6).
                LayerChange::LandType {
                    subtype,
                    mana,
                    replace,
                } => {
                    if c.types & type_bit(CardType::Land) == 0 {
                        return;
                    }
                    if replace {
                        // CR 205.3i: the land types, and nothing else, go.
                        c.subtypes.retain(|s| !self.pool().is_land_type(*s));
                        c.lose_abilities();
                    }
                    if !c.has_subtype(subtype) {
                        c.add_subtype(subtype);
                        c.intrinsic.extend(mana);
                    } else if replace {
                        c.intrinsic.extend(mana);
                    }
                }
                LayerChange::AddTypes(types) => c.types |= types,
                LayerChange::LoseAllAbilities => c.lose_abilities(),
                LayerChange::SetBasePt { power, toughness } => {
                    let mana_value = self.layered_mana_value(c);
                    let value = |b: BasePt| match b {
                        BasePt::Fixed(n) => n,
                        BasePt::ManaValue => mana_value,
                    };
                    c.power = Some(value(power));
                    c.toughness = Some(value(toughness));
                }
                LayerChange::Pump { power, toughness } => modify(c, power, toughness),
            },
        }
    }

    /// The mana value of the definition `c` has after layer 1 (CR 202.3,
    /// CR 613.4b): 0 with no mana cost, as a token's is.
    fn layered_mana_value(&self, c: &Characteristics) -> i32 {
        let def = self.pool().get(c.card);
        let face = def.faces().get(usize::from(c.face)).unwrap_or(def.front());
        let mv = face
            .mana_cost
            .as_ref()
            .map_or(0, mettle_types::ManaCost::mana_value);
        i32::try_from(mv).unwrap_or(i32::MAX)
    }
}

/// CR 613.4c: +power/+toughness on what has a power and toughness.
fn modify(c: &mut Characteristics, power: i32, toughness: i32) {
    c.power = c.power.map(|p| p.saturating_add(power));
    c.toughness = c.toughness.map(|t| t.saturating_add(toughness));
}

#[cfg(test)]
mod tests {
    use mettle_types::CardType;
    use smallvec::SmallVec;

    use crate::card::effect::CopyExcept;
    use crate::card::{AbilitySlot, EngineAbility, Keywords, ManaType};
    use crate::counters::CounterKind;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{CopyValues, Duration, GameObject, LayerEffect, PlayerState, ZoneId};
    use crate::testing::{
        BOLT, FOREST, ISLAND, MOUNTAIN, MURDER, PLAINS, cast, def_e4d, def_e4e, e4d, e4e,
        main_phase_in, pass_until_resolved, put, run_pushed,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const BF: ZoneId = ZoneId::Battlefield;

    fn game() -> Game {
        main_phase_in(e4d(), 2, vec![MURDER; 20])
    }

    fn on_bf(g: &mut Game, name: &str, owner: PlayerId) -> ObjectId {
        put(g, def_e4d(name), owner, BF)
    }

    fn pt(g: &Game, id: ObjectId) -> (Option<i32>, Option<i32>) {
        let c = g.chars(id).unwrap_or_else(|| panic!("no chars"));
        (c.power(), c.toughness())
    }

    fn pt_of(g: &Game, id: ObjectId) -> (i32, i32) {
        let (p, t) = pt(g, id);
        (
            p.unwrap_or_else(|| panic!("no power")),
            t.unwrap_or_else(|| panic!("no toughness")),
        )
    }

    fn slots(g: &Game, id: ObjectId) -> Vec<AbilitySlot> {
        g.mana_abilities_of(id).iter().map(|r| r.slot).collect()
    }

    fn mana(t: ManaType) -> AbilitySlot {
        AbilitySlot::Engine(EngineAbility::BasicLandMana(t))
    }

    fn subtype(g: &Game, name: &str) -> u32 {
        g.pool()
            .subtype_id(name)
            .unwrap_or_else(|| panic!("no subtype {name}"))
    }

    fn has_subtype(g: &Game, id: ObjectId, name: &str) -> bool {
        let s = subtype(g, name);
        g.chars(id)
            .unwrap_or_else(|| panic!("no chars"))
            .subtypes()
            .contains(&s)
    }

    fn one(id: ObjectId) -> SmallVec<[ObjectId; 1]> {
        SmallVec::from_elem(id, 1)
    }

    #[test] // CR 613.4c, CR 611.3a
    fn anthem_pumps_its_controllers_creatures() {
        let mut g = game();
        on_bf(&mut g, "Test Anthem", P1);
        let mine = on_bf(&mut g, "Test Bear", P1);
        let theirs = on_bf(&mut g, "Test Bear", P2);
        assert_eq!(pt_of(&g, mine), (3, 3));
        assert_eq!(pt_of(&g, theirs), (2, 2));
    }

    #[test] // CR 611.3c: a static ability affects objects that enter later
    fn a_creature_entering_has_the_anthem_at_once() {
        let mut g = game();
        on_bf(&mut g, "Test Anthem", P1);
        put(&mut g, def_e4d("Test Bear"), P1, ZoneId::Hand(P1));
        put(&mut g, FOREST, P1, BF);
        put(&mut g, FOREST, P1, BF);
        cast(&mut g, "Test Bear", &[]);
        pass_until_resolved(&mut g);
        let bear = *g
            .state()
            .zone(BF)
            .last()
            .unwrap_or_else(|| panic!("empty battlefield"));
        assert_eq!(g.copiable_def(bear), Some(def_e4d("Test Bear")));
        assert_eq!(pt_of(&g, bear), (3, 3));
    }

    #[test] // CR 305.7
    fn moon_makes_nonbasic_lands_mountains() {
        let mut g = game();
        on_bf(&mut g, "Test Moon", P1);
        let crypt = on_bf(&mut g, "Test Crypt", P1);
        let island = put(&mut g, ISLAND, P1, BF);
        assert!(has_subtype(&g, crypt, "Mountain"));
        assert_eq!(slots(&g, crypt), [mana(ManaType::Red)]);
        assert!(!has_subtype(&g, island, "Mountain"));
        assert_eq!(slots(&g, island), [mana(ManaType::Blue)]);
    }

    #[test] // CR 613.8a, CR 613.8b: Crypt depends on Moon
    fn crypt_depends_on_moon_in_either_order() {
        for moon_first in [true, false] {
            let mut g = game();
            let [crypt, moon] = if moon_first {
                let moon = on_bf(&mut g, "Test Moon", P1);
                [on_bf(&mut g, "Test Crypt", P1), moon]
            } else {
                let crypt = on_bf(&mut g, "Test Crypt", P1);
                [crypt, on_bf(&mut g, "Test Moon", P1)]
            };
            let island = put(&mut g, ISLAND, P1, BF);
            assert_eq!(slots(&g, crypt), [mana(ManaType::Red)], "{moon_first}");
            assert_eq!(slots(&g, island), [mana(ManaType::Blue)], "{moon_first}");
            assert!(!has_subtype(&g, island, "Swamp"), "{moon_first}");
            assert!(!has_subtype(&g, crypt, "Swamp"), "{moon_first}");
            assert!(!has_subtype(&g, moon, "Mountain"), "{moon_first}");
        }
    }

    #[test] // CR 305.6, CR 613.1d
    fn crypt_alone_makes_every_land_a_swamp() {
        let mut g = game();
        on_bf(&mut g, "Test Crypt", P1);
        let island = put(&mut g, ISLAND, P1, BF);
        assert!(has_subtype(&g, island, "Swamp"));
        assert_eq!(
            slots(&g, island),
            [mana(ManaType::Blue), mana(ManaType::Black)]
        );
    }

    #[test] // CR 613.6, CR 613.4b
    fn humbler_and_opal_in_either_order() {
        // N5: Opal makes the other enchantments creatures with their mana
        // value as base power and toughness; Humbler makes every creature
        // 1/1 without abilities, and keeps applying to what it started on.
        for humbler_first in [true, false] {
            let mut g = game();
            let order = if humbler_first {
                ["Test Humbler", "Test Opal"]
            } else {
                ["Test Opal", "Test Humbler"]
            };
            let [first, second] = order.map(|n| on_bf(&mut g, n, P1));
            let humbler = if humbler_first { first } else { second };
            let anthem = on_bf(&mut g, "Test Anthem", P1);
            let bear = on_bf(&mut g, "Test Bear", P1);
            let expected = if humbler_first {
                [(4, 4), (3, 3), (1, 1)]
            } else {
                [(1, 1), (1, 1), (1, 1)]
            };
            assert_eq!(
                [humbler, anthem, bear].map(|id| pt_of(&g, id)),
                expected,
                "humbler first: {humbler_first}"
            );
            let c = g.chars(humbler).unwrap_or_else(|| panic!("no chars"));
            assert!(c.has_type(CardType::Creature));
            assert!(c.activated().is_empty() && c.triggered().is_empty());
            assert_eq!(c.keywords(), Keywords::default());
        }
    }

    #[test] // CR 613.1f, CR 702.16a
    fn humbled_creatures_lose_keywords_protection_and_triggers() {
        let mut g = game();
        let paladin = on_bf(&mut g, "Test Paladin", P2);
        let bird = on_bf(&mut g, "Test Bird", P2);
        let before = g.chars(paladin).unwrap_or_else(|| panic!("no chars"));
        assert_eq!(before.protection().len(), 1);
        assert!(
            g.chars(bird)
                .unwrap_or_else(|| panic!("no chars"))
                .keywords()
                .has(Keywords::FLYING)
        );
        on_bf(&mut g, "Test Humbler", P1);
        for id in [paladin, bird] {
            let c = g.chars(id).unwrap_or_else(|| panic!("no chars"));
            assert!(c.protection().is_empty());
            assert_eq!(c.keywords(), Keywords::default());
        }
        // A creature that enters later has no abilities as it enters, so its
        // enters trigger finds none (CR 603.6a).
        let life = |g: &Game| g.state().player(P2).map(PlayerState::life);
        let before = life(&g);
        for _ in 0..3 {
            put(&mut g, PLAINS, P1, BF);
        }
        put(&mut g, def_e4d("Test Herald"), P1, ZoneId::Hand(P1));
        cast(&mut g, "Test Herald", &[]);
        pass_until_resolved(&mut g);
        assert!(g.state().stack().is_empty());
        assert_eq!(life(&g), before);
        let herald = *g
            .state()
            .zone(BF)
            .last()
            .unwrap_or_else(|| panic!("empty battlefield"));
        assert!(
            g.chars(herald)
                .unwrap_or_else(|| panic!("no chars"))
                .triggered()
                .is_empty()
        );
    }

    #[test] // CR 613.1, CR 611.2c
    fn stored_effects_apply_in_their_layers() {
        let mut g = game();
        let bear = on_bf(&mut g, "Test Bear", P1);
        g.state_mut().add_effect(
            one(bear),
            LayerEffect::ModifyPt {
                power: 2,
                toughness: 3,
            },
            Duration::EndOfTurn,
        );
        assert_eq!(pt_of(&g, bear), (4, 5));
        g.state_mut().add_effect(
            one(bear),
            LayerEffect::GrantKeywords(Keywords::FLYING),
            Duration::EndOfTurn,
        );
        let c = g.chars(bear).unwrap_or_else(|| panic!("no chars"));
        assert!(c.keywords().has(Keywords::FLYING));
        // Layer 1 comes before 7c: a copy of an Ogre is a 3/2 and the +2/+3
        // is still on it. A later copy replaces the earlier one (CR 613.2a).
        let (ogre, herald) = (def_e4d("Test Ogre"), def_e4d("Test Herald"));
        let copy = |card| {
            LayerEffect::Copy(CopyValues {
                card,
                keywords: Keywords::default(),
                subtypes: Default::default(),
                granted: Default::default(),
            })
        };
        g.state_mut()
            .add_effect(one(bear), copy(ogre), Duration::Permanent);
        let c = g.chars(bear).unwrap_or_else(|| panic!("no chars"));
        assert_eq!(c.name(), "Test Ogre");
        assert_eq!(pt_of(&g, bear), (5, 5));
        g.state_mut()
            .add_effect(one(bear), copy(herald), Duration::Permanent);
        let c = g.chars(bear).unwrap_or_else(|| panic!("no chars"));
        assert_eq!(c.name(), "Test Herald");
        assert_eq!(g.copiable_def(bear), Some(herald));
        assert_eq!(pt_of(&g, bear), (4, 5));
    }

    #[test] // CR 613.7, CR 613.1f: in layer 6 the later of a grant and a loss wins
    fn a_grant_and_a_loss_of_abilities_apply_in_timestamp_order() {
        let flying = |g: &Game, id| {
            g.chars(id)
                .unwrap_or_else(|| panic!("no chars"))
                .keywords()
                .has(Keywords::FLYING)
        };
        let grant = |g: &mut Game, id| {
            g.state_mut().add_effect(
                one(id),
                LayerEffect::GrantKeywords(Keywords::FLYING),
                Duration::EndOfTurn,
            );
        };
        // The Humbler first: the grant is later, so the creature flies.
        let mut g = game();
        on_bf(&mut g, "Test Humbler", P1);
        let bear = on_bf(&mut g, "Test Bear", P2);
        assert!(!flying(&g, bear));
        grant(&mut g, bear);
        assert!(flying(&g, bear));
        // The grant first: the Humbler is later, so the creature has none.
        let mut g = game();
        let bear = on_bf(&mut g, "Test Bear", P2);
        grant(&mut g, bear);
        assert!(flying(&g, bear));
        on_bf(&mut g, "Test Humbler", P1);
        assert!(!flying(&g, bear));
    }

    #[test] // CR 613.4c: counters come after layer 7c
    fn counters_add_after_layer_7c() {
        let mut g = game();
        on_bf(&mut g, "Test Humbler", P1);
        let bear = on_bf(&mut g, "Test Bear", P2);
        g.state_mut().add_counters(bear, CounterKind::PLUS_ONE, 2);
        assert_eq!(pt_of(&g, bear), (3, 3));
    }

    #[test] // CR 301.5a
    fn sword_pumps_what_it_is_attached_to() {
        let mut g = game();
        let sword = on_bf(&mut g, "Test Sword", P1);
        let [a, b] = [(); 2].map(|()| on_bf(&mut g, "Test Bear", P1));
        assert_eq!((pt_of(&g, a), pt_of(&g, b)), ((2, 2), (2, 2)));
        g.state_mut().set_attached(sword, Some(a));
        assert_eq!((pt_of(&g, a), pt_of(&g, b)), ((4, 2), (2, 2)));
    }

    #[test] // CR 613.4c, decided 4: an overflow clamps, it is not 0
    fn counter_overflow_clamps() {
        let mut g = game();
        let bear = on_bf(&mut g, "Test Bear", P1);
        g.state_mut()
            .add_counters(bear, CounterKind::PLUS_ONE, 3_000_000_000);
        assert_eq!(pt(&g, bear), (Some(i32::MAX), Some(i32::MAX)));
        on_bf(&mut g, "Test Humbler", P2);
        assert_eq!(pt(&g, bear), (Some(i32::MAX), Some(i32::MAX)));
        let other = on_bf(&mut g, "Test Bear", P1);
        g.state_mut()
            .add_counters(other, CounterKind::MINUS_ONE, 3_000_000_000);
        let (p, t) = pt_of(&g, other);
        assert!(p < -2_000_000_000 && t < -2_000_000_000, "{p} {t}");
    }

    #[test] // CR 305.6, CR 605.3b: a given mana ability works like a printed one
    fn a_land_taps_for_the_mana_a_land_type_gave_it() {
        let mut g = game();
        on_bf(&mut g, "Test Moon", P1);
        let crypt = on_bf(&mut g, "Test Crypt", P1);
        let ability = g
            .mana_abilities_of(crypt)
            .first()
            .copied()
            .unwrap_or_else(|| panic!("no mana ability"));
        g.activate_mana(crypt, ability, None);
        run_pushed(&mut g);
        assert!(g.state().object(crypt).is_some_and(GameObject::tapped));
        let pool = g.state().player(P1).map(|p| p.mana_pool().0);
        assert_eq!(pool, Some([0, 0, 0, 1, 0, 0]));
    }

    #[test] // CR 613.1f: an effect that removes abilities removes a granted one
    fn losing_all_abilities_loses_the_granted_trigger() {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        let herald = put(&mut g, def_e4e("Test Herald"), P2, BF);
        let bear = put(&mut g, def_e4e("Test Bear"), P1, BF);
        let cv = g.copy_values_with(
            herald,
            &CopyExcept {
                subtypes: Default::default(),
                granted: SmallVec::from_elem(AbilitySlot::Granted(1), 1),
            },
            def_e4e("Test Mimic"),
            0,
        );
        g.state_mut()
            .add_effect(one(bear), LayerEffect::Copy(cv), Duration::Permanent);
        let granted = |g: &Game| {
            g.chars(bear)
                .unwrap_or_else(|| panic!("no chars"))
                .granted()
                .len()
        };
        assert_eq!(granted(&g), 1);
        put(&mut g, def_e4e("Test Humbler"), P1, BF);
        assert_eq!(granted(&g), 0);
        put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        put(&mut g, MOUNTAIN, P1, BF);
        cast(&mut g, "Test Bolt", &["Target Test Herald (P1)"]);
        assert_eq!(g.state().stack().len(), 1, "{:?}", g.events());
    }
}
