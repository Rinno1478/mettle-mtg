//! The effect tree (decided 3, design §5.3): what a spell does, compiled
//! from card IR with no strings left. Children are numbered as in the old
//! engine (`effects.rs` `child`), so a [`Path`] names the same node in both.

use smallvec::SmallVec;

use super::filter::{Filter, FilterZone, Rel};
use super::{AbilitySlot, Keywords, ManaBag, Names, TriggerKinds, TriggerWhen};
use crate::cost::CostShape;
use crate::counters::CounterKind;
use crate::ids::DefId;
use crate::procs::escapes::EscapeId;
use crate::state::PlayerRule;

/// A node of an effect tree: the child numbers from the root.
pub(crate) type Path = SmallVec<[u8; 6]>;

/// A one-shot effect (CR 608.2c: in written order).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Eff {
    /// "…, then …".
    Seq(Box<[Eff]>),
    /// "You may …" (CR 608.2d).
    May(Box<Eff>),
    If {
        cond: Cond,
        then: Box<Eff>,
        otherwise: Option<Box<Eff>>,
    },
    /// "[who] may [action]. If they do, [then]. If they don't, [otherwise]." (CR 118.12)
    IfDoes {
        who: PlayerSel,
        action: Box<Eff>,
        then: Box<Eff>,
        otherwise: Option<Box<Eff>>,
    },
    /// "[effect] unless [payer] pays [cost]" (CR 118.12a).
    Unless {
        payer: PlayerSel,
        cost: CostShape,
        effect: Box<Eff>,
    },
    /// "[who] pays [cost]" as an effect, the action of an "if they do"
    /// (CR 118.12); paid part by part when it runs (J7).
    Pay {
        who: PlayerSel,
        cost: CostShape,
    },
    /// "Each player …" (CR 101.4).
    ForEachPlayer {
        players: Rel,
        effect: Box<Eff>,
    },
    /// "Choose N —" (CR 700.2); only at the root of a spell's or an
    /// ability's effect (a triggered one's from plan E4h, decided 10).
    Modal {
        min: u8,
        max: u8,
        modes: Box<[Eff]>,
    },
    DealDamage {
        to: Recipient,
        amount: Qty,
    },
    Destroy(ObjSet),
    /// CR 406.3: exile the objects, face down if `face_down` (CR 406.3a);
    /// remember the new objects under name `remember` (CR 406.6, CR 607.2a).
    Exile {
        what: ObjSet,
        face_down: bool,
        remember: Option<u8>,
    },
    Untap(ObjSet),
    Counter(ObjSet),
    /// CR 122.1: put `amount` counters of kind `counter` on each object.
    PutCounters {
        what: ObjSet,
        counter: CounterKind,
        amount: Qty,
    },
    /// CR 609.3: remove as many as `amount` counters from each object.
    RemoveCounters {
        what: ObjSet,
        counter: CounterKind,
        amount: Qty,
    },
    /// CR 111.2: `count` tokens of definition `token` under the control of
    /// `controller` (K8). With `attacking`, each enters tapped and attacking
    /// (CR 508.4; decided 4 of plan E4h, S2): it is created untapped, then
    /// tapped with no event, and then, in the order made, it attacks a
    /// player the active player chooses.
    CreateToken {
        token: DefId,
        count: Qty,
        controller: PlayerSel,
        attacking: bool,
    },
    /// CR 701.47a: amass [subtype] `count` (L10). The subtype is an id of
    /// the pool's subtype table; the pool knows its Army token
    /// (`CardPool::army`).
    Amass {
        subtype: u32,
        count: Qty,
    },
    Move {
        what: ObjSet,
        to: Dest,
    },
    Sacrifice {
        who: PlayerSel,
        what: ObjSet,
    },
    Draw {
        who: PlayerSel,
        amount: Qty,
    },
    Discard {
        who: PlayerSel,
        what: DiscardSel,
    },
    GainLife {
        who: PlayerSel,
        amount: Qty,
    },
    LoseLife {
        who: PlayerSel,
        amount: Qty,
    },
    /// CR 106.3: one of `bags`, precomputed at lowering (H12).
    AddMana {
        to: Option<PlayerSel>,
        bags: SmallVec<[ManaBag; 1]>,
    },
    /// CR 106.3, CR 107.3: mana whose amount (X, a mana value) is worked out
    /// as the effect runs (the old engine's dynamic mana, `effects.rs`
    /// `dynamic_mana_bags`).
    AddManaX {
        to: Option<PlayerSel>,
        kind: ManaCount,
        amount: Qty,
    },
    /// CR 106.3, CR 605.1b: one mana of a type the mana ability that
    /// triggered this one produced (the old engine's "type produced by
    /// trigger", `effects.rs` 1446-1461, L9): an outcome per type, in
    /// W U B R G C order, worked out as the effect runs.
    AddManaProduced {
        to: Option<PlayerSel>,
    },
    /// CR 106.3: mana whose outcomes depend on the game (S5, decided 6 of
    /// plan E4g): worked out now by `Game::dynamic_bags`, whether it is
    /// added, shown or planned.
    AddManaDynamic {
        to: Option<PlayerSel>,
        spec: DynMana,
    },
    /// CR 701.23
    Search {
        who: PlayerSel,
        filter: Filter,
        count: u8,
        to: Dest,
        reveal: bool,
    },
    /// CR 701.24
    Shuffle(PlayerSel),
    /// CR 701.22
    Scry {
        who: PlayerSel,
        amount: Qty,
    },
    LookAtTop {
        who: PlayerSel,
        count: Qty,
        take: Option<Take>,
        rest: RestOrder,
    },
    /// Cards `who` chooses from one of their zones go to `to`.
    MoveCards {
        who: PlayerSel,
        from: FilterZone,
        count: Qty,
        to: Dest,
    },
    RevealUntil {
        who: PlayerSel,
        filter: Filter,
        found_to: Dest,
        rest_to: Dest,
    },
    /// Choose a card name and keep it in name store `store`.
    ChooseName {
        store: u8,
    },
    /// CR 104.2b
    WinGame(PlayerSel),
    /// CR 104.3e
    LoseGame(PlayerSel),
    /// CR 603.7: makes a delayed triggered ability that runs `effect` (child
    /// 0) when `when` next happens. It has no target of its own (L14 (15)):
    /// a target its effect refers to is one of the ability that made it.
    Delayed {
        when: TriggerWhen,
        effect: Box<Eff>,
    },
    /// A card-specific procedure (decided 13).
    Escape(EscapeId),
    /// CR 611.2c, CR 611.2d: each object of the set (decided when the effect
    /// resolves) gets +`power`/+`toughness` until end of turn (layer 7c,
    /// CR 613.4c); the amounts are worked out once.
    Pump {
        what: ObjSet,
        power: Qty,
        toughness: Qty,
    },
    /// CR 702: each object of the set gains `keywords` until end of turn
    /// (layer 6, CR 613.1f).
    GainKeywords {
        what: ObjSet,
        keywords: Keywords,
    },
    /// CR 613.1b: the controller of the effect gains control of each object
    /// of the set, until end of turn or for good.
    GainControl {
        what: ObjSet,
        until_end_of_turn: bool,
    },
    /// CR 707.2, CR 707.9a: for each object of the set, a token that is a
    /// copy of it, with the keywords and abilities of `except` besides. The
    /// tokens made replace what this resolution remembers under `remember`,
    /// and nothing else does (decided 12 of plan E4h, S10: not the source's
    /// link, so a second resolution keeps its own).
    CreateTokenCopy {
        of: ObjSet,
        except: CopyExcept,
        remember: Option<u8>,
    },
    /// CR 707.10, CR 707.10c: a copy of each spell of the set, its
    /// controller choosing new targets if `new_targets`.
    CopySpell {
        what: ObjSet,
        new_targets: bool,
    },
    /// CR 701.3a: attach the source to target 0 (equip, CR 702.6a).
    Attach,
    /// CR 611.2a: `who` gets `rule` until the controller's next turn, or
    /// until end of turn.
    PlayerRule {
        who: PlayerSel,
        rule: PlayerRule,
        until_end_of_turn: bool,
    },
    /// CR 702.26: the objects of the set phase out.
    PhaseOut(ObjSet),
    /// CR 707.12: a copy of each card of the set, remembered under name
    /// `remember`.
    CopyCard {
        what: ObjSet,
        remember: u8,
    },
    /// CR 608.2g, CR 118.9: the controller casts the object as this resolves,
    /// without paying its mana cost.
    Cast(ObjSet),
    /// CR 707.5, CR 614.1c: the source enters as a copy of an object matching
    /// `of`, with the exceptions of `except`.
    EnterAsCopy {
        of: Filter,
        except: CopyExcept,
    },
    /// CR 500.8: another combat phase directly after this one (decided 5 of
    /// plan E4h, S3), with no main phase after it: the IR has none (Q55).
    AdditionalCombatPhase,
    /// CR 601.3: the effect's controller may cast each card of the set this
    /// turn, from the graveyard it is in (decided 7 of plan E4h, S5). The
    /// permission ends as the card moves (CR 400.7) and in the cleanup step
    /// (CR 514.2). Lowering takes a target alone.
    MayCastThisTurn(ObjSet),
    /// CR 701.20a: the cards are revealed (decided 8 of plan E4h, S7): one
    /// `Revealed` event, by the owner of the first, nothing if there are
    /// none; no card moves.
    Reveal(ObjSet),
    /// CR 701.26a: each object on the battlefield taps, in order; one that
    /// is tapped already logs nothing (decided 9 of plan E4h, S8).
    Tap(ObjSet),
    /// CR 608.2d, CR 701.26a: the effect's controller chooses to tap or to
    /// untap the objects (decided 9 of plan E4h, S8), asked when one of
    /// them is on the battlefield.
    TapOrUntap(ObjSet),
    /// CR 406.3, CR 400.7: each object on the battlefield is exiled, then
    /// returned to the battlefield under its owner's control as a new
    /// object (decided 11 of plan E4h, S9). A token stays in exile
    /// (CR 111.8).
    Flicker(ObjSet),
}

