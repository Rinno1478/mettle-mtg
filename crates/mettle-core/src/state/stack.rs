//! The stack (CR 405): the spells and abilities on it, bottom first, with
//! what was chosen as each was cast or activated. The stack zone holds the
//! spells' objects in the same order; only the zone-change pipeline adds a
//! spell's item, and it goes when its object leaves the zone (Q50). An
//! ability is not in the zone (CR 113.7a: it exists independently of its
//! source); its item names the source and the ability (decided 6).

use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::card::AbilityRef;
use crate::cost::SymbolPay;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::Known;
use crate::state::{DelayedTrigger, TriggerInfo, ZoneId};

/// A target (CR 115.1). An object target keeps the id it had when chosen (CR 400.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Target {
    Player(PlayerId),
    Object(ObjectId),
}

/// Which cost a spell is cast for (CR 601.2b, CR 118.9): its mana cost or
/// its i-th alternative cost. Plan E4 adds the costs from other zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CastCost {
    /// The mana cost (CR 202.1a).
    Normal,
    /// The alternative cost with this index among the spell's (CR 118.9).
    Alternative(u8),
    /// Cast without paying its mana cost (CR 118.9).
    WithoutPaying,
}

/// What was chosen as a spell was cast (design §5.2): the cost, kicker, X and
/// how each hybrid or Phyrexian symbol is paid (plan E3b), the targets and
/// the modes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CastInfo {
    from: ZoneId,
    face: u8,
    targets: SmallVec<[Target; 1]>,
    slots: SmallVec<[u8; 1]>,
    modes: SmallVec<[u8; 2]>,
    cost: CastCost,
    kicked: bool,
    x: u32,
    pays: SmallVec<[SymbolPay; 2]>,
    /// CR 609.4b: mana of any color can be spent to cast it.
    any_color: bool,
    /// The card's id while it was in exile, if it was cast from there: a
    /// reversed cast makes it a new object (CR 733.1, 400.7), and what
    /// remembers the old one must follow. It matters only while the spell is
    /// being cast: a copy that inherits it is never reversed.
    exiled_as: Option<ObjectId>,
    /// Whether it was cast from a graveyard by a permission to cast it this
    /// turn (CR 601.3, decided 7 of plan E4h): a reversed cast gives the
    /// card it becomes the permission back (CR 733.1), as `exiled_as` does
    /// its link.
    by_permission: bool,
}

impl CastInfo {
    /// A spell cast from `from` with face `face` up, nothing chosen yet.
    pub(crate) fn new(from: ZoneId, face: u8) -> CastInfo {
        CastInfo {
            from,
            face,
            targets: SmallVec::new(),
            slots: SmallVec::new(),
            modes: SmallVec::new(),
            cost: CastCost::Normal,
            kicked: false,
            x: 0,
            pays: SmallVec::new(),
            any_color: false,
            exiled_as: None,
            by_permission: false,
        }
    }

    /// The zone the card was cast from (CR 601.2a).
    pub fn from(&self) -> ZoneId {
        self.from
    }

    pub fn face(&self) -> u8 {
        self.face
    }

    pub fn targets(&self) -> &[Target] {
        &self.targets
    }

    /// The target slot of each entry of `targets` (CR 601.2c).
    pub fn slots(&self) -> &[u8] {
        &self.slots
    }

    pub(crate) fn add_target(&mut self, target: Target, slot: u8) {
        self.targets.push(target);
        self.slots.push(slot);
    }

    /// CR 707.10c: target number `index` becomes `target`, in the same slot.
    pub(crate) fn change_target(&mut self, index: usize, target: Target) {
        if let Some(t) = self.targets.get_mut(index) {
            *t = target;
        }
    }

    /// The cost the spell is cast for (CR 601.2b).
    pub fn cost(&self) -> CastCost {
        self.cost
    }

    pub(crate) fn set_cost(&mut self, cost: CastCost) {
        self.cost = cost;
    }

    /// Whether its controller paid the kicker cost (CR 702.33d).
    pub fn kicked(&self) -> bool {
        self.kicked
    }

    pub(crate) fn set_kicked(&mut self, kicked: bool) {
        self.kicked = kicked;
    }

    /// The announced value of X (CR 107.3a); 0 when there is none.
    pub fn x(&self) -> u32 {
        self.x
    }

    pub(crate) fn set_x(&mut self, x: u32) {
        self.x = x;
    }

    /// How each hybrid or Phyrexian symbol is paid, in order (CR 601.2b).
    pub fn pays(&self) -> &[SymbolPay] {
        &self.pays
    }