/// What a copy has besides what it copies (CR 707.9).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct CopyExcept {
    /// Subtypes added (CR 707.9b).
    pub(crate) subtypes: SmallVec<[u32; 1]>,
    /// Keyword abilities granted (CR 707.9a), as the marks the engine runs.
    /// Each takes a number of the face's granted slots, though only the
    /// triggered abilities are kept there (decided 12 of plan E4h).
    pub(crate) keywords: Keywords,
    /// Triggered abilities granted (CR 707.9a): slots of the face's
    /// `granted`.
    pub(crate) granted: SmallVec<[AbilitySlot; 1]>,
}

/// The kinds of mana whose outcomes depend on the game (S5, decided 6 of
/// plan E4g), the old engine's dynamic mana specs. Each outcome is one bag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum DynMana {
    /// CR 903.4f: one mana of a color in the controller's commander
    /// identity (decided 9 of plan E4f).
    CommanderIdentity,
    /// CR 106.7: one mana of a color a land an opponent controls could
    /// produce.
    OpponentLandColors,
    /// CR 106.4: `per` added to the mana pool `times` times, as one outcome.
    Times { per: ManaBag, times: Qty },
    /// CR 607.2a: one mana of a color of the object (an imprinted card).
    ColorOf(ObjRef),
    /// CR 106.4: one mana of a color among the permanents matching the
    /// filter; none if they have no color (CR 106.5).
    ColorsAmong(Filter),
}

/// What an amount of mana is of (J4): the three specs the old engine counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ManaCount {
    /// Each mana of any one of the five colors (CR 106.1a).
    AnyColor,
    /// All mana of one color of choice.
    AnyOneColor,
    /// Colorless mana.
    Colorless,
}

/// A number (CR 107.1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Qty {
    Fixed(i64),
    /// The announced X (CR 107.3); 0 where none was announced.
    X,
    PowerOf(ObjRef),
    /// The objects matching the filter, in its zone.
    Count(Filter),
    /// The most cards a player discarded this way.
    MostDiscarded,
    LifeOf(PlayerSel),
    /// The cards in a player's library (CR 401.3).
    CardsInLibrary(PlayerSel),
    HalfRoundedUp(Box<Qty>),
    /// "That much": the life gained or lost that triggered the ability
    /// (CR 603.2); only in a triggered ability (lowering refuses it
    /// elsewhere, as the old `support.rs` does).
    TriggeringAmount,
    /// The object's mana value (CR 202.3), from what the effect knows of it
    /// (CR 608.2h).
    ManaValueOf(ObjRef),
    /// The number of counters of a kind on the object (CR 122.1); 0 once it
    /// has left the battlefield (CR 122.2).
    CountersOn(ObjRef, CounterKind),
    /// "The number of [objects] [player] controls" (S11): the permanents of
    /// that player matching the filter, whose own controller is not looked
    /// at; 0 with no player.
    CountOf {
        filter: Filter,
        controller: PlayerSel,
    },
    /// The players other than the controller dealt combat damage this turn,
    /// those who have left the game too (decided 6 of plan E4h, S4; CR
    /// 510.2).
    OpponentsDealtCombatDamageThisTurn,
}