    pub(crate) fn add_pay(&mut self, pay: SymbolPay) {
        self.pays.push(pay);
    }

    /// CR 609.4b: whether mana of any color can be spent on its cost.
    pub(crate) fn any_color(&self) -> bool {
        self.any_color
    }

    pub(crate) fn set_any_color(&mut self) {
        self.any_color = true;
    }

    /// The card's id in the exile it was cast from, if it was (CR 406.1).
    pub(crate) fn exiled_as(&self) -> Option<ObjectId> {
        self.exiled_as
    }

    pub(crate) fn set_exiled_as(&mut self, id: ObjectId) {
        self.exiled_as = Some(id);
    }

    /// Whether it is cast from a graveyard by a permission (CR 601.3).
    pub(crate) fn by_permission(&self) -> bool {
        self.by_permission
    }

    pub(crate) fn set_by_permission(&mut self) {
        self.by_permission = true;
    }

    /// The chosen modes, ascending (CR 700.2a).
    pub fn modes(&self) -> &[u8] {
        &self.modes
    }

    /// Adds mode `m`, keeping the modes ascending: they run in printed order
    /// whatever order they were chosen in (CR 700.2a, H13).
    pub(crate) fn add_mode(&mut self, m: u8) {
        let at = self.modes.partition_point(|&x| x < m);
        self.modes.insert(at, m);
    }
}

/// What a stack item is (CR 405.1, CR 113.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum StackItemKind {
    /// A spell: its object is in the stack zone.
    Spell,
    /// An activated ability (CR 602.2) of the object `StackItem::object`
    /// names, which may have left the battlefield since.
    Ability { ability: AbilityRef },
    /// A triggered ability (CR 603.3) of the object `StackItem::object`
    /// names, which may have left its zone since (CR 113.7a).
    Triggered { ability: AbilityRef },
}

/// A spell or an ability on the stack (CR 405.1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StackItem {
    object: ObjectId,
    controller: PlayerId,
    cast: CastInfo,
    kind: StackItemKind,
    /// A triggered ability's: what it saw when it triggered (CR 603.2, L7).
    /// Boxed, so the other items don't take its size.
    trigger: Option<Box<TriggerInfo>>,
    /// A delayed triggered ability's: the effect it runs and the context of
    /// the ability that made it (CR 603.7, L8).
    delayed: Option<Box<DelayedTrigger>>,
    /// An ability's: what its source last was, if it left the battlefield
    /// while this waited (CR 608.2h, 113.7a). Boxed like `trigger`.
    source_lki: Option<Box<Known>>,
    /// A spell's: mana spent on it made it uncounterable (CR 106.6, CR
    /// 101.2; decided 7 of plan E4g). It goes with the item, so with the
    /// object leaving the stack.
    uncounterable: bool,
}

impl StackItem {
    pub(crate) fn new(object: ObjectId, controller: PlayerId, cast: CastInfo) -> StackItem {
        StackItem {
            object,
            controller,
            cast,
            kind: StackItemKind::Spell,
            trigger: None,
            delayed: None,
            source_lki: None,
            uncounterable: false,
        }
    }

    /// An activated ability of `source`, which was in `from` as it was
    /// activated (CR 602.2a); nothing chosen yet. The ability is no object
    /// in the stack zone (decided 6).
    pub(crate) fn new_ability(
        source: ObjectId,
        controller: PlayerId,
        ability: AbilityRef,
        from: ZoneId,
    ) -> StackItem {
        StackItem {
            object: source,
            controller,
            cast: CastInfo::new(from, 0),
            kind: StackItemKind::Ability { ability },
            trigger: None,
            delayed: None,
            source_lki: None,
            uncounterable: false,
        }
    }

    /// A triggered ability of `source`, which was in `from` as it was put
    /// on the stack (CR 603.3), with what it saw when it triggered; no
    /// target chosen yet. Like an activated ability, it is no object in the
    /// stack zone (decided 6).
    pub(crate) fn new_triggered(
        source: ObjectId,
        controller: PlayerId,
        ability: AbilityRef,
        from: ZoneId,
        info: TriggerInfo,
    ) -> StackItem {
        StackItem {
            object: source,
            controller,
            cast: CastInfo::new(from, 0),
            kind: StackItemKind::Triggered { ability },
            trigger: Some(Box::new(info)),
            delayed: None,
            source_lki: None,
            uncounterable: false,
        }
    }