/// A player an effect refers to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum PlayerSel {
    /// The controller.
    You,
    /// The player [`Eff::ForEachPlayer`] is at.
    Each,
    /// The player chosen for target slot n.
    Target(u8),
    ControllerOf(ObjRef),
    /// "That player": the player of the event that triggered the ability
    /// (CR 603.2); only in a triggered ability.
    Triggering,
}

/// One object an effect refers to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ObjRef {
    /// The source of the effect.
    This,
    /// The object chosen for target slot n.
    Target(u8),
    /// "That card", "that spell": the object of the event that triggered
    /// the ability (CR 603.2); only in a triggered ability.
    Triggering,
    /// The objects remembered under name n (CR 607.2a).
    Remembered(u8),
}

/// The objects an effect acts on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ObjSet {
    One(ObjRef),
    /// Every object matching the filter, in its zone.
    All(Filter),
    TopOfLibrary {
        owner: PlayerSel,
        count: Qty,
    },
    /// `count` objects `who` chooses among those matching the filter.
    ChosenFrom {
        who: PlayerSel,
        filter: Filter,
        count: u8,
    },
}

/// Who or what is dealt damage.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Recipient {
    /// Whatever was chosen for target slot n, player or object.
    Target(u8),
    Player(PlayerSel),
    Object(ObjRef),
}

/// Where moved cards go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Dest {
    Hand,
    Battlefield,
    /// Onto the battlefield tapped (CR 614.1c; decided 11 of plan E4f).
    BattlefieldTapped,
    Graveyard,
    Exile,
    LibraryTop,
    LibraryBottom,
}

/// What a player discards (CR 701.9).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum DiscardSel {
    /// The whole hand.
    Hand,
    /// Cards the player chooses among those matching the filter.
    Chosen {
        count: Qty,
        filter: Filter,
    },
    Random(Qty),
}

/// The cards a player may take from those looked at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Take {
    pub(crate) filter: Filter,
    pub(crate) up_to: u8,
    pub(crate) to: Dest,
}

/// Where the cards looked at and not taken go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RestOrder {
    TopAnyOrder,
    BottomAnyOrder,
    BottomRandom,
}

/// A condition of an [`Eff::If`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Cond {
    /// left ≥ right.
    AtLeast(Qty, Qty),
    /// CR 702.33d: the spell was kicked.
    Kicked,
    /// CR 903.3d: "if you control a commander", anyone's (decided 10 of plan
    /// E4f).
    ControlCommander,
    /// "If you haven't added mana with this ability this turn" (decided
    /// 17, L9): the ability's source and slot are not in the turn's record.
    UnusedThisTurn,
    /// "If this permanent is on the battlefield": the intervening "if" of
    /// cumulative upkeep (CR 702.24a, decided 15), which the old engine
    /// leaves out (L14 (9b)).
    OnBattlefield(ObjRef),
    /// "If this is tapped" (CR 603.4; decided 10 of plan E4g, S10): the
    /// source's tapped status while it is on the battlefield, phased out or
    /// not (as the old engine reads it), else its last known information's
    /// (CR 608.2h).
    ThisTapped,
    /// "If not [condition]".
    Not(Box<Cond>),
    /// "Activate only during combat": the step is one of the combat phase's
    /// (CR 506.1), in anyone's turn (decided 5 of plan E4h, S3).
    InCombat,
    /// "If the top card of [who]'s library is [filter]" (decided 8 of plan
    /// E4h, S7): false with an empty library. The filter has no zone (the
    /// old engine's `matches_card` reads none).
    TopOfLibraryMatches { who: PlayerSel, filter: Filter },
}

impl Eff {
    /// The steps of this effect that add mana: the effect itself, or those
    /// of a sequence's steps that do (CR 605.1a), and, as the whole effect,
    /// an "if" each of whose branches adds mana (decided 6 of plan E4g; the
    /// old engine's `conditional_mana`). The one place that knows where a
    /// mana ability's mana is, so that what finds its outcomes and what
    /// asks whether they are the game's to work out agree.
    pub(crate) fn mana_steps(&self) -> impl Iterator<Item = &Eff> {
        let (steps, whole) = match self {
            Eff::Seq(steps) => (&steps[..], false),
            e => (std::slice::from_ref(e), true),
        };
        steps
            .iter()
            .filter(move |e| e.adds_mana_once() || (whole && e.is_conditional_mana()))
    }

    /// Mana added once: fixed outcomes, or ones the game works out.
    fn adds_mana_once(&self) -> bool {
        matches!(self, Eff::AddMana { .. } | Eff::AddManaDynamic { .. })
    }

    /// "Add A. If [condition], instead add B": an "if" both of whose
    /// branches add mana (the old engine's `conditional_mana`).
    fn is_conditional_mana(&self) -> bool {
        matches!(self, Eff::If { then, otherwise: Some(o), .. }
            if then.adds_mana_once() && o.adds_mana_once())
    }

    /// Whether this effect or a child adds mana of a color an opponent's
    /// land could produce (CR 106.7): such an ability defines no type of
    /// mana for another of its kind (decided 6 of plan E4g).
    pub(crate) fn adds_opponent_land_colors(&self) -> bool {
        matches!(
            self,
            Eff::AddManaDynamic {
                spec: DynMana::OpponentLandColors,
                ..
            }
        ) || (0..=u8::MAX)
            .map_while(|i| self.child(i))
            .any(Eff::adds_opponent_land_colors)
    }

    /// Child `i` by the old engine's numbering (decided 3): Seq's i-th
    /// effect, Modal's mode i, 0 for May, Unless, ForEachPlayer and Delayed;
    /// IfDoes 0 action, 1 then, 2 otherwise; If 0 then, 1 otherwise.
    pub(crate) fn child(&self, i: u8) -> Option<&Eff> {
        let i = usize::from(i);
        match self {
            Eff::Seq(v) | Eff::Modal { modes: v, .. } => v.get(i),
            Eff::May(x)
            | Eff::Unless { effect: x, .. }
            | Eff::ForEachPlayer { effect: x, .. }
            | Eff::Delayed { effect: x, .. } => (i == 0).then_some(&**x),
            Eff::IfDoes {
                action,
                then,
                otherwise,
                ..
            } => match i {
                0 => Some(action),
                1 => Some(then),
                2 => otherwise.as_deref(),
                _ => None,
            },
            Eff::If {
                then, otherwise, ..
            } => match i {
                0 => Some(then),
                1 => otherwise.as_deref(),
                _ => None,
            },
            _ => None,
        }
    }

    /// The token definitions this effect and its children create: the
    /// tokens made, and the Army token of each amass (as the old engine's
    /// `tokens_created`, `card.rs` 1100-1105), which `names` knows.
    pub(crate) fn tokens_created(&self, names: &Names, out: &mut Vec<DefId>) {
        match self {
            Eff::CreateToken { token, .. } => out.push(*token),
            Eff::Amass { subtype, .. } => out.extend(names.army(*subtype).map(|(_, token)| token)),
            _ => {}
        }
        for child in (0..=u8::MAX).map_while(|i| self.child(i)) {
            child.tokens_created(names, out);
        }
    }