    /// A delayed triggered ability `d` (CR 603.7), with what it saw when it
    /// triggered: the source and controller are its creator's (CR 603.7d,
    /// CR 603.7e). It has no target and no mode (L14 (15)), so nothing is
    /// chosen for it.
    pub(crate) fn new_delayed(
        from: ZoneId,
        info: TriggerInfo,
        d: Box<DelayedTrigger>,
    ) -> StackItem {
        StackItem {
            object: d.ctx.source,
            controller: d.ctx.controller,
            cast: CastInfo::new(from, 0),
            kind: StackItemKind::Triggered {
                ability: d.ctx.ability,
            },
            trigger: Some(Box::new(info)),
            delayed: Some(d),
            source_lki: None,
            uncounterable: false,
        }
    }

    /// The spell's object, or the ability's source.
    pub fn object(&self) -> ObjectId {
        self.object
    }

    pub fn kind(&self) -> StackItemKind {
        self.kind
    }

    pub fn is_spell(&self) -> bool {
        self.kind == StackItemKind::Spell
    }

    pub fn controller(&self) -> PlayerId {
        self.controller
    }

    /// A triggered ability's: what it saw when it triggered (CR 603.2).
    pub(crate) fn trigger(&self) -> Option<&TriggerInfo> {
        self.trigger.as_deref()
    }

    /// A delayed triggered ability's: what it runs (CR 603.7).
    pub(crate) fn delayed(&self) -> Option<&DelayedTrigger> {
        self.delayed.as_deref()
    }

    /// What the ability's source last was on the battlefield (CR 608.2h).
    pub(crate) fn source_lki(&self) -> Option<&Known> {
        self.source_lki.as_deref()
    }

    /// The power the item's source had when it left the battlefield (CR
    /// 608.2h); `None` while the item has no last known information of it.
    pub fn source_lki_power(&self) -> Option<i32> {
        self.source_lki.as_ref().map(|k| k.power)
    }

    pub(crate) fn set_source_lki(&mut self, k: Known) {
        self.source_lki = Some(Box::new(k));
    }

    /// Whether mana spent on the spell made it uncounterable (CR 106.6).
    pub(crate) fn uncounterable(&self) -> bool {
        self.uncounterable
    }

    /// CR 106.6: mana spent on the spell makes it uncounterable.
    pub(crate) fn make_uncounterable(&mut self) {
        self.uncounterable = true;
    }