    /// Whether this effect or a child makes a token that is a copy
    /// (plan E4d): the card can create the pool's Copy token.
    pub(crate) fn makes_token_copy(&self) -> bool {
        matches!(self, Eff::CreateTokenCopy { .. })
            || (0..=u8::MAX)
                .map_while(|i| self.child(i))
                .any(Eff::makes_token_copy)
    }

    /// The kinds of trigger of the delayed triggered abilities this effect
    /// and its children make (decided 5, 12).
    pub(crate) fn delayed_kinds(&self) -> TriggerKinds {
        let own = match self {
            Eff::Delayed { when, .. } => when.kind(),
            _ => TriggerKinds::default(),
        };
        (0..=u8::MAX)
            .map_while(|i| self.child(i))
            .fold(own, |k, c| k.with(c.delayed_kinds()))
    }

    /// The target slots this effect and its children refer to, as a bit
    /// mask (H13; the old engine's `card::target_slots`). Slots from 32 on
    /// have no bit.
    pub(crate) fn target_mask(&self) -> u32 {
        let own = match self {
            Eff::Seq(_)
            | Eff::May(_)
            | Eff::Modal { .. }
            | Eff::ForEachPlayer { .. }
            | Eff::Delayed { .. } => 0,
            Eff::If { cond, .. } => cond.target_mask(),
            Eff::IfDoes { who, .. } => who.target_mask(),
            Eff::Unless { payer, .. } => payer.target_mask(),
            Eff::Pay { who, .. } => who.target_mask(),
            Eff::DealDamage { to, amount } => to.target_mask() | amount.target_mask(),
            Eff::Destroy(s)
            | Eff::Exile { what: s, .. }
            | Eff::Untap(s)
            | Eff::Counter(s)
            | Eff::PhaseOut(s)
            | Eff::CopyCard { what: s, .. }
            | Eff::Cast(s)
            | Eff::MayCastThisTurn(s)
            | Eff::Reveal(s)
            | Eff::Tap(s)
            | Eff::TapOrUntap(s)
            | Eff::Flicker(s) => s.target_mask(),
            Eff::PlayerRule { who, .. } => who.target_mask(),
            Eff::EnterAsCopy { .. } | Eff::AdditionalCombatPhase => 0,
            Eff::PutCounters { what, amount, .. } | Eff::RemoveCounters { what, amount, .. } => {
                what.target_mask() | amount.target_mask()
            }
            Eff::CreateToken {
                count, controller, ..
            } => count.target_mask() | controller.target_mask(),
            Eff::Amass { count, .. } => count.target_mask(),
            Eff::Move { what, .. } => what.target_mask(),
            Eff::Sacrifice { who, what } => who.target_mask() | what.target_mask(),
            Eff::Draw { who, amount }
            | Eff::GainLife { who, amount }
            | Eff::LoseLife { who, amount }
            | Eff::Scry { who, amount }
            | Eff::MoveCards {
                who, count: amount, ..
            }
            | Eff::LookAtTop {
                who, count: amount, ..
            } => who.target_mask() | amount.target_mask(),
            Eff::Discard { who, what } => {
                who.target_mask()
                    | match what {
                        DiscardSel::Hand => 0,
                        DiscardSel::Chosen { count: q, .. } | DiscardSel::Random(q) => {
                            q.target_mask()
                        }
                    }
            }
            Eff::AddMana { to, .. } | Eff::AddManaProduced { to } => {
                to.as_ref().map_or(0, PlayerSel::target_mask)
            }
            Eff::AddManaDynamic { to, spec } => {
                to.as_ref().map_or(0, PlayerSel::target_mask) | spec.target_mask()
            }
            Eff::AddManaX { to, amount, .. } => {
                to.as_ref().map_or(0, PlayerSel::target_mask) | amount.target_mask()
            }
            Eff::Search { who, .. }
            | Eff::Shuffle(who)
            | Eff::RevealUntil { who, .. }
            | Eff::WinGame(who)
            | Eff::LoseGame(who) => who.target_mask(),
            Eff::ChooseName { .. } | Eff::Escape(_) => 0,
            Eff::Pump {
                what,
                power,
                toughness,
            } => what.target_mask() | power.target_mask() | toughness.target_mask(),
            Eff::GainKeywords { what, .. }
            | Eff::GainControl { what, .. }
            | Eff::CopySpell { what, .. } => what.target_mask(),
            Eff::CreateTokenCopy { of, .. } => of.target_mask(),
            // The equipment attaches to its one target (CR 702.6a).
            Eff::Attach => slot(0),
        };
        (0..=u8::MAX)
            .map_while(|i| self.child(i))
            .fold(own, |m, c| m | c.target_mask())
    }
}