    /// Decided 13: hashes what a loop's key takes of the item: all but its
    /// source's last known information (derived from what left) and whether
    /// it is uncounterable (decided 7 of plan E4g), neither of them in the
    /// old engine's key.
    fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        // Every field named: a new one must be decided here.
        let StackItem {
            object,
            controller,
            cast,
            kind,
            trigger,
            delayed,
            source_lki: _,
            uncounterable: _,
        } = self;
        (object, controller, cast, kind, trigger, delayed).hash(h);
    }

    pub fn cast(&self) -> &CastInfo {
        &self.cast
    }

    pub(crate) fn cast_mut(&mut self) -> &mut CastInfo {
        &mut self.cast
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Stack {
    /// Bottom first (CR 405.2: each new item goes on top).
    items: Vec<StackItem>,
}

impl Stack {
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Bottom first.
    pub(crate) fn items(&self) -> &[StackItem] {
        &self.items
    }

    /// Decided 13: hashes what a loop's key takes of the items.
    pub(crate) fn hash_loop_key<H: Hasher>(&self, h: &mut H) {
        let Stack { items } = self;
        items.len().hash(h);
        for item in items {
            item.hash_loop_key(h);
        }
    }

    pub(crate) fn top(&self) -> Option<&StackItem> {
        self.items.last()
    }

    /// The topmost item with this object: a source may have several
    /// abilities on the stack, and the one being activated is the latest
    /// (decided 6).
    pub(crate) fn item(&self, object: ObjectId) -> Option<&StackItem> {
        self.items.iter().rfind(|i| i.object == object)
    }

    pub(crate) fn item_mut(&mut self, object: ObjectId) -> Option<&mut StackItem> {
        self.items.iter_mut().rfind(|i| i.object == object)
    }

    /// CR 608.2h: `source` left the battlefield, where it last was `k`; its
    /// abilities on the stack that don't yet know this remember it.
    pub(crate) fn remember_source(&mut self, source: ObjectId, k: Known) {
        for item in &mut self.items {
            if !item.is_spell() && item.object == source && item.source_lki.is_none() {
                item.set_source_lki(k);
            }
        }
    }

    /// A new ability item goes on top (CR 602.2a, CR 405.2). A spell's item
    /// is the zone-change pipeline's to push.
    pub(crate) fn push_ability(&mut self, item: StackItem) {
        debug_assert!(!item.is_spell(), "a spell's item is the pipeline's");
        self.items.push(item);
    }

    pub(crate) fn push(&mut self, item: StackItem) {
        self.items.push(item);
    }

    /// Q50 (3): the object left the stack zone; its spell item goes with
    /// it. An ability of the same object stays (CR 113.7a).
    pub(crate) fn forget(&mut self, object: ObjectId) -> Option<StackItem> {
        let i = self
            .items
            .iter()
            .position(|item| item.object == object && item.is_spell())?;
        Some(self.items.remove(i))
    }

    /// CR 608.2n: the topmost item of `source` for `ability`, activated or
    /// triggered, ceases to exist.
    pub(crate) fn remove_ability(
        &mut self,
        source: ObjectId,
        ability: AbilityRef,
    ) -> Option<StackItem> {
        let i = self.items.iter().rposition(|item| {
            item.object == source
                && matches!(
                    item.kind,
                    StackItemKind::Ability { ability: a } | StackItemKind::Triggered { ability: a }
                        if a == ability
                )
        })?;
        Some(self.items.remove(i))
    }

    /// CR 800.4a: the abilities `player` controls, activated and triggered,
    /// cease to exist.
    pub(crate) fn forget_abilities_of(&mut self, player: PlayerId) {
        self.items
            .retain(|item| item.is_spell() || item.controller != player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ZoneId;
    use crate::testing::{BOLT, MURDER, RENEWAL, main_phase, put};

    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    #[test] // CR 405.2, CR 601.2a, CR 601.2c
    fn the_last_spell_cast_is_on_top_and_keeps_its_chosen_targets() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        let bolt = put(&mut g, BOLT, P2, ZoneId::Stack);
        let renewal = put(&mut g, RENEWAL, P3, ZoneId::Stack);
        g.state_mut()
            .stack_item_mut(bolt)
            .unwrap_or_else(|| panic!("no item"))
            .cast_mut()
            .add_target(Target::Player(P3), 0);
        assert_eq!(g.state().stack.top().map(StackItem::object), Some(renewal));
        let cast = g.state().stack()[0].cast();
        assert_eq!(
            (cast.from(), cast.face(), cast.targets(), cast.slots()),
            (ZoneId::Hand(P2), 0, &[Target::Player(P3)][..], &[0][..])
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // decided 6
    fn the_activating_item_is_the_topmost_of_its_source() {
        use crate::card::AbilitySlot;
        use crate::testing::{extra, extra_def, main_phase_in};
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        let totem = put(
            &mut g,
            extra_def("Test Totem"),
            PlayerId(0),
            ZoneId::Battlefield,
        );
        let c = g.chars(totem).unwrap_or_else(|| panic!("no chars"));
        let (first, second) = (
            c.ability(AbilitySlot::Printed(0)),
            c.ability(AbilitySlot::Printed(1)),
        );
        for ability in [first, second] {
            let item = StackItem::new_ability(totem, PlayerId(0), ability, ZoneId::Battlefield);
            g.state_mut().push_ability_item(item);
        }
        g.state_mut()
            .stack_item_mut(totem)
            .unwrap_or_else(|| panic!("no item"))
            .cast_mut()
            .add_target(Target::Player(P2), 0);
        let stack = g.state().stack();
        assert!(stack[0].cast().targets().is_empty());
        assert_eq!(stack[1].cast().targets(), [Target::Player(P2)]);
        assert_eq!(stack[1].kind(), StackItemKind::Ability { ability: second });
        assert_eq!(
            g.state().stack_item(totem).map(StackItem::kind),
            Some(stack[1].kind())
        );
    }

    #[test] // CR 700.2a
    fn modes_are_kept_ascending_whatever_order_they_are_chosen_in() {
        let mut cast = CastInfo::new(ZoneId::Hand(P2), 0);
        assert!(cast.modes().is_empty());
        for m in [2, 0, 1] {
            cast.add_mode(m);
        }
        assert_eq!(cast.modes(), [0, 1, 2]);
    }

    #[test] // CR 800.4a
    fn a_player_leaving_takes_their_spells_off_the_stack() {
        let mut g = main_phase(3, vec![MURDER; 20]);
        put(&mut g, BOLT, P2, ZoneId::Stack);
        put(&mut g, RENEWAL, P3, ZoneId::Stack);
        assert!(g.concede(P2));
        assert_eq!(
            g.state()
                .stack()
                .iter()
                .map(StackItem::controller)
                .collect::<Vec<_>>(),
            vec![P3]
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