/// The bit of target slot `n`; none from 32 on.
fn slot(n: u8) -> u32 {
    1u32.checked_shl(u32::from(n)).unwrap_or(0)
}

impl Cond {
    /// Whether this reads whether its source is tapped ("if this is
    /// tapped", CR 603.4), alone or negated.
    pub(crate) fn reads_tapped(&self) -> bool {
        match self {
            Cond::ThisTapped => true,
            Cond::Not(c) => c.reads_tapped(),
            Cond::AtLeast(..)
            | Cond::Kicked
            | Cond::ControlCommander
            | Cond::UnusedThisTurn
            | Cond::OnBattlefield(_)
            | Cond::InCombat
            | Cond::TopOfLibraryMatches { .. } => false,
        }
    }

    fn target_mask(&self) -> u32 {
        match self {
            Cond::AtLeast(a, b) => a.target_mask() | b.target_mask(),
            Cond::OnBattlefield(r) => r.target_mask(),
            Cond::Not(c) => c.target_mask(),
            Cond::TopOfLibraryMatches { who, .. } => who.target_mask(),
            Cond::Kicked
            | Cond::ControlCommander
            | Cond::UnusedThisTurn
            | Cond::ThisTapped
            | Cond::InCombat => 0,
        }
    }
}

impl Qty {
    fn target_mask(&self) -> u32 {
        match self {
            Qty::Fixed(_)
            | Qty::X
            | Qty::Count(_)
            | Qty::MostDiscarded
            | Qty::TriggeringAmount
            | Qty::OpponentsDealtCombatDamageThisTurn => 0,
            Qty::PowerOf(r) | Qty::ManaValueOf(r) | Qty::CountersOn(r, _) => r.target_mask(),
            Qty::LifeOf(p) | Qty::CardsInLibrary(p) | Qty::CountOf { controller: p, .. } => {
                p.target_mask()
            }
            Qty::HalfRoundedUp(q) => q.target_mask(),
        }
    }
}

impl DynMana {
    fn target_mask(&self) -> u32 {
        match self {
            DynMana::Times { times, .. } => times.target_mask(),
            DynMana::ColorOf(r) => r.target_mask(),
            DynMana::CommanderIdentity | DynMana::OpponentLandColors | DynMana::ColorsAmong(_) => 0,
        }
    }
}

impl PlayerSel {
    fn target_mask(&self) -> u32 {
        match self {
            PlayerSel::You | PlayerSel::Each | PlayerSel::Triggering => 0,
            PlayerSel::Target(n) => slot(*n),
            PlayerSel::ControllerOf(r) => r.target_mask(),
        }
    }
}

impl ObjRef {
    fn target_mask(&self) -> u32 {
        match self {
            ObjRef::This | ObjRef::Triggering | ObjRef::Remembered(_) => 0,
            ObjRef::Target(n) => slot(*n),
        }
    }
}

impl ObjSet {
    fn target_mask(&self) -> u32 {
        match self {
            ObjSet::One(r) => r.target_mask(),
            ObjSet::All(_) => 0,
            ObjSet::TopOfLibrary { owner, count } => owner.target_mask() | count.target_mask(),
            ObjSet::ChosenFrom { who, .. } => who.target_mask(),
        }
    }
}

impl Recipient {
    fn target_mask(&self) -> u32 {
        match self {
            Recipient::Target(n) => slot(*n),
            Recipient::Player(p) => p.target_mask(),
            Recipient::Object(r) => r.target_mask(),
        }
    }
}
