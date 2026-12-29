//! One game in lockstep. The old engine and mettle-core get the same seed, decks
//! and inputs; before every decision their pending decisions and their states
//! are compared, and at the end their states and endings. The first
//! difference stops the game and is reported with what reproduces it.

use std::any::Any;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};

use kiln_engine::rng::{GameRng, splitmix64};
use mettle_cards::ir::{Ability, CostPart, Effect, Quantity, ReplaceEvent};
use mettle_policy::{GreedyPolicy, Policy, RandomPolicy};
use mettle_types::{CardType, PlayerId};
use serde::Serialize;
use serde_json::Value;

use crate::cards::CardSets;
use crate::decks::{
    e3_deck, e3b_deck, e3b_rod_deck, e4a_deck, e4b_deck, e4c_deck, e4d_deck, e4e_deck,
    e4f_commanders, e4f_deck, e4g_deck, e4h_commanders, e4h_deck, land_deck, policy_seed,
    spell_deck,
};
use crate::known::{
    ARTIFACT_COUNT_MOXES, CUMULATIVE_UPKEEP, DIES_OTHER_CREATURE, DIES_THIS, OPAL_ANIMATES,
    OPPONENT_LAND_COLOR_SOURCES, SENTINEL, SHELTER, TAPPED_TRIGGERS, explain,
};
use crate::real::RealDeck;
use crate::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, EndSnapshot, PublicSummary, StackSummary,
    StepSnapshot, new_option_for_old, old_eliminations,
};

/// How many of each engine's last events a divergence carries.
const LAST_EVENTS: usize = 12;

/// The decisions after which the harness stops a game that has not ended
/// ([`GameSpec::max_decisions`]). It stops the games that never end in either
/// engine, such as a mandatory chain of triggers whose stack keeps growing,
/// so that no loop key repeats and the turn never ends (CR 104.4b). The
/// longest suite game that ends takes 49,606 decisions (E1,
/// `p5-x100-pass500-keep700-concede0` game 18); 30,000 capped 154 E1 and E2
/// games, and a higher cap makes each runaway game slower, as every decision
/// costs more with a longer stack (plan E4b, Task 10).
pub const DEFAULT_MAX_DECISIONS: u64 = 60_000;

/// What the generated decks hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DeckKind {
    /// The six lands only ([`land_deck`]).
    Lands,
    /// Lands and the seven other E2 cards ([`spell_deck`]).
    Spells { land_permille: u64 },
    /// Lands and the 38 other E3a cards ([`e3_deck`]); needs
    /// [`crate::cards::card_sets_e3`].
    E3 { land_permille: u64 },
    /// The nine lands and the 50 other E3b cards ([`e3b_deck`]); needs
    /// [`crate::cards::card_sets_e3b`].
    E3b { land_permille: u64 },
    /// [`DeckKind::E3b`] with Test Rod and Test Wall among the spells
    /// ([`e3b_rod_deck`]); only for the KD-2 test of an activation, which
    /// needs [`crate::cards::card_sets_e3b_with_rod`].
    #[doc(hidden)]
    E3bRod { land_permille: u64 },
    /// The nine E3b lands and the 80 other E4a cards ([`e4a_deck`]); needs
    /// [`crate::cards::card_sets_e4a`].
    E4a { land_permille: u64 },
    /// The nine E3b lands and the 98 other E4b cards ([`e4b_deck`]); needs
    /// [`crate::cards::card_sets_e4b`].
    E4b { land_permille: u64 },
    /// The ten E4c lands and the 109 other E4c cards ([`e4c_deck`]); needs
    /// [`crate::cards::card_sets_e4c`].
    E4c { land_permille: u64 },
    /// The eleven E4d lands and the 120 other E4d cards ([`e4d_deck`]); needs
    /// [`crate::cards::card_sets_e4d`].
    E4d { land_permille: u64 },
    /// The eleven E4d lands and the 125 other E4e cards ([`e4e_deck`]); needs
    /// [`crate::cards::card_sets_e4e`].
    E4e { land_permille: u64 },
    /// The twelve E4f lands and the 126 other E4f cards ([`e4f_deck`]), each
    /// seat with its commanders ([`e4f_commanders`]); needs
    /// [`crate::cards::card_sets_e4f`].
    E4f { land_permille: u64 },
    /// The eighteen E4g lands and the 134 other E4g cards ([`e4g_deck`]),
    /// each seat with its E4f commanders ([`e4f_commanders`], plan E4g,
    /// decided 12); needs [`crate::cards::card_sets_e4g`].
    E4g { land_permille: u64 },
    /// The nineteen E4h lands and the 144 other E4h cards ([`e4h_deck`]),
    /// each seat with its E4h commanders ([`e4h_commanders`], plan E4h,
    /// decided 15); needs [`crate::cards::card_sets_e4h`].
    E4h { land_permille: u64 },
    /// The verified decks of the real card sets with their commanders: seat
    /// s of game g ([`GameSpec::game`]) plays deck (s + g) mod their number
    /// ([`CardSets::decks`]), whatever [`GameSpec::deck_size`] says; needs
    /// [`crate::real::real_cards`].
    Real,
}

/// Who decides for the seats on the old engine's view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Pilots {
    /// The old harness's random AI ([`RandomPolicy`], F1).
    Random,
    /// [`GreedyPolicy`] for every seat and every decision, mulligans too;
    /// `pass_permille` and `keep_permille` are not used.
    Greedy,
}

/// One comparison game: the seats, the generated decks' kind and size, the
/// rules constants, the old harness's random AI (F1) and the game's seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameSpec {
    pub players: usize,
    pub deck_size: usize,
    pub starting_life: i64,
    pub max_turns: u32,
    /// The harness's own limit, not a rule of the game: after this many
    /// decisions, all matched, the game stops with no divergence and the
    /// result `capped at {n} decisions` ([`EndSnapshot::capped`]). A capped
    /// game passes, as every decision up to the cap was compared.
    pub max_decisions: u64,
    pub pass_permille: u64,
    pub keep_permille: u64,
    /// Chance per mille, before each decision not taken from the script, that
    /// the deciding player concedes (the old harness's draw, F1).
    pub concede_permille: u64,
    /// Whether mettle-core's invariants and every seat's view audit run after
    /// each input.
    pub checks: bool,
    pub seed: u64,
    pub deck: DeckKind,
    pub pilots: Pilots,
    /// Chance per mille, drawn from its own stream only when above 0 and only
    /// when the deciding player did not concede, that another player still in
    /// the game concedes (CR 104.3a: at any time).
    pub concede_other_permille: u64,
    /// The game's number in its set; [`DeckKind::Real`] rotates the decks by
    /// it, and nothing else reads it.
    pub game: u64,
}

/// An answer given to both engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Input {
    /// The option with this index of the pending decision.
    Choose(u32),
    /// The player of the pending decision concedes (CR 104.3a).
    Concede,
    /// A player who is not deciding concedes (CR 104.3a: at any time).
    ConcedeSeat(u8),
}

/// What was found to differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DivergenceKind {
    /// One engine refused the setup, or both did for different reasons.
    Setup,
    /// The pending decisions differ, or an engine refused an input.
    Decision,
    /// The states differ ([`PublicSummary`]).
    Summary,
    /// The results or the eliminations differ.
    Ending,
    /// An engine broke one of its own invariants.
    Invariant,
    /// An engine, or the harness, panicked.
    Panic,
}

/// Who runs while the harness calls into an engine: a panic is that one's
/// (Q49). Reading an engine's decision, state or ending counts as that engine,
/// and so does the AI, which decides on the old engine's view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Owner {
    KilnEngine,
    MettleCore,
    MettleParity,
}

impl Owner {
    /// The crate's name.
    pub fn name(self) -> &'static str {
        match self {
            Owner::KilnEngine => "kiln-engine",
            Owner::MettleCore => "mettle-core",
            Owner::MettleParity => "mettle-parity",
        }
    }
}

/// Whether a label is an activated ability's ("Activate <name> ability <n>"),
/// not a mana ability's ("Activate <name> for <mana>").
fn is_ability_label(label: &str) -> bool {
    label.rsplit_once(' ').is_some_and(|(head, n)| {
        !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && head.ends_with(" ability")
    })
}

/// The `old` and `new` texts of a panic: `panic in {owner}: {message}` on the
/// side that panicked and `no panic` on the other; a panic in the harness
/// itself is neither engine's, so both sides tell it.
pub fn panic_texts(owner: Owner, message: &str) -> (String, String) {
    let panic = format!("panic in {}: {message}", owner.name());
    match owner {
        Owner::KilnEngine => (panic, "no panic".to_owned()),
        Owner::MettleCore => ("no panic".to_owned(), panic),
        Owner::MettleParity => (panic.clone(), panic),
    }
}

/// Runs `f` as `owner`, then hands the harness back to mettle-parity.
fn calling<T>(at: &Cell<Owner>, owner: Owner, f: impl FnOnce() -> T) -> T {
    at.set(owner);
    let out = f();
    at.set(Owner::MettleParity);
    out
}

/// The first difference in a game: where (`decision` inputs applied, the old
/// engine's turn and step), what each engine showed (for a state or an
/// ending, the first place they differ), both states and last events at that
/// point, the known difference that explains it, and what led to it: the
/// last input and both engines' pending decisions (plan E3a, decided 16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Divergence {
    pub kind: DivergenceKind,
    pub decision: u64,
    pub turn: u32,
    pub step: String,
    pub old: String,
    pub new: String,
    pub old_summary: Option<PublicSummary>,
    pub new_summary: Option<PublicSummary>,
    pub old_events: Vec<String>,
    pub new_events: Vec<String>,
    pub explained: Option<&'static str>,
    /// The last input given to both engines; `None` before the first.
    pub last_input: Option<Input>,
    /// The old engine's decision that `last_input` answered or conceded at.
    pub previous: Option<DecisionSnapshot>,
    /// The old engine's state at `previous`, before `last_input` (equal to
    /// mettle-core's then): what a concession took away.
    pub previous_summary: Option<PublicSummary>,
    /// Each engine's pending decision at the divergence; `None` when it has
    /// none or its game could not be read.
    pub old_decision: Option<DecisionSnapshot>,
    pub new_decision: Option<DecisionSnapshot>,
    /// The number of mettle-core's blocking creatures that block no creature
    /// (`blocking(b)` is `None`, CR 509.1g, 510.1d) and that strike first
    /// (first or double strike, CR 702.7b, 702.4b); 0 when there is no
    /// mettle-core game or no combat. KD-7 reads it.
    pub new_unpaired_first_strikers: u32,
    /// Whether mettle-core's combat has had a creature declared as an
    /// attacker (CR 508.8: not whether one still attacks); false when there
    /// is no mettle-core game or no combat. KD-5 reads it.
    pub new_declared_attackers: bool,
    /// When `last_input` is a concession: the defending player mettle-core
    /// would have asked next about a block after the conceding one, read
    /// just before the concession (`Game::defenders_after`, CR 802.4);
    /// `None` when there was none, or for any other input. KD-6 reads it
    /// (plan E4b, decided 20).
    pub new_next_defender: Option<u8>,
    /// How many spell copies that mettle-core made with the kicker paid (CR
    /// 707.10, 702.33d) resolved since the last decision both engines
    /// agreed on, read from its log and the stack then ([`kicked_copies`]).
    /// Zero when there is no mettle-core game. KD-12 reads it (plan E4d,
    /// decided 15).
    pub new_kicked_copies_resolved: u32,
    /// The names of the cards (old DefIds read through the card sets) of
    /// the `Triggered` events among the old engine's last events whose
    /// source also left the battlefield in them (a `ZoneChange` of that
    /// object from there): what a trigger of an object that is gone is
    /// tied to. Sorted, once each; empty when there is no old game. KD-14
    /// reads it (plan E4d, final review).
    pub old_trigger_leavers: Vec<String>,
    /// The controller of a Test Sentinel's triggered ability on top of
    /// mettle-core's stack, its source no longer on the battlefield, at the
    /// last decision both engines agreed on: it was about to resolve or
    /// resolving (CR 608.2h, 113.7a); with the source's last known power, 0
    /// if it was negative (CR 107.1b); `None` also when the ability has no
    /// last known information of its source. KD-18 reads it.
    pub new_departed_sentinel: Option<(u8, u32)>,
    /// The places in mettle-core's battlefield of the permanents that phased
    /// in since the last decision both engines agreed on, had been dealt
    /// damage in the turn they phased out, and were phased out at a cleanup
    /// step, which removed it (CR 514.2). KD-19 reads it.
    pub new_cleanup_phased: Vec<usize>,
    /// The places in mettle-core's battlefield of the permanents that phased
    /// in since the last decision both engines agreed on: they did not enter
    /// (CR 702.26d). KD-11 and KD-15 to KD-17 read it.
    pub new_phased_in: Vec<usize>,
    /// The permanents that phased out since the last decision both engines
    /// agreed on and are still phased out, as (name, owner, controller): they
    /// did not leave the battlefield (CR 702.26b, 702.26d). KD-14 reads it.
    pub new_phased_out: Vec<(String, u8, u8)>,
    /// Mettle-core's phased-out attachments whose host is phased out too and
    /// has another controller, as (name, owner, controller): they phase in
    /// only with it (CR 702.26g). KD-20 reads it.
    pub new_held_attachments: Vec<(String, u8, u8)>,
    /// The seats whose Test Shelter has resolved and whose next turn has not
    /// begun, read from mettle-core's log: their life can't change (CR
    /// 119.8). KD-21 reads it.
    pub new_life_locked: Vec<u8>,
    /// The attachments that phased in with their host since the last
    /// decision both engines agreed on and have another controller than it
    /// (CR 702.26g), as (place of the attachment, place of the host) in
    /// mettle-core's battlefield. KD-22 reads it.
    pub new_rejoined: Vec<(usize, usize)>,
    /// The name, owner and controller of a permanent that is phased out
    /// while its cumulative upkeep trigger is on top of mettle-core's stack,
    /// at the last decision both engines agreed on (CR 702.24a, 702.26b).
    /// KD-23 reads it.
    pub new_phased_upkeep: Option<(String, u8, u8)>,
    /// The card name and controller of a cumulative upkeep trigger on top of
    /// mettle-core's stack at the last decision both engines agreed on, whose
    /// permanent had left the battlefield by then. KD-23 reads it.
    pub new_departed_upkeep: Option<(String, u8)>,
    /// The card name and controller of a triggered ability of a
    /// [`TAPPED_TRIGGERS`] card on top of mettle-core's stack at the last
    /// decision both engines agreed on, whose source had left the battlefield
    /// by then (a phased-out one has not), and whether that source was tapped
    /// when it left: it was tapped at an earlier decision both engines agreed
    /// on, with that trigger on top of the stack, and mettle-core's log has
    /// no `Untapped` of it since (CR 608.2h). KD-29 reads it.
    pub new_departed_tapped: Option<(String, u8, bool)>,
    /// The players who, in mettle-core's state at the divergence, control a
    /// phased-out commander and no other (CR 702.26b, 903.3d). KD-25 reads
    /// it.
    pub new_phased_commander: Vec<u8>,
    /// For each option of the old engine's pending decision at the
    /// divergence, whether it casts a spell or activates an ability whose
    /// mana cost has a colored mana symbol (CR 107.4a, 107.4e, 107.4f; CR
    /// 202.2), read from the old engine's card pool: the card's mana cost, or
    /// the printed mana cost of the ability at that place among the card's
    /// printed abilities (a reduction lowers only its generic part, CR
    /// 601.2f). Empty unless that decision is priority. KD-26 reads it.
    pub old_colored_costs: Vec<bool>,
    /// When both engines' pending decisions at the divergence are `PayMana`:
    /// the steps the old engine would offer if the player chose to pay by
    /// hand (the option after the plans, CR 601.2h), read from a copy of its
    /// game; empty otherwise, or when the copy asks something else. KD-26
    /// reads it.
    pub old_manual_steps: Vec<StepSnapshot>,
    /// The same of mettle-core, read from a fork of its game.
    pub new_manual_steps: Vec<StepSnapshot>,
    /// When mettle-core's pending decision at the divergence is priority: the
    /// places in its battlefield of the permanents of
    /// [`OPPONENT_LAND_COLOR_SOURCES`] whose first mana ability it offers and
    /// that add no mana, as no opponent's land could produce a color (CR
    /// 106.7): a fork of its game that activates one gives the same player
    /// priority again with the same mana pool (CR 117.3c). KD-26 reads it.
    pub new_dry_readers: Vec<usize>,
    /// For each seat, the number of mettle-core's phased-out permanents it
    /// controls whose card (by name, in the old engine's card pool, its
    /// tokens included) is a creature by its printed type line (CR
    /// 702.26b). KD-27 reads it.
    pub new_phased_creatures: Vec<u32>,
    /// For each seat, the numbers of mettle-core's permanents it controls
    /// whose card (as for [`Divergence::new_phased_creatures`]) is an
    /// artifact by its printed type line: phased in, and phased out (CR
    /// 702.26b). KD-27 reads it.
    pub new_artifact_counts: Vec<(u32, u32)>,
    /// When the old engine's pending decision at the divergence is priority
    /// and offers the mana abilities of one [`ARTIFACT_COUNT_MOXES`]
    /// permanent: for each option, whether its mana cost only that
    /// permanent can pay, read as [`Divergence::old_land_bound`] reads it for
    /// a land. Empty otherwise. KD-27 reads it.
    pub old_mox_bound: Vec<bool>,
    /// The lands the old engine put onto the battlefield since the last
    /// decision both engines agreed on by their own "instead" as they would
    /// enter (CR 614.1c), its 2 life paid: its log has the land's `Replaced`
    /// by an ability that pays 2 life to enter, then a `LifeLost` of 2 by its
    /// controller, then the land's move to the battlefield. Each is the
    /// land's place in the old engine's battlefield, with whether the item on
    /// top of the stack at that decision, the one resolving, puts a card onto
    /// the battlefield tapped by its card IR (CR 110.5b), read in the old
    /// pool by name: a spell's spell ability, or its ability at that place
    /// among the card's printed abilities. KD-30 reads it.
    pub old_paid_entries: Vec<(usize, bool)>,
    /// When [`Divergence::old_paid_entries`] holds one land and the old
    /// engine's pending decision at the divergence is priority: for each
    /// option, whether it casts a spell or activates an ability whose mana
    /// cost that player can pay only with that land, read from a copy of the
    /// old game that takes it, until it asks to pay mana (CR 601.2g, 601.2h,
    /// 602.2b) ([`Walk::needs_land`]). Each way to pay a cost or a hybrid or
    /// Phyrexian symbol (CR 118.9, 107.4e, 107.4f) is tried, and each must
    /// need the land; each other decision of that player is answered with
    /// its first option, the least to pay (the lowest X, no kicker). Asked
    /// to pay mana, it offers at least one plan and fewer than its most
    /// (`MAX_PLANS`, so the list is whole), and every plan activates the
    /// land and each other untapped permanent of the land's card that the
    /// player controls (the old engine's plans take those as one source, in
    /// order: one that taps some of them could tap the land's twin in its
    /// place). With the list at its most, paying by hand instead: no way of
    /// taking the steps the old engine offers, the land's left out, pays
    /// the cost ([`pays_without`]; seen in the E4h real-card gate, plan E4h
    /// Task 9). Empty otherwise. KD-30 reads it.
    pub old_land_bound: Vec<bool>,
    /// The objects, as (card name, owner), that the old engine's log shows
    /// sacrificed more times than mettle-core's: a `Sacrificed` of an
    /// object, then its move from the battlefield, named by the card that
    /// move names (CR 701.21a). Sorted, once for each sacrifice more; empty
    /// when either game is missing. KD-32 reads it.
    pub old_only_sacrificed: Vec<(String, u8)>,
    /// The dies triggers that only one engine's log holds, each with what
    /// the logs show made it ([`trigger_extras`]). KD-14 and KD-24 read it.
    pub trigger_extras: Vec<TriggerExtra>,
}

/// A dies trigger (CR 700.4) that one engine logged and the other did not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TriggerExtra {
    /// Whether it is the old engine's.
    pub old_only: bool,
    /// The card name of the triggered ability.
    pub watcher: String,
    /// Who controls it.
    pub controller: u8,
    /// `None` when the logs show none of these.
    pub cause: Option<TriggerCause>,
}

/// Why the engines differ on a dies trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TriggerCause {
    /// mettle-core only: what died is an enchantment card that was a
    /// creature (CR 603.10a).
    Animated,
    /// mettle-core only: the trigger's source is a copy that left in the
    /// same simultaneous batch, before what died (CR 603.10a, 707.2).
    Copy,
    /// The old engine only: what died was a creature, and its trigger is of
    /// the printed card (CR 603.10a). It is a difference only under Test
    /// Humbler, which takes the abilities away.
    Printed,
}

/// One game's outcome. `seed`, `decks` and `inputs` replay it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameReport {
    pub seed: u64,
    pub decks: Vec<Vec<String>>,
    /// Each seat's commanders, as both games were set up with them; empty for
    /// decks without commanders. Not in the report's bytes.
    #[serde(skip)]
    pub commanders: Vec<Vec<String>>,
    pub inputs: Vec<Input>,
    pub decisions: u64,
    pub turns: u32,
    pub tags: BTreeMap<String, u64>,
    /// Activated (non-mana) abilities activated: a Priority answer whose
    /// option is "Activate <name> ability <n>". Mana abilities, labelled
    /// "Tap ..." or "Activate <name> for ...", are not counted.
    /// Not in the report's bytes; the e3b-smoke test reads it.
    #[serde(skip)]
    pub activations: u64,
    /// Ability items that left the stack between two decisions, one at a time.
    /// Not in the report's bytes either.
    #[serde(skip)]
    pub ability_resolutions: u64,
    /// Attackers declared: a DeclareAttacker answer other than "doesn't
    /// attack". Not in the report's bytes; the e4a-smoke test reads it.
    #[serde(skip)]
    pub attackers_declared: u64,
    /// Blocks declared: a DeclareBlocker answer other than "doesn't block".
    /// Not in the report's bytes either.
    #[serde(skip)]
    pub blocks_declared: u64,
    /// Triggered abilities put on the stack (CR 603.3), delayed ones included
    /// (CR 603.7): the rise in the number of triggered items between two
    /// decisions, so one that joined and left between them is not counted.
    /// Not in the report's bytes; the e4b-smoke test reads it.
    #[serde(skip)]
    pub triggers_stacked: u64,
    /// Permanents that entered the battlefield tapped (CR 614.1d, CR 614.12),
    /// as mettle-core's log and state show them at the next decision: one
    /// that entered (a zone change to the battlefield, or a token created)
    /// and is tapped then with no `Tapped` or `Untapped` event since, as
    /// entering tapped logs none (plan E4c, M4). Not in the report's bytes;
    /// the e4c-smoke test reads it.
    #[serde(skip)]
    pub entered_tapped: u64,
    /// Events replaced by a replacement effect that runs an effect instead
    /// (CR 614.6): the `Replaced` events in mettle-core's log. Not in the
    /// report's bytes either.
    #[serde(skip)]
    pub replaced: u64,
    /// Attachments (`Attached`, CR 303.4, 301.5) in mettle-core's log. Not in
    /// the report's bytes; the e4d-smoke test reads it.
    #[serde(skip)]
    pub attached: u64,
    /// Copies (`CopyCreated`, and `TokenCreated` of the Copy token; CR 707.10,
    /// 707.2) in mettle-core's log. Not in the report's bytes either.
    #[serde(skip)]
    pub copies: u64,
    /// Permanents that phased out (`PhasedOut`, CR 702.26) in mettle-core's
    /// log. Not in the report's bytes; the E4e smoke test is to read it, and
    /// the four counts below.
    #[serde(skip)]
    pub phased: u64,
    /// Copies of cards (CR 707.12): the `CopyCreated` events in mettle-core's
    /// log whose original is not on the stack, as a copied spell is
    /// (CR 707.10). Not in the report's bytes either.
    #[serde(skip)]
    pub card_copies: u64,
    /// What to copy chosen as a permanent entered (`ChooseCard { Copy }`,
    /// CR 707.5). Not in the report's bytes either.
    #[serde(skip)]
    pub copy_choices: u64,
    /// Cards chosen in a search by a player other than the searcher
    /// (CR 723.5): a `ChooseCard { Search }` whose cards are in another
    /// seat's library. Not in the report's bytes either.
    #[serde(skip)]
    pub controlled_searches: u64,
    /// Test Sentinel's triggered ability triggering (CR 603.2) in
    /// mettle-core's log. Not in the report's bytes either.
    #[serde(skip)]
    pub sentinel_triggers: u64,
    /// Casts from the command zone (CR 903.8), a reversed one not counted:
    /// the casts in mettle-core's commander table. Not in the report's bytes;
    /// the E4f smoke test is to read it, and the four counts below.
    #[serde(skip)]
    pub command_casts: u64,
    /// CR 903.9a offers answered. Not in the report's bytes either.
    #[serde(skip)]
    pub commander_offers: u64,
    /// CR 903.9b questions answered. Not in the report's bytes either.
    #[serde(skip)]
    pub commander_redirects: u64,
    /// Players who lost to commander damage (CR 903.10a). Not in the report's
    /// bytes either.
    #[serde(skip)]
    pub commander_damage_losses: u64,
    /// Shock land questions answered ([`is_shock_question`]); only the real
    /// card sets have such a land. Not in the report's bytes either.
    #[serde(skip)]
    pub shock_questions: u64,
    /// Abilities activated from a hand (CR 113.6b, 113.6m), mana abilities
    /// included: a chosen priority action, or step of paying by hand, that
    /// activates an ability of a card in a hand ([`activation`]). Not in the
    /// report's bytes; the E4g smoke test is to read it, and the three
    /// counts below.
    #[serde(skip)]
    pub hand_activations: u64,
    /// Actions taken from an opening hand (CR 103.6): `Begin the game with`
    /// options chosen. Not in the report's bytes either.
    #[serde(skip)]
    pub opening_hand_actions: u64,
    /// Restricted mana added (CR 106.6): the chosen activations
    /// ([`activation`]) of a mana ability whose mana can be spent only on
    /// some spells. Not in the report's bytes either.
    #[serde(skip)]
    pub restricted_mana: u64,
    /// Abilities that triggered as their permanent became tapped (CR
    /// 603.2e): the `Triggered` events in mettle-core's log whose ability
    /// has such a trigger in its card's IR ([`printed_ir`]). Not in the
    /// report's bytes either.
    #[serde(skip)]
    pub tapped_triggers: u64,
    /// Attack triggers (CR 508.3a, 603.2): the `Triggered` events in
    /// mettle-core's log whose ability triggers on attacking in its card's IR
    /// ([`printed_ir`]); each is put on the stack next (CR 603.3), as it has
    /// no target. Not in the report's bytes; the E4h smoke test is to read
    /// it, and the seven counts below.
    #[serde(skip)]
    pub attack_triggers: u64,
    /// Tokens put onto the battlefield attacking (CR 508.4): the
    /// `EnteredAttacking` events in mettle-core's log. Not in the report's
    /// bytes either.
    #[serde(skip)]
    pub entered_attacking: u64,
    /// Additional combat phases (CR 500.8): the beginning of combat steps
    /// in mettle-core's log that begin right after an end of combat step.
    /// Not in the report's bytes either.
    #[serde(skip)]
    pub extra_combats: u64,
    /// Cards cast from a graveyard (CR 601.2a, 601.3): chosen priority
    /// actions that cast a card in a graveyard. Not in the report's bytes
    /// either.
    #[serde(skip)]
    pub graveyard_casts: u64,
    /// Permanents flickered (CR 400.7): in mettle-core's log, a zone change
    /// from exile to the battlefield of an object that came to exile from
    /// the battlefield, with no `Resolved` between them, so in one
    /// resolution. A token, which stays in exile (CR 111.8), is not counted.
    /// Not in the report's bytes either.
    #[serde(skip)]
    pub flickered: u64,
    /// `TapOrUntap` questions answered (CR 608.2d, 701.26a). Not in the
    /// report's bytes either.
    #[serde(skip)]
    pub tap_or_untap: u64,
    /// Modes chosen for a modal triggered ability (`ChooseMode` under CR
    /// 700.2b). Not in the report's bytes either.
    #[serde(skip)]
    pub trigger_modes: u64,
    /// Triggers on a player's second card drawn each turn (CR 121.2): the
    /// `Triggered` events in mettle-core's log whose ability has such a
    /// trigger in its card's IR ([`printed_ir`]). Not in the report's bytes
    /// either.
    #[serde(skip)]
    pub second_draw_triggers: u64,
    pub end: Option<EndSnapshot>,
    pub divergence: Option<Divergence>,
}

/// Plays one game in both engines. Inputs come from `script` while it lasts
/// (no AI or concession stream is drawn for them), then from each seat's
/// random AI on the old engine's view, after the old harness's concession draw
/// (F1); a decision with one option is answered 0 without asking (F1). A
/// panic is a [`DivergenceKind::Panic`] that names who panicked ([`Owner`]).
pub fn run_game(cards: &CardSets, spec: &GameSpec, script: &[Input]) -> GameReport {
    let decks: Vec<Vec<u32>> = (0..spec.players)
        .map(|seat| match spec.deck {
            DeckKind::Lands => land_deck(spec.seed, seat, spec.deck_size),
            DeckKind::Spells { land_permille } => {
                spell_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E3 { land_permille } => {
                e3_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E3b { land_permille } => {
                e3b_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E3bRod { land_permille } => {
                e3b_rod_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4a { land_permille } => {
                e4a_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4b { land_permille } => {
                e4b_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4c { land_permille } => {
                e4c_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4d { land_permille } => {
                e4d_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4e { land_permille } => {
                e4e_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4f { land_permille } => {
                e4f_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4g { land_permille } => {
                e4g_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::E4h { land_permille } => {
                e4h_deck(spec.seed, seat, spec.deck_size, land_permille)
            }
            DeckKind::Real => real_deck(cards, spec, seat).cards.clone(),
        })
        .collect();
    run_game_with_decks(cards, spec, &decks, script)
}

/// The deck seat `seat` plays in a [`DeckKind::Real`] game.
///
/// # Panics
/// When `cards` has no decks: a game of empty decks would pass for a
/// comparison of nothing.
fn real_deck<'a>(cards: &'a CardSets, spec: &GameSpec, seat: usize) -> &'a RealDeck {
    let len = cards.decks.len() as u64;
    assert!(len > 0, "DeckKind::Real needs the real card sets");
    let i = (seat as u64 % len + spec.game % len) % len;
    &cards.decks[usize::try_from(i).unwrap_or_default()]
}

/// [`run_game`] with these decks (new DefIds, one per seat) in place of the
/// generated ones `spec.deck` names: for the tests that reproduce a known
/// difference in a game whose decks they choose.
#[doc(hidden)]
pub fn run_game_with_decks(
    cards: &CardSets,
    spec: &GameSpec,
    decks: &[Vec<u32>],
    script: &[Input],
) -> GameReport {
    let mut report = GameReport {
        seed: spec.seed,
        decks: decks
            .iter()
            .map(|d| d.iter().map(|i| card_name(cards, *i)).collect())
            .collect(),
        commanders: Vec::new(),
        inputs: Vec::new(),
        decisions: 0,
        turns: 0,
        tags: BTreeMap::new(),
        activations: 0,
        ability_resolutions: 0,
        attackers_declared: 0,
        blocks_declared: 0,
        triggers_stacked: 0,
        entered_tapped: 0,
        replaced: 0,
        attached: 0,
        copies: 0,
        phased: 0,
        card_copies: 0,
        copy_choices: 0,
        controlled_searches: 0,
        sentinel_triggers: 0,
        command_casts: 0,
        commander_offers: 0,
        commander_redirects: 0,
        commander_damage_losses: 0,
        shock_questions: 0,
        hand_activations: 0,
        opening_hand_actions: 0,
        restricted_mana: 0,
        tapped_triggers: 0,
        attack_triggers: 0,
        entered_attacking: 0,
        extra_combats: 0,
        graveyard_casts: 0,
        flickered: 0,
        tap_or_untap: 0,
        trigger_modes: 0,
        second_draw_triggers: 0,
        end: None,
        divergence: None,
    };
    let mut played = Played::default();
    let owner = Cell::new(Owner::MettleParity);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        lockstep(cards, spec, script, decks, &mut report, &mut played, &owner)
    }));
    let (old, new) = match &played.games {
        Some((o, n)) => (Some(o), Some(n)),
        None => (None, None),
    };
    report.turns = old.map_or(0, |g| g.turn().number);
    if let (Some(o), Some(n)) = (old, new) {
        // A game that panicked may be half-changed: read it under a guard.
        let counted = catch_unwind(AssertUnwindSafe(|| commander_counts(o, n)));
        (report.command_casts, report.commander_damage_losses) = counted.unwrap_or_default();
    }
    report.divergence = match outcome {
        Ok(d) => d,
        Err(payload) => {
            let (a, b) = panic_texts(owner.get(), &panic_message(payload.as_ref()));
            let decision = report.decisions;
            // A game that panicked may be half-changed: read it under a guard too.
            let d = catch_unwind(AssertUnwindSafe(|| {
                diverge(
                    DivergenceKind::Panic,
                    decision,
                    old,
                    new,
                    a.clone(),
                    b.clone(),
                    &owner,
                )
            }));
            Some(d.unwrap_or_else(|_| {
                diverge(DivergenceKind::Panic, decision, None, None, a, b, &owner)
            }))
        }
    };
    // What led to it, then what explains it: one place for every kind,
    // a panic in the middle of an input included.
    if let Some(d) = report.divergence.as_mut() {
        d.last_input = report.inputs.last().copied();
        d.previous = played.previous;
        d.previous_summary = played.previous_summary;
        d.new_next_defender = played.next_defender;
        d.new_kicked_copies_resolved = new.map_or(0, |g| {
            let resolved = g
                .events()
                .get(played.logged..)
                .unwrap_or_default()
                .iter()
                .filter(|e| {
                    matches!(e, mettle_core::Event::Resolved { object, .. }
                        if played.kicked_copies.contains(object))
                })
                .count();
            u32::try_from(resolved).unwrap_or(u32::MAX)
        });
        d.old_trigger_leavers = old.map(|g| trigger_leavers(g, cards)).unwrap_or_default();
        d.old_colored_costs = old.map(colored_costs).unwrap_or_default();
        d.old_paid_entries = old
            .map(|g| paid_entries(g, played.old_logged, d.previous_summary.as_ref()))
            .unwrap_or_default();
        d.old_land_bound = match (old, &d.old_paid_entries[..]) {
            // A copy of a game that panicked may panic too: under a guard.
            (Some(g), [(at, _)]) => {
                catch_unwind(AssertUnwindSafe(|| land_bound(g, *at))).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        d.new_departed_sentinel = played.departed_sentinel;
        if let Some(g) = new {
            d.new_cleanup_phased = cleanup_phased(g, played.logged);
            d.new_held_attachments = held_attachments(g);
            let moved = phased_since(g, played.logged);
            (d.new_phased_in, d.new_phased_out) =
                phasing(g, &moved, &played.battlefield, d.previous_summary.as_ref());
            d.new_life_locked = life_locked(g);
            d.new_phased_commander = phased_commanders(g);
            d.new_rejoined = rejoined(g, &moved.0);
        }
        d.new_phased_upkeep = played.phased_upkeep.take();
        d.new_departed_upkeep = played.departed_upkeep.take();
        d.new_departed_tapped = played.departed_tapped.take();
        if let (Some(o), Some(n)) = (old, new) {
            d.trigger_extras = trigger_extras(o, n, cards);
            // A copy of a game that panicked may panic too: under a guard.
            (d.old_manual_steps, d.new_manual_steps) =
                catch_unwind(AssertUnwindSafe(|| manual_steps(o, n))).unwrap_or_default();
            d.new_dry_readers =
                catch_unwind(AssertUnwindSafe(|| dry_readers(n))).unwrap_or_default();
            d.new_phased_creatures = phased_creatures(o, n);
            d.new_artifact_counts = artifact_counts(o, n);
            d.old_mox_bound = catch_unwind(AssertUnwindSafe(|| mox_bound(o))).unwrap_or_default();
            d.old_only_sacrificed = old_only_sacrificed(o, n);
        }
        d.explained = explain(d);
    }
    report
}

/// [`GameReport::command_casts`] and
/// [`GameReport::commander_damage_losses`] of the games as they stopped: at
/// their end, at the decision cap or at a divergence.
fn commander_counts(old: &kiln_engine::Game, new: &mettle_core::Game) -> (u64, u64) {
    let commanders = new.state().commanders().list();
    let casts = commanders.iter().map(|c| u64::from(c.casts())).sum();
    let losses = old_eliminations(old.events())
        .iter()
        .filter(|e| e.reason == "CommanderDamage")
        .count() as u64;
    (casts, losses)
}

/// [`Divergence::old_trigger_leavers`] of the old game `g`.
fn trigger_leavers(g: &kiln_engine::Game, cards: &CardSets) -> Vec<String> {
    use kiln_engine::{Event, ZoneId};
    let events = g.events();
    let events = &events[events.len().saturating_sub(LAST_EVENTS)..];
    let mut names: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            Event::Triggered { source, def, .. }
                if events.iter().any(|z| {
                    matches!(z, Event::ZoneChange { from: ZoneId::Battlefield, old, .. }
                        if old == source)
                }) =>
            {
                Some(cards.old.get(*def).name.clone())
            }
            _ => None,
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// [`Divergence::new_departed_sentinel`] of the game `new` now.
fn departed_sentinel(new: &mettle_core::Game) -> Option<(u8, u32)> {
    let s = new.state();
    let top = s.stack().last()?;
    let mettle_core::StackItemKind::Triggered { ability } = top.kind() else {
        return None;
    };
    if new.pool().card_name(ability.card) != SENTINEL
        || s.zone_of(top.object()) == Some(mettle_core::ZoneId::Battlefield)
    {
        return None;
    }
    let power = u32::try_from(top.source_lki_power()?.max(0)).ok()?;
    Some((top.controller().0, power))
}

/// The cumulative upkeep trigger on top of `new`'s stack, if one is: its
/// source and the card's name, which is in [`CUMULATIVE_UPKEEP`], and its
/// controller.
fn upkeep_on_top(new: &mettle_core::Game) -> Option<(mettle_core::ObjectId, &str, u8)> {
    let top = new.state().stack().last()?;
    let mettle_core::StackItemKind::Triggered { ability } = top.kind() else {
        return None;
    };
    let name = new.pool().card_name(ability.card);
    // Its other triggered abilities are not its upkeep's (Mystic Remora).
    (CUMULATIVE_UPKEEP.contains(&name)
        && matches!(ability.slot, mettle_core::AbilitySlot::Keyword(_)))
    .then(|| (top.object(), name, top.controller().0))
}

/// [`Divergence::new_phased_upkeep`] of the game `new` now.
fn phased_upkeep(new: &mettle_core::Game) -> Option<(String, u8, u8)> {
    let (id, name, _) = upkeep_on_top(new)?;
    if !phased_out(new, id) {
        return None;
    }
    let o = new.state().object(id)?;
    Some((name.to_owned(), o.owner().0, o.controller().0))
}

/// [`Divergence::new_departed_upkeep`] of the game `new` now.
fn departed_upkeep(new: &mettle_core::Game) -> Option<(String, u8)> {
    let (id, name, controller) = upkeep_on_top(new)?;
    (new.state().zone_of(id) != Some(mettle_core::ZoneId::Battlefield))
        .then(|| (name.to_owned(), controller))
}

/// [`Divergence::new_departed_tapped`] of the game `new` now, whose log
/// has `logged` events. `seen` is the source of such a trigger last seen on
/// top of the stack with its source on the battlefield: the source, whether
/// it was tapped, and the length of the log then. This updates it.
fn departed_tapped(
    new: &mettle_core::Game,
    logged: usize,
    seen: &mut Option<(mettle_core::ObjectId, bool, usize)>,
) -> Option<(String, u8, bool)> {
    let top = new.state().stack().last()?;
    let mettle_core::StackItemKind::Triggered { ability } = top.kind() else {
        return None;
    };
    let name = new.pool().card_name(ability.card);
    if !TAPPED_TRIGGERS.iter().any(|(n, _)| *n == name) {
        return None;
    }
    let source = top.object();
    if new.state().zone_of(source) == Some(mettle_core::ZoneId::Battlefield) {
        let tapped = new
            .state()
            .object(source)
            .is_some_and(mettle_core::GameObject::tapped);
        *seen = Some((source, tapped, logged));
        return None;
    }
    // Every untap logs `Untapped`, so a source tapped then and not untapped
    // since was tapped when it left.
    let untapped_since = |at: usize| {
        new.events()
            .get(at..)
            .unwrap_or_default()
            .iter()
            .any(|e| matches!(e, mettle_core::Event::Untapped { object } if *object == source))
    };
    let tapped =
        seen.is_some_and(|(object, tapped, at)| object == source && tapped && !untapped_since(at));
    Some((name.to_owned(), top.controller().0, tapped))
}

/// [`Divergence::old_paid_entries`] of the old game `g`: its log from
/// `from`, its length at the last decision both engines agreed on, and
/// `before`, its state then. A land's `Replaced` comes before that decision
/// (it asks the "if you do" there), so the log is read back from each move
/// as far as the land's own `Replaced`, or the move that made the land the
/// object it is.
fn paid_entries(
    g: &kiln_engine::Game,
    from: usize,
    before: Option<&PublicSummary>,
) -> Vec<(usize, bool)> {
    use kiln_engine::{Event, ZoneId};
    let events = g.events();
    let pool = g.card_pool();
    let tapped = before
        .and_then(|s| s.stack.last())
        .is_some_and(|top| puts_onto_battlefield_tapped(pool, top));
    // The land as it was before the move, and its controller now.
    let paid = |at: usize, land: mettle_types::ObjectId, controller: PlayerId| {
        let mut lost = false;
        for e in events[..at].iter().rev() {
            match e {
                Event::LifeLost { player, amount: 2 } if *player == controller => lost = true,
                Event::Replaced { source, def, .. } if *source == land => {
                    return lost && pays_two_life_to_enter(pool.get(*def));
                }
                Event::ZoneChange { new, .. } if *new == land => return false,
                _ => {}
            }
        }
        false
    };
    events
        .iter()
        .enumerate()
        .skip(from)
        .filter_map(|(at, e)| match e {
            Event::ZoneChange {
                to: ZoneId::Battlefield,
                old,
                new,
                ..
            } if g.object(*new).is_some_and(|o| paid(at, *old, o.controller)) => {
                let place = crate::snapshot::old_ref(g, *new);
                (place.zone == "Battlefield").then_some((place.index, tapped))
            }
            _ => None,
        })
        .collect()
}

/// [`Divergence::old_mox_bound`] of the old game `g`.
fn mox_bound(g: &kiln_engine::Game) -> Vec<bool> {
    use kiln_engine::{Action, DecisionKind, ZoneId};
    let Some(DecisionKind::Priority { actions }) = g.pending().map(|d| &d.kind) else {
        return Vec::new();
    };
    let mut moxes: Vec<mettle_types::ObjectId> = actions
        .iter()
        .filter_map(|a| match a {
            Action::ActivateMana { source, .. } => Some(*source),
            _ => None,
        })
        .filter(|id| {
            g.object(*id).is_some_and(|o| {
                let name = g.card_pool().get(o.def).name.as_str();
                ARTIFACT_COUNT_MOXES.iter().any(|(n, _)| *n == name)
            })
        })
        .collect();
    moxes.dedup();
    let [mox] = moxes[..] else {
        return Vec::new();
    };
    match g
        .objects_in(ZoneId::Battlefield)
        .iter()
        .position(|id| *id == mox)
    {
        Some(at) => land_bound(g, at),
        None => Vec::new(),
    }
}

/// [`Divergence::old_land_bound`] of the old game `g`, the land at `at` in
/// its battlefield (or, for [`Divergence::old_mox_bound`], the permanent
/// there).
fn land_bound(g: &kiln_engine::Game, at: usize) -> Vec<bool> {
    use kiln_engine::{Action, DecisionKind, ZoneId};
    let Some(d) = g.pending() else {
        return Vec::new();
    };
    let DecisionKind::Priority { actions } = &d.kind else {
        return Vec::new();
    };
    let player = d.player;
    let battlefield = g.objects_in(ZoneId::Battlefield);
    let (Some(land), Some(def)) = (
        battlefield.get(at).copied(),
        battlefield
            .get(at)
            .and_then(|id| g.object(*id))
            .map(|o| o.def),
    ) else {
        return Vec::new();
    };
    // The land and each other untapped permanent of its card that the player
    // controls: the old engine's plans take such permanents as one group of
    // the same source, in order, so a plan that taps the land and not all of
    // them could tap another in its place.
    let group: Vec<_> = battlefield
        .iter()
        .copied()
        .filter(|id| {
            *id == land
                || g.object(*id)
                    .is_some_and(|o| o.def == def && o.controller == player && !o.tapped)
        })
        .collect();
    // What a copy that takes option `i` asks to pay, if it asks that player
    // before priority comes back.
    let bound = |i: usize| {
        let mut g = g.clone();
        let Ok(option) = u32::try_from(i) else {
            return false;
        };
        if g.apply_option(option).is_err() {
            return false;
        }
        let mut budget = PAYS_WITHOUT_BUDGET;
        let walk = Walk {
            player,
            land,
            group: &group,
        };
        walk.needs_land(&g, 16, &mut BTreeMap::new(), &mut budget)
    };
    actions
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let acts = match a {
                Action::Cast(_) | Action::Activate { .. } => true,
                Action::ActivateMana { source, .. } => *source != land,
                Action::Pass | Action::PlayLand(_) => false,
            };
            acts && bound(i)
        })
        .collect()
}

/// What [`land_bound`] asks of a copy of the old game: whether `player`
/// can pay what it is asked only with `land` (and `group`, the land with its
/// untapped twins).
struct Walk<'a> {
    player: PlayerId,
    land: mettle_types::ObjectId,
    group: &'a [mettle_types::ObjectId],
}

impl Walk<'_> {
    /// Whether every way of answering the old game `g`'s decisions of the
    /// player, up to `steps` of them, until it asks to pay mana, leads to a
    /// payment that needs the land. A choice of cost or of how to pay a
    /// hybrid or Phyrexian symbol (CR 118.9, 107.4e, 107.4f) is tried each
    /// way, as another way may cost less of the land's mana (2 life, the
    /// other color); any other decision is answered with its first option,
    /// the least to pay (the lowest X, no kicker). Priority back without a
    /// payment, another player's decision, or `budget` (shared with
    /// [`pays_without`], as `seen` is) run out: not the land's.
    fn needs_land(
        &self,
        g: &kiln_engine::Game,
        steps: u32,
        seen: &mut BTreeMap<u64, Option<bool>>,
        budget: &mut u32,
    ) -> bool {
        use kiln_engine::DecisionKind;
        if steps == 0 || *budget == 0 {
            return false;
        }
        *budget -= 1;
        let Some(p) = g.pending().filter(|p| p.player == self.player) else {
            return false;
        };
        // The copy that answers `option`, and what it asks next.
        let mut then = |option: usize, seen: &mut BTreeMap<u64, Option<bool>>| {
            let mut g = g.clone();
            u32::try_from(option)
                .ok()
                .is_some_and(|o| g.apply_option(o).is_ok())
                && self.needs_land(&g, steps - 1, seen, budget)
        };
        match &p.kind {
            DecisionKind::PayMana { plans, .. } if plans.len() >= kiln_engine::mana::MAX_PLANS => {
                // The list is not whole: pay by hand (the option after the
                // plans) and search the steps.
                let mut g = g.clone();
                let Ok(by_hand) = u32::try_from(plans.len()) else {
                    return false;
                };
                if g.apply_option(by_hand).is_err() {
                    return false;
                }
                pays_without(&g, self.player, self.land, seen, budget) == Some(false)
            }
            DecisionKind::PayMana { plans, .. } => {
                !plans.is_empty()
                    && plans.iter().all(|p| {
                        self.group
                            .iter()
                            .all(|x| p.activations.iter().any(|(s, ..)| s == x))
                    })
            }
            DecisionKind::Priority { .. } => false,
            DecisionKind::ChooseCost { options, .. } => {
                !options.is_empty() && (0..options.len()).all(|o| then(o, seen))
            }
            DecisionKind::ChooseSymbolPay { options, .. } => {
                !options.is_empty() && (0..options.len()).all(|o| then(o, seen))
            }
            _ => then(0, seen),
        }
    }
}

/// The most states [`pays_without`] looks at for one option.
const PAYS_WITHOUT_BUDGET: u32 = 2048;

/// Whether `player`, paying a cost by hand in the old game `g` (CR 601.2g,
/// 601.2h), can finish without activating `land`: `Some(true)` if some way
/// of taking the steps it offers does, `Some(false)` if none does, `None`
/// if the search met another decision or looked at more than `budget`
/// states. The old engine offers a step only if the cost stays payable
/// after it, so a payment without the land is offered step by step. The
/// search spends mana from the pool as soon as it can (spending one prefers
/// a symbol of its own type, the old `pay_one`, so no order of spending
/// pays less) and looks at each state once (`seen`, by the old state hash):
/// mana stays in the pool, so the order of the activations does not matter.
fn pays_without(
    g: &kiln_engine::Game,
    player: PlayerId,
    land: mettle_types::ObjectId,
    seen: &mut BTreeMap<u64, Option<bool>>,
    budget: &mut u32,
) -> Option<bool> {
    use kiln_engine::{DecisionKind, ManaStep};
    let key = g.state_hash();
    if let Some(known) = seen.get(&key) {
        return *known;
    }
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    let d = g.pending().filter(|d| d.player == player)?;
    let steps = match &d.kind {
        // Paid: the player gets priority again (CR 601.2i, 602.2b).
        DecisionKind::Priority { .. } => return Some(true),
        DecisionKind::ManaStep { steps, .. } => steps,
        _ => return None,
    };
    let found = if let Some(i) = steps.iter().position(|s| matches!(s, ManaStep::Spend(_))) {
        let mut g = g.clone();
        g.apply_option(u32::try_from(i).ok()?).ok()?;
        pays_without(&g, player, land, seen, budget)
    } else {
        let mut unknown = false;
        let mut paid = false;
        for (i, s) in steps.iter().enumerate() {
            let ManaStep::Activate { source, .. } = s else {
                continue;
            };
            if *source == land {
                continue;
            }
            let mut g = g.clone();
            g.apply_option(u32::try_from(i).ok()?).ok()?;
            match pays_without(&g, player, land, seen, budget) {
                Some(true) => {
                    paid = true;
                    break;
                }
                Some(false) => {}
                None => unknown = true,
            }
        }
        if paid {
            Some(true)
        } else {
            (!unknown).then_some(false)
        }
    };
    seen.insert(key, found);
    found
}

/// Whether the stack item `top` puts a card onto the battlefield tapped by
/// its card IR (CR 110.5b), read in the old pool by its name: a spell's
/// spell ability, or the ability at its place among the card's printed
/// abilities. Every `battlefield_tapped` in the IR is a destination.
fn puts_onto_battlefield_tapped(pool: &kiln_engine::CardPool, top: &StackSummary) -> bool {
    fn holds(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::String(s) => s == "battlefield_tapped",
            serde_json::Value::Array(xs) => xs.iter().any(holds),
            serde_json::Value::Object(m) => m.values().any(holds),
            _ => false,
        }
    }
    let Some(def) = pool.by_name(&top.name).map(|id| pool.get(id)) else {
        return false;
    };
    let ability = |a: &Ability| serde_json::to_value(a).is_ok_and(|v| holds(&v));
    match top.ability {
        Some(i) => def
            .printed_abilities()
            .get(usize::from(i))
            .is_some_and(ability),
        None => def
            .abilities
            .iter()
            .any(|a| matches!(a, Ability::Spell(_)) && ability(a)),
    }
}

/// [`Divergence::old_colored_costs`] of the old game `g`.
fn colored_costs(g: &kiln_engine::Game) -> Vec<bool> {
    use kiln_engine::{Action, DecisionKind};
    use mettle_types::{Colors, ManaCost};
    let Some(DecisionKind::Priority { actions }) = g.pending().map(|d| &d.kind) else {
        return Vec::new();
    };
    let def = |id| g.object(id).map(|o| g.card_pool().get(o.def));
    let colored = |cost: &ManaCost| cost.colors() != Colors::COLORLESS;
    let ability_colored = |a: &Ability| {
        let Ability::Activated(x) = a else {
            return false;
        };
        x.cost.iter().any(|part| {
            matches!(part, CostPart::Mana(m) if m.parse::<ManaCost>().is_ok_and(|m| colored(&m)))
        })
    };
    actions
        .iter()
        .map(|a| match *a {
            Action::Cast(id) => def(id)
                .and_then(|d| d.mana_cost.as_ref())
                .is_some_and(colored),
            Action::Activate { source, ability } => def(source)
                .and_then(|d| d.printed_abilities().get(usize::from(ability)))
                .is_some_and(ability_colored),
            _ => false,
        })
        .collect()
}

/// [`Divergence::old_manual_steps`] and [`Divergence::new_manual_steps`]:
/// when both games ask `PayMana`, the steps each offers once that player
/// chooses to pay by hand (the option after its plans), from copies of the
/// games; empty when either does not.
fn manual_steps(
    old: &kiln_engine::Game,
    new: &mettle_core::Game,
) -> (Vec<StepSnapshot>, Vec<StepSnapshot>) {
    let by_hand = |d: Option<DecisionSnapshot>| match d.map(|d| d.detail) {
        Some(DecisionDetail::PayMana { plans, .. }) => u32::try_from(plans.len()).ok(),
        _ => None,
    };
    let steps = |d: Option<DecisionSnapshot>| match d.map(|d| d.detail) {
        Some(DecisionDetail::ManaStep { steps, .. }) => steps,
        _ => Vec::new(),
    };
    let (Some(o), Some(n)) = (
        by_hand(DecisionSnapshot::of_old(old)),
        by_hand(DecisionSnapshot::of_new(new)),
    ) else {
        return (Vec::new(), Vec::new());
    };
    let mut old = old.clone();
    let mut new = new.fork();
    if old.apply_option(o).is_err() || new.apply_option(n).is_err() {
        return (Vec::new(), Vec::new());
    }
    (
        steps(DecisionSnapshot::of_old(&old)),
        steps(DecisionSnapshot::of_new(&new)),
    )
}

/// [`Divergence::new_phased_creatures`] of the games `old` and `new`: the
/// permanents that phased out in `new`'s log and are phased out now. A token
/// is looked up among the old pool's tokens, which its names do not list.
fn phased_creatures(old: &kiln_engine::Game, new: &mettle_core::Game) -> Vec<u32> {
    let pool = old.card_pool();
    let def_named = |name: &str| {
        pool.by_name(name).map(|c| pool.get(c)).or_else(|| {
            pool.iter()
                .find(|(_, d)| d.token && d.name == name)
                .map(|(_, d)| d)
        })
    };
    let ids: ObjectIds = new
        .events()
        .iter()
        .filter_map(|e| match e {
            mettle_core::Event::PhasedOut { object } => Some(*object),
            _ => None,
        })
        .collect();
    let mut counts = vec![0; new.state().player_count()];
    for id in ids.into_iter().filter(|id| phased_out(new, *id)) {
        let (Some(o), Some(def)) = (new.state().object(id), new.copiable_def(id)) else {
            continue;
        };
        let creature = def_named(new.pool().card_name(def))
            .is_some_and(|c| c.type_line.has_type(CardType::Creature));
        if let Some(n) = counts
            .get_mut(usize::from(o.controller().0))
            .filter(|_| creature)
        {
            *n += 1;
        }
    }
    counts
}

/// [`Divergence::old_only_sacrificed`] of the games `old` and `new`.
fn old_only_sacrificed(old: &kiln_engine::Game, new: &mettle_core::Game) -> Vec<(String, u8)> {
    let mut olds: Vec<(String, u8)> = Vec::new();
    let mut pending = Vec::new();
    for e in old.events() {
        match e {
            kiln_engine::Event::Sacrificed { object } => pending.push(*object),
            kiln_engine::Event::ZoneChange {
                def,
                owner,
                from: kiln_engine::ZoneId::Battlefield,
                old: id,
                ..
            } if pending.contains(id) => {
                pending.retain(|x| x != id);
                let name = old.card_pool().get(*def).name.clone();
                olds.push((name, owner.0));
            }
            _ => {}
        }
    }
    let mut pending = Vec::new();
    for e in new.events() {
        match e {
            mettle_core::Event::Sacrificed { object } => pending.push(*object),
            mettle_core::Event::ZoneChange {
                card,
                owner,
                from: mettle_core::ZoneId::Battlefield,
                old: id,
                ..
            } if pending.contains(id) => {
                pending.retain(|x| x != id);
                let name = new.pool().card_name(*card).to_owned();
                let owner = owner.0;
                if let Some(i) = olds.iter().position(|x| x.0 == name && x.1 == owner) {
                    olds.remove(i);
                }
            }
            _ => {}
        }
    }
    olds.sort();
    olds
}

/// [`Divergence::new_artifact_counts`] of the games `old` and `new`.
fn artifact_counts(old: &kiln_engine::Game, new: &mettle_core::Game) -> Vec<(u32, u32)> {
    let pool = old.card_pool();
    let def_named = |name: &str| {
        pool.by_name(name).map(|c| pool.get(c)).or_else(|| {
            pool.iter()
                .find(|(_, d)| d.token && d.name == name)
                .map(|(_, d)| d)
        })
    };
    let mut counts = vec![(0, 0); new.state().player_count()];
    let s = new.state();
    // The phased-out ones, from the log, as for `phased_creatures`.
    let phased: ObjectIds = new
        .events()
        .iter()
        .filter_map(|e| match e {
            mettle_core::Event::PhasedOut { object } => Some(*object),
            _ => None,
        })
        .filter(|id| phased_out(new, *id))
        .collect();
    let all = s
        .zone(mettle_core::ZoneId::Battlefield)
        .iter()
        .copied()
        .chain(phased.iter().copied());
    for id in all {
        let (Some(o), Some(def)) = (s.object(id), new.copiable_def(id)) else {
            continue;
        };
        let artifact = def_named(new.pool().card_name(def))
            .is_some_and(|c| c.type_line.has_type(CardType::Artifact));
        if let Some((phased_in, phased)) = counts
            .get_mut(usize::from(o.controller().0))
            .filter(|_| artifact)
        {
            if phased_out(new, id) {
                *phased += 1;
            } else {
                *phased_in += 1;
            }
        }
    }
    counts
}

/// [`Divergence::new_dry_readers`] of the game `new`.
fn dry_readers(new: &mettle_core::Game) -> Vec<usize> {
    let Some(d) = DecisionSnapshot::of_new(new) else {
        return Vec::new();
    };
    let DecisionDetail::Priority { actions } = &d.detail else {
        return Vec::new();
    };
    let pool = |g: &mettle_core::Game| {
        PublicSummary::of_new(g)
            .players
            .get(usize::from(d.player))
            .map(|p| p.mana_pool)
    };
    let before = pool(new);
    actions
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let ActionSnapshot::ActivateMana { source, ability: 0 } = a else {
                return None;
            };
            if source.zone != "Battlefield"
                || !OPPONENT_LAND_COLOR_SOURCES.contains(&source.name.as_str())
            {
                return None;
            }
            let mut g = new.fork();
            g.apply_option(u32::try_from(i).ok()?).ok()?;
            let after = DecisionSnapshot::of_new(&g)?;
            (after.tag == d.tag && after.player == d.player && pool(&g) == before)
                .then_some(source.index)
        })
        .collect()
}

/// [`Divergence::new_phased_commander`] of the game `new`.
fn phased_commanders(new: &mettle_core::Game) -> Vec<u8> {
    let s = new.state();
    let mut phased = BTreeSet::new();
    let mut controlled = BTreeSet::new();
    for id in s
        .commanders()
        .list()
        .iter()
        .filter_map(mettle_core::Commander::object)
    {
        if s.zone_of(id) != Some(mettle_core::ZoneId::Battlefield) {
            continue;
        }
        if let Some(o) = s.object(id) {
            let set = if phased_out(new, id) {
                &mut phased
            } else {
                &mut controlled
            };
            set.insert(o.controller().0);
        }
    }
    phased.difference(&controlled).copied().collect()
}

/// What each permanent of `new` that was ever attached is attached to now
/// (CR 701.3a): the log names them, and the state their host, since the log
/// does not show an attachment becoming unattached (CR 704.5m, 704.5n).
fn hosts(new: &mettle_core::Game) -> BTreeMap<mettle_core::ObjectId, mettle_core::ObjectId> {
    new.events()
        .iter()
        .filter_map(|e| match e {
            mettle_core::Event::Attached { object, .. } => {
                Some((*object, new.state().attached_to(*object)?))
            }
            _ => None,
        })
        .collect()
}

/// The permanents of `new` that phased in and those that phased out (CR
/// 702.26) since its log had `from` events.
fn phased_since(new: &mettle_core::Game, from: usize) -> (ObjectIds, ObjectIds) {
    use mettle_core::Event;
    let (mut ins, mut outs) = (BTreeSet::new(), BTreeSet::new());
    for e in new.events().get(from..).unwrap_or_default() {
        match e {
            Event::PhasedIn { object } => {
                ins.insert(*object);
            }
            Event::PhasedOut { object } => {
                outs.insert(*object);
            }
            _ => {}
        }
    }
    (ins, outs)
}

type ObjectIds = BTreeSet<mettle_core::ObjectId>;

/// [`Divergence::new_rejoined`] of the game `new`, the permanents of
/// `phased_in` having phased in since the last decision both engines agreed
/// on.
fn rejoined(new: &mettle_core::Game, phased_in: &ObjectIds) -> Vec<(usize, usize)> {
    use mettle_core::ZoneId;
    let s = new.state();
    let battlefield = s.zone(ZoneId::Battlefield);
    let mut out: Vec<(usize, usize)> = hosts(new)
        .into_iter()
        .filter(|(a, host)| phased_in.contains(a) && phased_in.contains(host))
        .filter_map(|(a, host)| {
            let (o, h) = (s.object(a)?, s.object(host)?);
            if o.controller() == h.controller() {
                return None;
            }
            let at = |id| battlefield.iter().position(|x| *x == id);
            Some((at(a)?, at(host)?))
        })
        .collect();
    out.sort_unstable();
    out
}

/// Whether a permanent that left was a creature, from the old engine's last
/// knowledge of it: its card prints a power, which is what a summary shows
/// one for, whatever its toughness had come to (CR 704.5f); or it had a
/// toughness, as an enchantment an effect made a creature does. Such an
/// enchantment that left at toughness 0 or less reads as no creature, and its
/// trigger difference is left unexplained.
fn was_creature(def: &kiln_engine::CardDef, toughness: i32) -> bool {
    def.power.is_some() || toughness > 0
}

/// A dies trigger as a log shows it: its source's id (index, generation),
/// its controller and the id of what died.
type DiesTrigger = ((u32, u32), u8, (u32, u32));

/// The dies triggers of `events` with their card names: a `Triggered` event
/// of a [`DIES_THIS`] or [`DIES_OTHER_CREATURE`] card is that of the next
/// zone change from the battlefield, which the engines log after it.
/// `triggered` reads a trigger event as (source, controller, name), `left`
/// a zone change from the battlefield as its object.
fn dies_triggers<E>(
    events: &[E],
    triggered: impl Fn(&E) -> Option<((u32, u32), u8, String)>,
    left: impl Fn(&E) -> Option<(u32, u32)>,
) -> Vec<(DiesTrigger, String, usize)> {
    events
        .iter()
        .enumerate()
        .filter_map(|(at, e)| {
            let (source, controller, name) = triggered(e)?;
            if !DIES_THIS.contains(&name.as_str()) && !DIES_OTHER_CREATURE.contains(&name.as_str())
            {
                return None;
            }
            let died = events[at..].iter().find_map(&left)?;
            Some(((source, controller, died), name, at))
        })
        .collect()
}

/// [`Divergence::trigger_extras`] of the games `old` and `new`: the
/// multiset difference of their dies triggers, the object ids being the
/// same in both engines.
fn trigger_extras(
    old: &kiln_engine::Game,
    new: &mettle_core::Game,
    cards: &CardSets,
) -> Vec<TriggerExtra> {
    use kiln_engine::{Event as O, ZoneId as OldZone};
    use mettle_core::{Event as N, ZoneId};
    let old_events = old.events();
    let new_events = new.events();
    let olds = dies_triggers(
        old_events,
        |e| match e {
            O::Triggered {
                source,
                def,
                controller,
                ..
            } => Some((
                (source.index, source.generation),
                controller.0,
                cards.old.get(*def).name.clone(),
            )),
            _ => None,
        },
        |e| match e {
            O::ZoneChange {
                from: OldZone::Battlefield,
                old,
                ..
            } => Some((old.index, old.generation)),
            _ => None,
        },
    );
    let news = dies_triggers(
        new_events,
        |e| match e {
            N::Triggered {
                source,
                ability,
                controller,
            } => Some((
                (source.index, source.generation),
                controller.0,
                new.pool().card_name(ability.card).to_owned(),
            )),
            _ => None,
        },
        |e| match e {
            N::ZoneChange {
                from: ZoneId::Battlefield,
                old,
                ..
            } => Some((old.index, old.generation)),
            _ => None,
        },
    );
    // What died as the old engine last knew it: its card and whether it was
    // a creature ([`was_creature`]).
    let died = |id: (u32, u32)| {
        old_events.iter().find_map(|e| match e {
            O::ZoneChange {
                from: OldZone::Battlefield,
                old,
                def,
                toughness,
                ..
            } if (old.index, old.generation) == id => {
                let def = cards.old.get(*def);
                Some((def.name.as_str(), was_creature(def, *toughness)))
            }
            _ => None,
        })
    };
    // Whether mettle-core's trigger at `at`, of `source`, comes after its
    // source left as a copy of the card `watcher` (its card is another), with
    // only destructions, triggers and others leaving the battlefield between.
    // That is what one simultaneous batch leaving logs, and also what two
    // consecutive passes of state-based actions log (CR 704.3): the log has
    // no boundary between batches, so this cannot tell them apart.
    let copy_left_first = |source: (u32, u32), watcher: &str, at: usize| {
        let before = &new_events[..at];
        let Some(gone) = before.iter().position(|e| {
            matches!(e, N::ZoneChange { from: ZoneId::Battlefield, old, card, .. }
                if (old.index, old.generation) == source
                    && new.pool().card_name(*card) != watcher)
        }) else {
            return false;
        };
        before[gone..].iter().all(|e| {
            matches!(
                e,
                N::Destroyed { .. }
                    | N::Triggered { .. }
                    | N::ZoneChange {
                        from: ZoneId::Battlefield,
                        ..
                    }
            )
        })
    };
    let mut rest: Vec<DiesTrigger> = olds.iter().map(|(t, ..)| *t).collect();
    let mut out = Vec::new();
    for (t, watcher, at) in news {
        if let Some(i) = rest.iter().position(|x| *x == t) {
            rest.swap_remove(i);
            continue;
        }
        let (source, controller, dead) = t;
        let other = source != dead && DIES_OTHER_CREATURE.contains(&watcher.as_str());
        let cause = match died(dead) {
            Some((_, true)) if other && copy_left_first(source, &watcher, at) => {
                Some(TriggerCause::Copy)
            }
            Some((card, true)) if other && OPAL_ANIMATES.contains(&card) => {
                Some(TriggerCause::Animated)
            }
            _ => None,
        };
        out.push(TriggerExtra {
            old_only: false,
            watcher,
            controller,
            cause,
        });
    }
    for (t, watcher, _) in olds {
        let Some(i) = rest.iter().position(|x| *x == t) else {
            continue;
        };
        rest.swap_remove(i);
        let (source, controller, dead) = t;
        let fits = DIES_OTHER_CREATURE.contains(&watcher.as_str())
            || DIES_THIS.contains(&watcher.as_str()) && source == dead;
        let cause = (fits && died(dead).is_some_and(|(_, creature)| creature))
            .then_some(TriggerCause::Printed);
        out.push(TriggerExtra {
            old_only: true,
            watcher,
            controller,
            cause,
        });
    }
    out
}

/// [`Divergence::new_cleanup_phased`] of the game `new`, whose log had
/// `from` events at the last decision both engines agreed on.
fn cleanup_phased(new: &mettle_core::Game, from: usize) -> Vec<usize> {
    use mettle_core::{Event, Step, Target};
    let events = new.events();
    let battlefield = new.state().zone(mettle_core::ZoneId::Battlefield);
    let mut places: Vec<usize> = events
        .iter()
        .enumerate()
        .skip(from)
        .filter_map(|(at, e)| {
            let Event::PhasedIn { object } = e else {
                return None;
            };
            let out = events[..at]
                .iter()
                .rposition(|e| matches!(e, Event::PhasedOut { object: o } if o == object))?;
            let cleanup = events[out..at].iter().any(|e| {
                matches!(
                    e,
                    Event::StepBegan {
                        step: Step::Cleanup
                    }
                )
            });
            // Dealt damage in the turn it phased out (CR 120.3e).
            let damaged = events[..out]
                .iter()
                .rev()
                .take_while(|e| !matches!(e, Event::TurnBegan { .. }))
                .any(
                    |e| matches!(e, Event::Damage { target: Target::Object(o), .. } if o == object),
                );
            (cleanup && damaged).then(|| battlefield.iter().position(|id| id == object))?
        })
        .collect();
    places.sort_unstable();
    places
}

/// [`Divergence::new_held_attachments`] of the game `new`: a permanent is
/// phased out if its zone is the battlefield and the battlefield's order
/// does not hold it (CR 702.26b), and its host is what it is attached to now
/// ([`hosts`]).
fn held_attachments(new: &mettle_core::Game) -> Vec<(String, u8, u8)> {
    let s = new.state();
    hosts(new)
        .into_iter()
        .filter(|&(a, host)| phased_out(new, a) && phased_out(new, host))
        .filter_map(|(a, host)| {
            let (o, h) = (s.object(a)?, s.object(host)?);
            (o.controller() != h.controller()).then(|| {
                let name = new.pool().card_name(o.card()).to_owned();
                (name, o.owner().0, o.controller().0)
            })
        })
        .collect()
}

/// Whether the permanent `id` of `new` is phased out (CR 702.26b).
fn phased_out(new: &mettle_core::Game, id: mettle_core::ObjectId) -> bool {
    use mettle_core::ZoneId;
    let s = new.state();
    s.zone_of(id) == Some(ZoneId::Battlefield) && !s.zone(ZoneId::Battlefield).contains(&id)
}

/// [`Divergence::new_phased_in`] and [`Divergence::new_phased_out`] of the
/// game `new`, whose permanents of `ins` and `outs` phased in and out since
/// the last decision both engines agreed on. Its battlefield then was `then`,
/// and `seen` is the state then: a permanent that phased out is named as that
/// state showed it, a copy by what it copied (CR 707.2), since the layers do
/// not reach a phased-out one. One that was not there then is left out.
fn phasing(
    new: &mettle_core::Game,
    (ins, outs): &(ObjectIds, ObjectIds),
    then: &[mettle_core::ObjectId],
    seen: Option<&PublicSummary>,
) -> (Vec<usize>, Vec<(String, u8, u8)>) {
    use mettle_core::ZoneId;
    let battlefield = new.state().zone(ZoneId::Battlefield);
    let mut places: Vec<usize> = ins
        .iter()
        .filter_map(|id| battlefield.iter().position(|x| x == id))
        .collect();
    places.sort_unstable();
    // One that also phased in since then was phased out at that decision.
    let gone = outs
        .iter()
        .filter(|id| !ins.contains(id) && phased_out(new, **id))
        .filter_map(|id| {
            let p = seen?.battlefield.get(then.iter().position(|x| x == id)?)?;
            Some((p.name.clone(), p.owner, p.controller))
        })
        .collect();
    (places, gone)
}

/// [`Divergence::new_life_locked`] of the game `new`.
fn life_locked(new: &mettle_core::Game) -> Vec<u8> {
    use mettle_core::Event;
    let Some(shelter) = new.pool().by_name(SHELTER) else {
        return Vec::new();
    };
    let mut casters = BTreeMap::new();
    let mut locked = BTreeSet::new();
    for e in new.events() {
        match e {
            Event::SpellCast {
                player,
                object,
                card,
            } if *card == shelter => {
                casters.insert(*object, player.0);
            }
            Event::Resolved { object, .. } => {
                locked.extend(casters.get(object).copied());
            }
            Event::TurnBegan { active, .. } => {
                locked.remove(&active.0);
            }
            _ => {}
        }
    }
    locked.into_iter().collect()
}

/// Adds what mettle-core's log shows of replacement effects and the other
/// counted mechanisms from event `from` on to `report`
/// ([`GameReport::entered_tapped`], [`GameReport::replaced`], …), read at a
/// decision or at the end; a trigger's IR is read in the `old` pool
/// ([`printed_ir`]). Returns the length of the log, where the next count
/// starts.
fn count_replacements(
    old: &kiln_engine::CardPool,
    new: &mettle_core::Game,
    from: usize,
    report: &mut GameReport,
) -> usize {
    use mettle_cards::ir::Trigger;
    use mettle_core::{Event, Step, ZoneId};
    let events = new.events();
    let mut entered: Vec<mettle_core::ObjectId> = Vec::new();
    let copy_token = new.pool().by_name("Copy token");
    for (at, e) in events.iter().enumerate().skip(from) {
        if matches!(e, Event::TokenCreated { card, .. } if Some(*card) == copy_token) {
            report.copies += 1;
        }
        if let Event::ZoneChange {
            from: ZoneId::Exile,
            to: ZoneId::Battlefield,
            old: back,
            ..
        } = e
        {
            report.flickered += u64::from(flickered(&events[..at], *back));
        }
        match e {
            Event::ZoneChange {
                to: ZoneId::Battlefield,
                new: id,
                ..
            }
            | Event::TokenCreated { object: id, .. } => entered.push(*id),
            Event::Tapped { object } | Event::Untapped { object } => {
                entered.retain(|id| id != object);
            }
            Event::Replaced { .. } => report.replaced += 1,
            Event::Attached { .. } => report.attached += 1,
            Event::CopyCreated { of, .. } => {
                report.copies += 1;
                if new.state().zone_of(*of).is_some_and(|z| z != ZoneId::Stack) {
                    report.card_copies += 1;
                }
            }
            Event::PhasedOut { .. } => report.phased += 1,
            Event::Triggered { ability, .. } => {
                if new.pool().card_name(ability.card) == SENTINEL {
                    report.sentinel_triggers += 1;
                }
                let trigger = match printed_ir(old, new, *ability) {
                    Some(Ability::Triggered(t)) => Some(&t.trigger),
                    _ => None,
                };
                match trigger {
                    Some(Trigger::BecomesTapped(_)) => report.tapped_triggers += 1,
                    Some(Trigger::Attacks(_)) => report.attack_triggers += 1,
                    Some(Trigger::Draws {
                        second_each_turn: true,
                        ..
                    }) => report.second_draw_triggers += 1,
                    _ => {}
                }
            }
            Event::EnteredAttacking { .. } => report.entered_attacking += 1,
            // CR 500.8: an additional combat phase begins right after the
            // combat that added it ends.
            Event::StepBegan {
                step: Step::BeginCombat,
            } => {
                let before = events[..at].iter().rev().find_map(|e| match e {
                    Event::StepBegan { step } => Some(*step),
                    _ => None,
                });
                report.extra_combats += u64::from(before == Some(Step::EndCombat));
            }
            _ => {}
        }
    }
    let s = new.state();
    let tapped = entered.iter().filter(|id| {
        s.zone_of(**id) == Some(ZoneId::Battlefield)
            && s.object(**id).is_some_and(mettle_core::GameObject::tapped)
    });
    report.entered_tapped += tapped.count() as u64;
    events.len()
}

/// Whether the object `back`, which `events` end just before it returns from
/// exile to the battlefield, was exiled from the battlefield with no
/// `Resolved` since: one resolution exiled it and returns it
/// ([`GameReport::flickered`]).
fn flickered(events: &[mettle_core::Event], back: mettle_core::ObjectId) -> bool {
    use mettle_core::{Event, ZoneId};
    for e in events.iter().rev() {
        match e {
            Event::ZoneChange {
                from: ZoneId::Battlefield,
                to: ZoneId::Exile,
                new,
                ..
            } if *new == back => return true,
            Event::ZoneChange { new, .. } if *new == back => return false,
            Event::Resolved { .. } => return false,
            _ => {}
        }
    }
    false
}

/// The spell copies on mettle-core's stack now that are kicked (CR 702.33d):
/// those in `earlier` still there, and those its log shows made from event
/// `from` on (`CopyCreated`, CR 707.10), as the stack shows them now.
fn kicked_copies(
    new: &mettle_core::Game,
    from: usize,
    earlier: &[mettle_core::ObjectId],
) -> Vec<mettle_core::ObjectId> {
    let made = new
        .events()
        .get(from..)
        .unwrap_or_default()
        .iter()
        .filter_map(|e| match e {
            mettle_core::Event::CopyCreated { object, .. } => Some(*object),
            _ => None,
        });
    earlier
        .iter()
        .copied()
        .chain(made)
        .filter(|id| {
            new.state()
                .stack()
                .iter()
                .any(|item| item.object() == *id && item.cast().kicked())
        })
        .collect()
}

/// What [`lockstep`] leaves for [`run_game`], even when it panics.
#[derive(Default)]
struct Played {
    /// Both games, once both are set up.
    games: Option<(kiln_engine::Game, mettle_core::Game)>,
    /// The old engine's decision the last input was given at.
    previous: Option<DecisionSnapshot>,
    /// The old engine's state then.
    previous_summary: Option<PublicSummary>,
    /// mettle-core's battlefield then, in that state's order.
    battlefield: Vec<mettle_core::ObjectId>,
    /// For a concession, mettle-core's next defender to ask after the one
    /// who conceded, read just before it ([`Divergence::new_next_defender`]).
    next_defender: Option<u8>,
    /// The spell copies mettle-core made with the kicker paid that are still
    /// on its stack at the last decision both engines agreed on.
    kicked_copies: Vec<mettle_core::ObjectId>,
    /// The length of mettle-core's log at that decision.
    logged: usize,
    /// The length of the old engine's log then.
    old_logged: usize,
    /// [`Divergence::new_departed_sentinel`] at that decision.
    departed_sentinel: Option<(u8, u32)>,
    /// [`Divergence::new_phased_upkeep`] at that decision.
    phased_upkeep: Option<(String, u8, u8)>,
    /// [`Divergence::new_departed_upkeep`] at that decision.
    departed_upkeep: Option<(String, u8)>,
    /// [`Divergence::new_departed_tapped`] at that decision.
    departed_tapped: Option<(String, u8, bool)>,
    /// The source of a [`TAPPED_TRIGGERS`] trigger last seen on top of
    /// mettle-core's stack, at a decision both engines agreed on, while that
    /// source was on the battlefield: the source, whether it was tapped, and
    /// the length of mettle-core's log then.
    tapped_source: Option<(mettle_core::ObjectId, bool, usize)>,
}

/// Whether mettle-core asks a shock land's "you may pay 2 life" (CR 614.1c,
/// 119.4): an "if you do" about a land that is not on the battlefield yet,
/// being played or put there, whose own "instead" as it enters is to pay 2
/// life. Its definition is read in the old pool, by name, where abilities
/// are the card IR.
fn is_shock_question(old: &kiln_engine::CardPool, new: &mettle_core::Game) -> bool {
    use mettle_core::{DecisionKind, OptionalKind, ZoneId};
    let Some(DecisionKind::Optional {
        source,
        kind: OptionalKind::IfDoes,
    }) = new.pending().map(|d| &d.kind)
    else {
        return false;
    };
    new.state().zone_of(*source) != Some(ZoneId::Battlefield)
        && new.copiable_def(*source).is_some_and(|def| {
            new.pool().get(def).front().is_land()
                && old
                    .by_name(new.pool().card_name(def))
                    .is_some_and(|id| pays_two_life_to_enter(old.get(id)))
        })
}

/// The card IR of `ability`, one printed on its card, read in the old pool
/// by the card's name, where abilities are the card IR both engines were
/// given ([`crate::cards`]). `None` for an ability the IR does not print (a
/// keyword's or the engine's) or a card the old pool lacks.
fn printed_ir<'a>(
    old: &'a kiln_engine::CardPool,
    new: &mettle_core::Game,
    ability: mettle_core::AbilityRef,
) -> Option<&'a Ability> {
    let mettle_core::AbilitySlot::Printed(i) = ability.slot else {
        return None;
    };
    let def = old.get(old.by_name(new.pool().card_name(ability.card))?);
    def.abilities.get(usize::from(i))
}

/// What an answer to a decision activates, for
/// [`GameReport::restricted_mana`] and [`GameReport::hand_activations`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Activation {
    /// A mana ability whose mana can be spent only on some spells (CR 106.6).
    pub restricted: bool,
    /// An ability of a card in a hand (CR 113.6b, 113.6m).
    pub from_hand: bool,
}

/// What the answer `option` to mettle-core's pending decision activates.
/// Only a priority action or a step of paying by hand activates one: a
/// payment plan uses only abilities that cost {T} alone and add mana that
/// pays for anything (J12 of plan E3b). Their options are the old engine's,
/// in the same order.
fn activation(old: &kiln_engine::CardPool, new: &mettle_core::Game, option: u32) -> Activation {
    use mettle_core::{Action, DecisionKind, ManaStep, ZoneId};
    let i = option as usize;
    let (source, ability, mana) = match new.pending().map(|d| &d.kind) {
        Some(DecisionKind::Priority { actions }) => match actions.get(i) {
            Some(&Action::Activate { source, ability }) => (source, ability, false),
            Some(&Action::ActivateMana { source, ability }) => (source, ability, true),
            _ => return Activation::default(),
        },
        Some(DecisionKind::ManaStep { steps, .. }) => match steps.get(i) {
            Some(&ManaStep::Activate {
                source, ability, ..
            }) => (source, ability, true),
            _ => return Activation::default(),
        },
        _ => return Activation::default(),
    };
    let in_hand = matches!(new.state().zone_of(source), Some(ZoneId::Hand(_)));
    let restricted = mana
        && matches!(printed_ir(old, new, ability), Some(Ability::Activated(x)) if {
            let mut found = false;
            x.effect.walk(&mut |e| {
                found |= matches!(e, Effect::AddMana { spend_only_on: Some(_), .. });
            });
            found
        });
    Activation {
        restricted,
        from_hand: in_hand,
    }
}

/// Whether the card's own "instead" as it enters asks to pay 2 life.
fn pays_two_life_to_enter(def: &kiln_engine::CardDef) -> bool {
    def.abilities.iter().any(|a| {
        let Ability::Replacement(r) = a else {
            return false;
        };
        let (ReplaceEvent::WouldEnter(what), Effect::IfDoes { action, .. }) =
            (&r.event, &r.instead)
        else {
            return false;
        };
        what.this
            && matches!(&**action, Effect::Pay { cost, .. }
                if matches!(cost[..], [CostPart::PayLife(Quantity::Fixed(2))]))
    })
}

/// The loop of [`run_game`]; leaves the games and the last input's decision
/// and state in `played` for the divergence, and who is running in `owner`.
/// The decks are new DefIds; the old engine gets [`CardSets::old_ids`].
/// The commanders are those `spec.deck` names (only [`DeckKind::E4f`],
/// [`DeckKind::E4g`], [`DeckKind::E4h`] and [`DeckKind::Real`] have any).
fn lockstep(
    cards: &CardSets,
    spec: &GameSpec,
    script: &[Input],
    decks: &[Vec<u32>],
    report: &mut GameReport,
    played: &mut Played,
    owner: &Cell<Owner>,
) -> Option<Divergence> {
    use Owner::{KilnEngine, MettleCore};
    let old_deck = |d: &Vec<u32>| -> Vec<kiln_engine::DefId> {
        d.iter()
            .map(|i| {
                cards
                    .old_ids
                    .get(*i as usize)
                    .copied()
                    .unwrap_or(kiln_engine::DefId(u32::MAX))
            })
            .collect()
    };
    let commanders: Vec<Vec<u32>> = match spec.deck {
        DeckKind::E4f { .. } | DeckKind::E4g { .. } => (0..spec.players)
            .map(|seat| e4f_commanders(spec.seed, seat))
            .collect(),
        DeckKind::E4h { .. } => (0..spec.players)
            .map(|seat| e4h_commanders(spec.seed, seat))
            .collect(),
        DeckKind::Real => (0..spec.players)
            .map(|seat| real_deck(cards, spec, seat).commanders.clone())
            .collect(),
        _ => Vec::new(),
    };
    report.commanders = commanders
        .iter()
        .map(|c| c.iter().map(|i| card_name(cards, *i)).collect())
        .collect();
    let old = calling(owner, KilnEngine, || {
        kiln_engine::Game::new(
            cards.old.clone(),
            &kiln_engine::GameSetup {
                rules: kiln_engine::GameRules {
                    starting_life: spec.starting_life,
                    starting_hand_size: 7,
                    max_hand_size: 7,
                    turn_limit: Some(spec.max_turns),
                    log_events: true,
                },
                decks: decks.iter().map(old_deck).collect(),
                seed: spec.seed,
                first_player: None,
                commanders: commanders.iter().map(old_deck).collect(),
            },
        )
    });
    let new = calling(owner, MettleCore, || {
        mettle_core::Game::new(
            cards.new.clone(),
            &mettle_core::GameSetup {
                rules: mettle_core::GameRules {
                    starting_life: spec.starting_life,
                    starting_hand_size: 7,
                    max_hand_size: 7,
                },
                options: mettle_core::GameOptions {
                    log_events: true,
                    limits: mettle_core::GameLimits {
                        max_turns: Some(spec.max_turns),
                        ..mettle_core::GameLimits::default()
                    },
                },
                decks: decks
                    .iter()
                    .map(|d| d.iter().map(|i| mettle_core::DefId(*i)).collect())
                    .collect(),
                seed: spec.seed,
                first_player: None,
                commanders: commanders
                    .iter()
                    .map(|d| d.iter().map(|i| mettle_core::DefId(*i)).collect())
                    .collect(),
            },
        )
    });
    let (old, new) = match (old, new) {
        (Ok(o), Ok(n)) => played.games.insert((o, n)),
        // The same refusal from both is no divergence.
        (Err(o), Err(n)) => {
            let (o, n) = (old_setup_error(&o), new_setup_error(&n));
            return (o != n).then(|| diverge(DivergenceKind::Setup, 0, None, None, o, n, owner));
        }
        (o, n) => {
            return Some(diverge(
                DivergenceKind::Setup,
                0,
                o.as_ref().ok(),
                n.as_ref().ok(),
                o.as_ref()
                    .map_or_else(old_setup_error, |_| "set up".to_owned()),
                n.as_ref()
                    .map_or_else(new_setup_error, |_| "set up".to_owned()),
                owner,
            ));
        }
    };

    let mut policies: Vec<Box<dyn Policy>> = (0..spec.players)
        .map(|s| {
            let mut p: Box<dyn Policy> = match spec.pilots {
                Pilots::Random => {
                    let mut r = RandomPolicy::new(spec.pass_permille);
                    r.keep_permille = spec.keep_permille;
                    Box::new(r)
                }
                Pilots::Greedy => Box::new(GreedyPolicy::default()),
            };
            p.begin_game(seat(s), policy_seed(spec.seed, s));
            p
        })
        .collect();
    let mut script = script.iter().copied();
    let mut concede_rng = GameRng::new(splitmix64(spec.seed ^ 0x00C0_4CED));
    // Drawn from only when `concede_other_permille > 0`, so the other streams
    // are the same as without it.
    let mut other_rng = GameRng::new(splitmix64(spec.seed ^ 0x00C0_4CEE));
    let mut ability_items = 0;
    let mut triggered_items = 0;
    let mut logged = 0;
    let mut capped = false;
    loop {
        let o = calling(owner, KilnEngine, || DecisionSnapshot::of_old(old));
        let n = calling(owner, MettleCore, || DecisionSnapshot::of_new(new));
        if o != n {
            let (a, b) = decision_text(o.as_ref(), n.as_ref());
            return Some(diverge(
                DivergenceKind::Decision,
                report.decisions,
                Some(&*old),
                Some(&*new),
                a,
                b,
                owner,
            ));
        }
        if spec.checks
            && let Some(violation) = calling(owner, MettleCore, || check_new(new, spec.players))
        {
            return Some(diverge(
                DivergenceKind::Invariant,
                report.decisions,
                Some(&*old),
                Some(&*new),
                "no check run on the old engine".to_owned(),
                violation,
                owner,
            ));
        }
        let Some(decision) = o else { break };
        let summary = match compare_summaries(report.decisions, old, new, owner) {
            Ok(summary) => summary,
            Err(d) => return Some(*d),
        };
        let abilities = summary.stack.iter().filter(|s| s.ability.is_some()).count();
        if abilities + 1 == ability_items {
            report.ability_resolutions += 1;
        }
        ability_items = abilities;
        let triggered = summary.stack.iter().filter(|s| s.triggered).count();
        report.triggers_stacked += triggered.saturating_sub(triggered_items) as u64;
        triggered_items = triggered;
        played.kicked_copies = calling(owner, MettleCore, || {
            kicked_copies(new, logged, &played.kicked_copies)
        });
        logged = calling(owner, MettleCore, || {
            count_replacements(&cards.old, new, logged, report)
        });
        played.logged = logged;
        played.old_logged = old.events().len();
        played.departed_sentinel = calling(owner, MettleCore, || departed_sentinel(new));
        played.phased_upkeep = calling(owner, MettleCore, || phased_upkeep(new));
        played.departed_upkeep = calling(owner, MettleCore, || departed_upkeep(new));
        played.departed_tapped = calling(owner, MettleCore, || {
            departed_tapped(new, logged, &mut played.tapped_source)
        });
        // The decision cap: both engines' decisions and states matched up to
        // here, and the game stops without a divergence.
        if report.decisions >= spec.max_decisions {
            capped = true;
            break;
        }

        let input = script.next().unwrap_or_else(|| {
            if spec.concede_permille > 0 && concede_rng.below(1000) < spec.concede_permille {
                return Input::Concede;
            }
            if spec.concede_other_permille > 0
                && other_rng.below(1000) < spec.concede_other_permille
            {
                // Seats still in the game other than the decider, in seat order.
                let others: Vec<u8> = calling(owner, KilnEngine, || {
                    (0..spec.players)
                        .map(seat)
                        .filter(|p| {
                            *p != PlayerId(decision.player) && old.player_state(*p).in_game()
                        })
                        .map(|p| p.0)
                        .collect()
                });
                if !others.is_empty() {
                    return Input::ConcedeSeat(others[other_rng.index(others.len())]);
                }
            }
            Input::Choose(calling(owner, KilnEngine, || ai_choice(old, &mut policies)))
        });
        let shock = calling(owner, MettleCore, || is_shock_question(&cards.old, new));
        let activated = match input {
            Input::Choose(option) => {
                calling(owner, MettleCore, || activation(&cards.old, new, option))
            }
            Input::Concede | Input::ConcedeSeat(_) => Activation::default(),
        };
        report.inputs.push(input);
        played.previous = Some(decision.clone());
        played.previous_summary = Some(summary);
        played.battlefield = new.state().zone(mettle_core::ZoneId::Battlefield).to_vec();
        played.next_defender = None;
        let (ro, rn) = match input {
            Input::Choose(option) => {
                // Before the old engine moves: its name choices hold hidden
                // definitions mettle-core's do not.
                let new_option = calling(owner, KilnEngine, || new_option_for_old(old, option));
                (
                    calling(owner, KilnEngine, || old.apply_option(option)),
                    calling(owner, MettleCore, || new.apply_option(new_option)),
                )
            }
            Input::Concede | Input::ConcedeSeat(_) => {
                // Not an answer to a decision: both engines derive the game
                // again and the next loop compares what they now ask.
                let p = match input {
                    Input::Concede => decision.player,
                    Input::ConcedeSeat(p) => p,
                    Input::Choose(_) => unreachable!("an answer is not a concession"),
                };
                // KD-6 reads whom mettle-core would ask next about a block,
                // before the concession changes the game (decided 20).
                played.next_defender = calling(owner, MettleCore, || {
                    new.defenders_after(mettle_core::PlayerId(p))
                        .first()
                        .map(|d| d.0)
                });
                let a = calling(owner, KilnEngine, || old.concede(PlayerId(p)));
                let b = calling(owner, MettleCore, || new.concede(mettle_core::PlayerId(p)));
                if a != b || !a {
                    return Some(diverge(
                        DivergenceKind::Decision,
                        report.decisions,
                        Some(&*old),
                        Some(&*new),
                        format!("{input:?}: {a}"),
                        format!("{input:?}: {b}"),
                        owner,
                    ));
                }
                continue;
            }
        };
        if ro.is_err() || rn.is_err() {
            return Some(diverge(
                DivergenceKind::Decision,
                report.decisions,
                Some(&*old),
                Some(&*new),
                format!("{input:?}: {ro:?}"),
                format!("{input:?}: {rn:?}"),
                owner,
            ));
        }
        if let Input::Choose(option) = input
            && decision.tag == "Priority"
            && decision
                .labels
                .get(option as usize)
                .is_some_and(|l| l.starts_with("Activate ") && is_ability_label(l))
        {
            report.activations += 1;
        }
        if let Input::Choose(option) = input {
            let label = decision.labels.get(option as usize);
            if decision.tag == "DeclareAttacker"
                && label.is_some_and(|l| !l.ends_with(" doesn't attack"))
            {
                report.attackers_declared += 1;
            }
            if decision.tag == "DeclareBlocker"
                && label.is_some_and(|l| !l.ends_with(" doesn't block"))
            {
                report.blocks_declared += 1;
            }
            if decision.tag == "ChooseCard"
                && label.is_some_and(|l| l.starts_with("Begin the game with "))
            {
                report.opening_hand_actions += 1;
            }
            match &decision.detail {
                DecisionDetail::Priority { actions } => {
                    report.graveyard_casts += u64::from(matches!(
                        actions.get(option as usize),
                        Some(ActionSnapshot::Cast(card)) if card.zone.starts_with("Graveyard")
                    ));
                }
                DecisionDetail::Optional { kind, .. } => {
                    report.tap_or_untap += u64::from(kind == "TapOrUntap");
                }
                DecisionDetail::ChooseMode { .. } => {
                    report.trigger_modes += u64::from(decision.cr == "700.2b");
                }
                _ => {}
            }
        }
        if let DecisionDetail::ChooseCard { purpose, cards, .. } = &decision.detail {
            let own = format!("Library({})", PlayerId(decision.player));
            report.copy_choices += u64::from(purpose == "Copy");
            report.controlled_searches += u64::from(
                purpose == "Search"
                    && cards
                        .iter()
                        .flatten()
                        .any(|c| c.zone.starts_with("Library") && c.zone != own),
            );
        }
        if decision.tag == "CommanderZone" {
            report.commander_offers += u64::from(decision.cr == "903.9a");
            report.commander_redirects += u64::from(decision.cr == "903.9b");
        }
        report.shock_questions += u64::from(shock);
        report.hand_activations += u64::from(activated.from_hand);
        report.restricted_mana += u64::from(activated.restricted);
        *report.tags.entry(decision.tag).or_default() += 1;
        report.decisions += 1;
    }

    calling(owner, MettleCore, || {
        count_replacements(&cards.old, new, logged, report)
    });
    let end = calling(owner, KilnEngine, || EndSnapshot::of_old(old));
    report.end = Some(end.clone());
    if let Err(d) = compare_summaries(report.decisions, old, new, owner) {
        return Some(*d);
    }
    let new_end = calling(owner, MettleCore, || EndSnapshot::of_new(new));
    if end != new_end {
        let (a, b) = difference_text(&end, &new_end);
        return Some(diverge(
            DivergenceKind::Ending,
            report.decisions,
            Some(&*old),
            Some(&*new),
            a,
            b,
            owner,
        ));
    }
    // A capped game has no result in either engine; the eliminations so far
    // are compared like an ending's.
    if capped {
        report.end = Some(EndSnapshot::capped(spec.max_decisions, end.eliminations));
    }
    None
}

/// The first violation if mettle-core's pending decision cannot be asked
/// again, its state breaks an invariant, or a seat's view shows what that seat
/// may not know.
fn check_new(new: &mettle_core::Game, players: usize) -> Option<String> {
    new.check_rerun()
        .err()
        .or_else(|| new.check_invariants().err())
        .or_else(|| {
            (0..players).find_map(|s| new.audit_view(mettle_core::PlayerId(seat(s).0)).err())
        })
}

/// The seat's AI answers the old engine's pending decision on the decider's
/// view; one option is answered 0 without asking (`mettle_sim::runner`, F1).
fn ai_choice(old: &kiln_engine::Game, policies: &mut [Box<dyn Policy>]) -> u32 {
    let Some(d) = old.pending() else { return 0 };
    if d.option_count() == 1 {
        return 0;
    }
    let decider = old.decider().unwrap_or(d.player);
    policies
        .get_mut(usize::from(decider.0))
        .map_or(0, |p| p.decide(&old.view(decider), d))
}

/// The state both engines are in, or a [`DivergenceKind::Summary`]
/// divergence if the states differ, naming the first place they do.
fn compare_summaries(
    decision: u64,
    old: &kiln_engine::Game,
    new: &mettle_core::Game,
    owner: &Cell<Owner>,
) -> Result<PublicSummary, Box<Divergence>> {
    let o = calling(owner, Owner::KilnEngine, || PublicSummary::of_old(old));
    let n = calling(owner, Owner::MettleCore, || PublicSummary::of_new(new));
    if o == n {
        return Ok(o);
    }
    let (a, b) = difference_text(&o, &n);
    Err(Box::new(diverge(
        DivergenceKind::Summary,
        decision,
        Some(old),
        Some(new),
        a,
        b,
        owner,
    )))
}

/// Explains two unequal values: where they first differ, as `path: value`
/// for each, or their whole Debug text if no place can be named. Only the
/// text; whether they differ is decided by `!=`.
fn difference_text<T: Serialize + Debug>(o: &T, n: &T) -> (String, String) {
    if let (Ok(a), Ok(b)) = (serde_json::to_value(o), serde_json::to_value(n))
        && let Some((path, x, y)) = first_difference("", &a, &b)
    {
        return (format!("{path}: {x}"), format!("{path}: {y}"));
    }
    (format!("{o:?}"), format!("{n:?}"))
}

/// The first place two serialized values differ: fields in name order, list
/// items in order, then list lengths.
fn first_difference(path: &str, a: &Value, b: &Value) -> Option<(String, String, String)> {
    if a == b {
        return None;
    }
    let at = |key: &str| {
        if path.is_empty() {
            key.to_owned()
        } else {
            format!("{path}.{key}")
        }
    };
    let shown = |v: Option<&Value>| v.map_or_else(|| "missing".to_owned(), Value::to_string);
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            keys.into_iter().find_map(|k| match (x.get(k), y.get(k)) {
                (Some(va), Some(vb)) => first_difference(&at(k), va, vb),
                (va, vb) => Some((at(k), shown(va), shown(vb))),
            })
        }
        (Value::Array(x), Value::Array(y)) => x
            .iter()
            .zip(y)
            .enumerate()
            .find_map(|(i, (va, vb))| first_difference(&format!("{path}[{i}]"), va, vb))
            .or_else(|| {
                Some((
                    format!("{path} length"),
                    x.len().to_string(),
                    y.len().to_string(),
                ))
            }),
        _ => Some((path.to_owned(), a.to_string(), b.to_string())),
    }
}

/// Builds the divergence from both games as they are now: states, last
/// events and pending decisions; [`run_game`] adds the last input and the
/// explanation. Reading each engine's state counts as that engine (see
/// [`Owner`]), so a panic while reading is its own.
fn diverge(
    kind: DivergenceKind,
    decision: u64,
    old: Option<&kiln_engine::Game>,
    new: Option<&mettle_core::Game>,
    old_text: String,
    new_text: String,
    owner: &Cell<Owner>,
) -> Divergence {
    let (old_turn, old_step, old_summary, old_events, old_decision) =
        calling(owner, Owner::KilnEngine, || {
            (
                old.map(|g| g.turn().number),
                old.map(|g| format!("{:?}", g.turn().step)),
                old.map(PublicSummary::of_old),
                old.map(|g| last_events(g.events())).unwrap_or_default(),
                old.and_then(DecisionSnapshot::of_old),
            )
        });
    let (new_turn, new_step, new_summary, new_events, new_decision, new_unpaired, new_declared) =
        calling(owner, Owner::MettleCore, || {
            (
                new.map(|g| g.state().turn().number()),
                new.map(|g| format!("{:?}", g.state().turn().step())),
                new.map(PublicSummary::of_new),
                new.map(|g| last_events(g.events())).unwrap_or_default(),
                new.and_then(DecisionSnapshot::of_new),
                new.map_or(0, unpaired_first_strikers),
                new.is_some_and(|g| {
                    g.state()
                        .combat()
                        .is_some_and(mettle_core::Combat::declared_attackers)
                }),
            )
        });
    Divergence {
        kind,
        decision,
        turn: old_turn.or(new_turn).unwrap_or(0),
        step: old_step.or(new_step).unwrap_or_default(),
        old: old_text,
        new: new_text,
        old_summary,
        new_summary,
        old_events,
        new_events,
        // Set by `run_game`.
        explained: None,
        last_input: None,
        previous: None,
        previous_summary: None,
        old_decision,
        new_decision,
        new_unpaired_first_strikers: new_unpaired,
        new_declared_attackers: new_declared,
        new_next_defender: None,
        new_kicked_copies_resolved: 0,
        old_trigger_leavers: Vec::new(),
        new_departed_sentinel: None,
        new_cleanup_phased: Vec::new(),
        new_phased_in: Vec::new(),
        new_phased_out: Vec::new(),
        new_held_attachments: Vec::new(),
        new_life_locked: Vec::new(),
        new_rejoined: Vec::new(),
        new_phased_upkeep: None,
        new_departed_upkeep: None,
        new_departed_tapped: None,
        new_phased_commander: Vec::new(),
        old_colored_costs: Vec::new(),
        old_manual_steps: Vec::new(),
        new_manual_steps: Vec::new(),
        new_dry_readers: Vec::new(),
        new_phased_creatures: Vec::new(),
        new_artifact_counts: Vec::new(),
        old_mox_bound: Vec::new(),
        old_paid_entries: Vec::new(),
        old_land_bound: Vec::new(),
        old_only_sacrificed: Vec::new(),
        trigger_extras: Vec::new(),
    }
}

/// mettle-core's blocking creatures that block no creature (CR 509.1g,
/// 510.1d) and have first or double strike (CR 702.7b, 702.4b).
fn unpaired_first_strikers(g: &mettle_core::Game) -> u32 {
    let Some(combat) = g.state().combat() else {
        return 0;
    };
    let n = combat
        .blocking_creatures()
        .iter()
        .filter(|&&b| combat.blocking(b).is_none() && g.strikes_first(b))
        .count();
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn last_events<E: Debug>(events: &[E]) -> Vec<String> {
    events[events.len().saturating_sub(LAST_EVENTS)..]
        .iter()
        .map(|e| format!("{e:?}"))
        .collect()
}

fn describe(d: Option<&DecisionSnapshot>) -> String {
    match d {
        None => "no decision".to_owned(),
        Some(d) => format!(
            "decision {}: {} for {} by {} (CR {}): {}",
            d.id,
            d.tag,
            PlayerId(d.player),
            PlayerId(d.decider),
            d.cr,
            d.labels.join(" | ")
        ),
    }
}

/// Two unequal decisions as text: each described, and when both exist, the
/// first place they differ (an id or a payload can differ under equal labels).
fn decision_text(o: Option<&DecisionSnapshot>, n: Option<&DecisionSnapshot>) -> (String, String) {
    let (a, b) = (describe(o), describe(n));
    match (o, n) {
        (Some(x), Some(y)) => {
            let (dx, dy) = difference_text(x, y);
            (
                format!("{a}; differs at {dx}"),
                format!("{b}; differs at {dy}"),
            )
        }
        _ => (a, b),
    }
}

/// A setup refusal in one form for both engines (their messages differ).
fn old_setup_error(e: &kiln_engine::SetupError) -> String {
    use kiln_engine::SetupError as E;
    match e {
        E::TooFewPlayers(n) => format!("TooFewPlayers({n})"),
        E::TooManyPlayers(n) => format!("TooManyPlayers({n})"),
        E::UnknownDef { seat, def } => format!("UnknownDef {{ seat: {seat}, def: {} }}", def.0),
        E::BadFirstPlayer(p) => format!("BadFirstPlayer({p})"),
        E::TooManyCommanders { seat, count } => {
            format!("TooManyCommanders {{ seat: {seat}, count: {count} }}")
        }
    }
}

/// See [`old_setup_error`].
fn new_setup_error(e: &mettle_core::SetupError) -> String {
    use mettle_core::SetupError as E;
    match e {
        E::TooFewPlayers(n) => format!("TooFewPlayers({n})"),
        E::TooManyPlayers(n) => format!("TooManyPlayers({n})"),
        E::UnknownDef { seat, def } => format!("UnknownDef {{ seat: {seat}, def: {} }}", def.0),
        E::BadFirstPlayer(p) => format!("BadFirstPlayer({p})"),
        E::TooManyCommanders { seat, count } => {
            format!("TooManyCommanders {{ seat: {seat}, count: {count} }}")
        }
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_owned())
}

/// The name of new DefId `i`.
fn card_name(cards: &CardSets, i: u32) -> String {
    if (i as usize) < cards.new.len() {
        cards.new.card_name(mettle_core::DefId(i)).to_owned()
    } else {
        format!("DefId({i})")
    }
}

fn seat(s: usize) -> PlayerId {
    PlayerId(u8::try_from(s).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] // CR 603.10a, CR 704.5f
    fn a_creature_that_dies_at_zero_toughness_is_a_creature() {
        let cards = crate::cards::card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
        let def = |name: &str| {
            cards
                .old
                .iter()
                .find(|(_, d)| d.name == name)
                .unwrap_or_else(|| panic!("no {name}"))
                .1
        };
        assert!(was_creature(def("Test Bear"), 0));
        assert!(was_creature(def("Test Bear"), -1));
        // An enchantment an effect made a creature prints no power.
        assert!(was_creature(def("Test Enchantment"), 3));
        assert!(!was_creature(def("Test Enchantment"), 0));
    }

    /// A 2-player E4e game of mettle-core alone, its 40-card decks cycling
    /// through `cycles`, played by `pilot` (option 0 when it names none)
    /// until it says `None`.
    fn play_new(
        cycles: [&[&str]; 2],
        pilot: impl FnMut(&mettle_core::Game, &DecisionSnapshot, &PublicSummary) -> Option<u32>,
    ) -> mettle_core::Game {
        let cards = crate::cards::card_sets_e4e().unwrap_or_else(|e| panic!("{e}"));
        play_pool(&cards.new, cycles, pilot)
    }

    /// [`play_new`] with the cards of `pool`.
    fn play_pool(
        pool: &std::sync::Arc<mettle_core::CardPool>,
        cycles: [&[&str]; 2],
        mut pilot: impl FnMut(&mettle_core::Game, &DecisionSnapshot, &PublicSummary) -> Option<u32>,
    ) -> mettle_core::Game {
        let deck = |cycle: &[&str]| -> Vec<mettle_core::DefId> {
            (0..40)
                .map(|i| {
                    let name = cycle[i % cycle.len()];
                    pool.by_name(name).unwrap_or_else(|| panic!("no {name}"))
                })
                .collect()
        };
        let mut g = mettle_core::Game::new(
            pool.clone(),
            &mettle_core::GameSetup {
                rules: mettle_core::GameRules {
                    starting_life: 20,
                    starting_hand_size: 7,
                    max_hand_size: 7,
                },
                options: mettle_core::GameOptions {
                    log_events: true,
                    limits: mettle_core::GameLimits {
                        max_turns: Some(40),
                        ..mettle_core::GameLimits::default()
                    },
                },
                decks: cycles.iter().map(|c| deck(c)).collect(),
                seed: 7,
                first_player: None,
                commanders: Vec::new(),
            },
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        for _ in 0..2000 {
            let d = DecisionSnapshot::of_new(&g).unwrap_or_else(|| panic!("the game ended"));
            let s = PublicSummary::of_new(&g);
            let Some(option) = pilot(&g, &d, &s) else {
                return g;
            };
            g.apply_option(option).unwrap_or_else(|e| panic!("{e:?}"));
        }
        panic!("the pilot never stopped")
    }

    /// The option of `d` whose label starts with `start`.
    fn starting(d: &DecisionSnapshot, start: &str) -> Option<u32> {
        let at = d.labels.iter().position(|l| l.starts_with(start))?;
        u32::try_from(at).ok()
    }

    /// Whether `d` is its player's priority in its own main phase with an
    /// empty stack.
    fn main_phase(d: &DecisionSnapshot, s: &PublicSummary) -> bool {
        d.tag == "Priority"
            && s.active == d.player
            && s.step.ends_with("Main")
            && s.stack.is_empty()
    }

    fn count(s: &PublicSummary, name: &str) -> usize {
        s.battlefield.iter().filter(|p| p.name == name).count()
    }

    /// Lands, a Test Bolt, and a made-up Test Hoarder that is a creature (so
    /// that the Bolt removes it) with both of Mystic Remora's triggers.
    const UPKEEP_CARDS: &str = r#"
- name: Test Island
  types: Basic Land — Island
- name: Test Mountain
  types: Basic Land — Mountain
- name: Test Bolt
  cost: "{R}"
  types: Instant
  abilities:
    - spell:
        targets: [{ what: any }]
        effect: { deal_damage: { to: { target: 0 }, amount: 3 } }
- name: Test Hoarder
  cost: "{U}"
  types: Creature — Bear
  pt: [1, 1]
  abilities:
    - keyword: { cumulative_upkeep: [{ mana: "{1}" }] }
    - triggered:
        trigger: { cast: { by: opponent, spell: { not_types: [creature] } } }
        effect:
          unless:
            payer: triggering
            cost: [{ mana: "{4}" }]
            effect: { may: { draw: { who: you, amount: 1 } } }
"#;

    /// Plays until a trigger of the Test Hoarder is on top of the stack and
    /// the Hoarder has left the battlefield. P2 casts a Test Bolt at it,
    /// either with its upkeep trigger on the stack (`in_upkeep`) or with the
    /// trigger of a first Test Bolt, cast at P1, on the stack. Returns what
    /// [`departed_upkeep`] says then.
    fn departed_hoarder(in_upkeep: bool) -> Option<(String, u8)> {
        let cards = mettle_cards::defs::parse_synthetic(UPKEEP_CARDS, "test")
            .unwrap_or_else(|e| panic!("{e}"));
        let inputs: Vec<_> = cards.iter().map(mettle_library::from_synthetic).collect();
        let pool = mettle_core::CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}"));
        let gone = |s: &PublicSummary| {
            count(s, "Test Hoarder") == 0
                && s.stack
                    .last()
                    .is_some_and(|i| i.triggered && i.name == "Test Hoarder")
        };
        let g = play_pool(
            &std::sync::Arc::new(pool),
            [
                &["Test Island", "Test Hoarder", "Test Island"],
                &["Test Mountain", "Test Bolt"],
            ],
            |_, d, s| {
                if d.tag == "Priority" && gone(s) {
                    return None;
                }
                let has = count(s, "Test Hoarder") == 1;
                let option = match &d.detail {
                    DecisionDetail::Optional { kind, .. } if kind == "PayUnless" => {
                        starting(d, "Pay")
                    }
                    DecisionDetail::ChooseTarget { .. } => {
                        let bolts = s.stack.iter().filter(|i| i.name == "Test Bolt").count();
                        if in_upkeep || bolts > 1 {
                            starting(d, "Target Test Hoarder")
                        } else {
                            starting(d, "Target P1")
                        }
                    }
                    DecisionDetail::Priority { .. } if d.player == 0 && main_phase(d, s) => {
                        starting(d, "Play ")
                            .or_else(|| (!has).then(|| starting(d, "Cast Test Hoarder")).flatten())
                    }
                    DecisionDetail::Priority { .. } if d.player == 1 => {
                        let top = s.stack.last();
                        let trigger = top.is_some_and(|i| i.triggered && i.name == "Test Hoarder");
                        let bolt = if in_upkeep {
                            trigger && s.active == 0 && s.step == "Upkeep" && s.stack.len() == 1
                        } else if s.stack.is_empty() {
                            // With two Mountains, for both Bolts.
                            main_phase(d, s) && has && count(s, "Test Mountain") >= 2
                        } else {
                            trigger && s.stack.len() == 2 && s.active == 1
                        };
                        main_phase(d, s)
                            .then(|| starting(d, "Play "))
                            .flatten()
                            .or_else(|| bolt.then(|| starting(d, "Cast Test Bolt")).flatten())
                    }
                    _ => None,
                };
                Some(option.unwrap_or(0))
            },
        );
        assert!(gone(&PublicSummary::of_new(&g)));
        departed_upkeep(&g)
    }

    #[test] // CR 702.24a, CR 603.4: only the upkeep trigger is KD-23's
    fn only_a_departed_permanents_upkeep_trigger_is_named() {
        assert_eq!(departed_hoarder(true), Some(("Test Hoarder".to_owned(), 0)));
        assert_eq!(departed_hoarder(false), None);
    }

    /// What [`departed_tapped`] says and keeps in an E4g game of mettle-core
    /// alone: its answer and the source it last saw.
    type DepartedTapped = (
        Option<(String, u8, bool)>,
        Option<(mettle_core::ObjectId, bool, usize)>,
    );

    /// Plays an E4g game in which P1 taps its Test Strongbox for mana, so
    /// that it stays tapped (CR 502.3), and P2, once it can, returns it to
    /// P1's hand with a Test Channel Shoal while its draw-step trigger is on
    /// the stack. If `untap`, P1 casts a Test Reversal in response, which
    /// untaps the Strongbox before it leaves. [`departed_tapped`] is read at
    /// every decision, as the runner reads it at each decision both engines
    /// agree on; returns what it says once that trigger is on top of the
    /// stack with its source gone, and what it kept.
    fn departed_strongbox(untap: bool) -> DepartedTapped {
        let cards = crate::cards::card_sets_e4g().unwrap_or_else(|e| panic!("{e}"));
        let (mut said, mut seen) = (None, None);
        let (mut bounced, mut reversed) = (false, false);
        play_pool(
            &cards.new,
            [
                &[
                    "Test Island",
                    "Test Strongbox",
                    "Test Island",
                    "Test Reversal",
                ],
                &["Test Island", "Test Island", "Test Channel Shoal"],
            ],
            |g, d, s| {
                said = departed_tapped(g, g.events().len(), &mut seen);
                if said.is_some() {
                    return None;
                }
                let top = s.stack.last();
                let on_top = |name: &str, triggered: bool| {
                    top.is_some_and(|i| i.name == name && i.triggered == triggered)
                };
                let untapped = |p: u8, name: &str| {
                    s.battlefield
                        .iter()
                        .filter(|x| x.controller == p && x.name == name && !x.tapped)
                        .count()
                };
                let holds = |p: usize, name: &str| s.players[p].hand.iter().any(|c| c == name);
                let ready = untapped(1, "Test Island") >= 4
                    && holds(1, "Test Channel Shoal")
                    && (!untap || untapped(0, "Test Island") >= 2 && holds(0, "Test Reversal"));
                let option = match (&d.detail, d.player) {
                    (DecisionDetail::ChooseTarget { .. }, 1) => {
                        starting(d, "Target Test Strongbox")
                    }
                    (DecisionDetail::Priority { .. }, 0) if main_phase(d, s) => {
                        starting(d, "Play Test Island")
                            .or_else(|| {
                                (count(s, "Test Strongbox") == 0)
                                    .then(|| starting(d, "Cast Test Strongbox"))
                                    .flatten()
                            })
                            .or_else(|| starting(d, "Tap Test Strongbox"))
                    }
                    (DecisionDetail::Priority { .. }, 0)
                        if untap && !reversed && on_top("Test Channel Shoal", false) =>
                    {
                        reversed = true;
                        starting(d, "Cast Test Reversal")
                    }
                    (DecisionDetail::Priority { .. }, 1) if main_phase(d, s) => {
                        starting(d, "Play Test Island")
                    }
                    (DecisionDetail::Priority { .. }, 1)
                        if !bounced && ready && on_top("Test Strongbox", true) =>
                    {
                        bounced = true;
                        starting(d, "Activate Test Channel Shoal ability 2")
                    }
                    _ => None,
                };
                Some(option.unwrap_or(0))
            },
        );
        assert!(bounced && reversed == untap, "{bounced} {reversed}");
        (said, seen)
    }

    #[test] // CR 603.4, CR 608.2h: KD-29's fact (plan E4g, M8a-8)
    fn a_strongbox_untapped_before_it_left_is_not_named_tapped() {
        // Seen tapped with its draw-step trigger on top, and returned to its
        // owner's hand tapped.
        let (said, seen) = departed_strongbox(false);
        assert_eq!(said, Some(("Test Strongbox".to_owned(), 0, true)));
        assert!(seen.is_some_and(|(_, tapped, _)| tapped), "{seen:?}");
        // Seen tapped the same way, then untapped by the Reversal, which
        // resolved over the Shoal's ability with no decision between in which
        // the trigger was on top: the log's `Untapped` since says it left
        // untapped.
        let (said, seen) = departed_strongbox(true);
        assert_eq!(said, Some(("Test Strongbox".to_owned(), 0, false)));
        assert!(seen.is_some_and(|(_, tapped, _)| tapped), "{seen:?}");
    }

    #[test] // CR 702.26b, CR 707.2
    fn a_phased_out_copy_is_named_as_it_was_shown() {
        let mut before = None;
        let g = play_new(
            [
                &[
                    "Test Plains",
                    "Test Island",
                    "Test Swamp",
                    "Test Plains",
                    "Test Mourner",
                    "Test Mimic",
                    "Test Shelter",
                ],
                &["Test Mountain"],
            ],
            |g, d, s| {
                let mourners = count(s, "Test Mourner");
                if count(s, "Test Plains") == 0 && before.is_some() {
                    return None;
                }
                if s.stack.iter().any(|i| i.name == "Test Shelter") {
                    let then = g.state().zone(mettle_core::ZoneId::Battlefield).to_vec();
                    before = Some((then, s.clone(), g.events().len()));
                    return Some(0);
                }
                if d.tag == "ChooseCard" {
                    return starting(d, "Copy Test Mourner").or(Some(0));
                }
                if d.player != 0 || !main_phase(d, s) {
                    return Some(0);
                }
                starting(d, "Play ")
                    .or_else(|| {
                        (mourners == 0)
                            .then(|| starting(d, "Cast Test Mourner"))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 1)
                            .then(|| starting(d, "Cast Test Mimic"))
                            .flatten()
                    })
                    .or_else(|| {
                        (mourners == 2)
                            .then(|| starting(d, "Cast Test Shelter"))
                            .flatten()
                    })
                    .or(Some(0))
            },
        );
        let (then, seen, from) = before.unwrap_or_else(|| panic!("no Shelter"));
        let (_, gone) = phasing(&g, &phased_since(&g, from), &then, Some(&seen));
        let mourner = ("Test Mourner".to_owned(), 0, 0);
        assert_eq!(
            gone.iter().filter(|p| **p == mourner).count(),
            2,
            "{gone:?}"
        );
        assert!(gone.iter().all(|p| p.0 != "Test Mimic"), "{gone:?}");
    }

    /// An attachment that became unattached has no host, whatever the log
    /// last showed: no event says so (CR 704.5n).
    #[test] // CR 701.3a, CR 704.5n
    fn an_unattached_equipment_has_no_host() {
        let mut equipped = false;
        let g = play_new(
            [
                &[
                    "Test Mountain",
                    "Test Forest",
                    "Test Mountain",
                    "Test Forest",
                    "Test Bear",
                    "Test Sword",
                    "Test Bolt",
                ],
                &["Test Mountain"],
            ],
            |g, d, s| {
                let attached = g
                    .events()
                    .iter()
                    .any(|e| matches!(e, mettle_core::Event::Attached { .. }));
                equipped |= attached;
                let bear = count(s, "Test Bear") > 0;
                if equipped && !bear {
                    return None;
                }
                if d.tag == "ChooseTarget" {
                    return starting(d, "Target Test Bear").or(Some(0));
                }
                if d.player != 0 || !main_phase(d, s) {
                    return Some(0);
                }
                starting(d, "Play ")
                    .or_else(|| {
                        (!bear && !equipped)
                            .then(|| starting(d, "Cast Test Bear"))
                            .flatten()
                    })
                    .or_else(|| {
                        (count(s, "Test Sword") == 0)
                            .then(|| starting(d, "Cast Test Sword"))
                            .flatten()
                    })
                    .or_else(|| {
                        (bear && !equipped)
                            .then(|| starting(d, "Activate Test Sword"))
                            .flatten()
                    })
                    .or_else(|| equipped.then(|| starting(d, "Cast Test Bolt")).flatten())
                    .or(Some(0))
            },
        );
        assert_eq!(count(&PublicSummary::of_new(&g), "Test Sword"), 1);
        assert!(hosts(&g).is_empty(), "{:?}", hosts(&g));
    }

    #[test]
    fn setup_refusals_have_one_form_for_both_engines() {
        use kiln_engine::SetupError as O;
        use mettle_core::SetupError as N;
        let pairs = [
            (O::TooFewPlayers(1), N::TooFewPlayers(1)),
            (O::TooManyPlayers(9), N::TooManyPlayers(9)),
            (
                O::UnknownDef {
                    seat: 1,
                    def: kiln_engine::DefId(9),
                },
                N::UnknownDef {
                    seat: 1,
                    def: mettle_core::DefId(9),
                },
            ),
            (
                O::BadFirstPlayer(PlayerId(4)),
                N::BadFirstPlayer(PlayerId(4)),
            ),
        ];
        for (o, n) in &pairs {
            assert_eq!(old_setup_error(o), new_setup_error(n));
        }
        assert_ne!(
            old_setup_error(&O::TooFewPlayers(1)),
            new_setup_error(&N::TooManyPlayers(1))
        );
        assert_ne!(
            old_setup_error(&O::TooFewPlayers(1)),
            new_setup_error(&N::TooFewPlayers(0))
        );
    }

    #[test]
    fn a_decision_divergence_names_where_the_decisions_differ() {
        use crate::snapshot::DecisionDetail;
        let d = |id: u64, taken: u32| DecisionSnapshot {
            id,
            tag: "Mulligan".to_owned(),
            player: 0,
            decider: 0,
            cr: "103.5".to_owned(),
            labels: vec!["Keep".to_owned(), "Mulligan".to_owned()],
            detail: DecisionDetail::Mulligan {
                mulligans_taken: taken,
            },
        };
        let (a, b) = decision_text(Some(&d(3, 0)), Some(&d(3, 1)));
        assert_eq!(
            (a.as_str(), b.as_str()),
            (
                "decision 3: Mulligan for P1 by P1 (CR 103.5): Keep | Mulligan; differs at detail.Mulligan.mulligans_taken: 0",
                "decision 3: Mulligan for P1 by P1 (CR 103.5): Keep | Mulligan; differs at detail.Mulligan.mulligans_taken: 1"
            )
        );
        let (a, b) = decision_text(Some(&d(3, 0)), Some(&d(4, 0)));
        assert!(a.ends_with("differs at id: 3") && b.ends_with("differs at id: 4"));
        let (a, b) = decision_text(None, Some(&d(0, 0)));
        assert_eq!(a, "no decision");
        assert!(b.starts_with("decision 0: Mulligan"));
    }

    /// A 3-player spell game: everyone keeps, then P3 concedes while not
    /// deciding (CR 104.3a), and the AI streams play on.
    fn conceding_spec() -> GameSpec {
        GameSpec {
            players: 3,
            deck_size: 40,
            starting_life: 20,
            max_turns: 30,
            max_decisions: DEFAULT_MAX_DECISIONS,
            pass_permille: 300,
            keep_permille: 700,
            concede_permille: 0,
            checks: true,
            seed: 5,
            deck: DeckKind::Spells { land_permille: 450 },
            pilots: Pilots::Random,
            concede_other_permille: 0,
            game: 0,
        }
    }

    #[test] // Q55
    fn a_scripted_concede_seat_replays_to_the_same_report() {
        let cards = crate::cards::card_sets().unwrap_or_else(|e| panic!("{e}"));
        let spec = conceding_spec();
        let script = [
            Input::Choose(0),
            Input::Choose(0),
            Input::Choose(0),
            Input::Choose(0),
            Input::ConcedeSeat(2),
        ];
        let r = run_game(&cards, &spec, &script);
        assert!(r.divergence.is_none(), "{:?}", r.divergence);
        assert_eq!(r.inputs.get(..script.len()), Some(&script[..]));
        assert!(r.inputs.len() > script.len(), "the AI played on");
        let end = r.end.as_ref().unwrap_or_else(|| panic!("the game ends"));
        assert!(
            end.eliminations
                .iter()
                .any(|e| e.player == 2 && e.reason == "Conceded"),
            "{end:?}"
        );
        // The same script again, then every input as the script.
        assert_eq!(run_game(&cards, &spec, &script), r);
        assert_eq!(run_game(&cards, &spec, &r.inputs), r);
    }

    #[test]
    fn divergence_records_the_last_input_and_both_decisions() {
        let cards = crate::cards::card_sets().unwrap_or_else(|e| panic!("{e}"));
        // P3 concedes at the fifth decision, then the next decision gets an
        // option both engines refuse.
        let script = [
            Input::Choose(0),
            Input::Choose(0),
            Input::Choose(0),
            Input::Choose(0),
            Input::ConcedeSeat(2),
            Input::Choose(99),
        ];
        let r = run_game(&cards, &conceding_spec(), &script);
        let d = r
            .divergence
            .unwrap_or_else(|| panic!("option 99 is refused"));
        assert_eq!(
            (d.kind, d.decision, d.explained),
            (DivergenceKind::Decision, 4, None)
        );
        assert_eq!(d.last_input, Some(Input::Choose(99)));
        // A refused input leaves the decision pending in both engines: the
        // one it was given at.
        let previous = d
            .previous
            .unwrap_or_else(|| panic!("the decision option 99 was given at"));
        assert_eq!(d.old_decision.as_ref(), Some(&previous));
        assert_eq!(d.new_decision.as_ref(), Some(&previous));
        // Nor does it change the state: the state at `previous` is the one
        // at the divergence.
        assert!(d.previous_summary.is_some());
        assert_eq!(d.previous_summary, d.old_summary);

        // The starting player concedes at the first decision; the others'
        // mulligans are answered, and turn 1 shows KD-1 (a state
        // divergence): `previous` is the last mulligan, and both engines
        // have asked the same next decision since.
        let spec = GameSpec {
            deck: DeckKind::Lands,
            seed: 11,
            ..conceding_spec()
        };
        let r = run_game(&cards, &spec, &[Input::Concede]);
        let d = r.divergence.unwrap_or_else(|| panic!("KD-1"));
        assert_eq!(
            (d.kind, d.explained),
            (DivergenceKind::Summary, Some("KD-1"))
        );
        assert_eq!(r.inputs.first(), Some(&Input::Concede));
        assert!(matches!(d.last_input, Some(Input::Choose(_))));
        assert_eq!(d.last_input, r.inputs.last().copied());
        let previous = d.previous.unwrap_or_else(|| panic!("the last mulligan"));
        assert_eq!(previous.tag, "Mulligan");
        let old = d.old_decision.unwrap_or_else(|| panic!("an old decision"));
        assert!(old.id > previous.id, "{old:?}");
        // The state at the last mulligan, before turn 1 began.
        let before = d.previous_summary.unwrap_or_else(|| panic!("a state"));
        assert_eq!(before.turn, 0);
        assert_eq!(d.new_decision, Some(old), "equal at a state divergence");
    }

    #[test]
    fn the_difference_text_points_at_the_first_differing_place() {
        let summary = |hand: &[&str], tapped: bool| PublicSummary {
            turn: 3,
            active: 0,
            step: "Draw".to_owned(),
            players: vec![crate::snapshot::PlayerSummary {
                in_game: true,
                life: 20,
                hand: hand.iter().map(|s| (*s).to_owned()).collect(),
                library: vec!["Test Island".to_owned()],
                graveyard: Vec::new(),
                mana_pool: [0; 6],
                lands_played: 1,
                mulligans: 0,
            }],
            battlefield: vec![crate::snapshot::PermanentSummary {
                name: "Test Wastes".to_owned(),
                owner: 0,
                controller: 0,
                tapped,
                damage: 0,
                power: None,
                toughness: None,
                counters: Vec::new(),
                token: false,
                attacking: None,
                blocking: None,
            }],
            exile: Vec::new(),
            stack: Vec::new(),
            command: Vec::new(),
            commanders: Vec::new(),
        };
        let a = summary(&["Test Forest", "Test Plains"], false);
        assert_eq!(
            difference_text(&a, &summary(&["Test Forest", "Test Swamp"], false)),
            (
                "players[0].hand[1]: \"Test Plains\"".to_owned(),
                "players[0].hand[1]: \"Test Swamp\"".to_owned()
            )
        );
        assert_eq!(
            difference_text(&a, &summary(&["Test Forest"], false)),
            (
                "players[0].hand length: 2".to_owned(),
                "players[0].hand length: 1".to_owned()
            )
        );
        assert_eq!(
            difference_text(&a, &summary(&["Test Forest", "Test Plains"], true)),
            (
                "battlefield[0].tapped: false".to_owned(),
                "battlefield[0].tapped: true".to_owned()
            )
        );
    }

    #[test] // CR 614.1c, CR 119.4
    fn a_shock_land_question_is_counted_and_others_are_not() {
        // Test Toll asks an "if you do" as it enters too, but to pay 3 life.
        let yaml = r#"
- name: Test Shock
  types: Land
  abilities:
    - replacement:
        event: { would_enter: { this: true } }
        instead:
          if_does:
            who: you
            action: { pay: { who: you, cost: [{ pay_life: 2 }] } }
            then: { move: { what: { one: this }, to: battlefield } }
            otherwise: { move: { what: { one: this }, to: battlefield_tapped } }
- name: Test Toll
  types: Land
  abilities:
    - replacement:
        event: { would_enter: { this: true } }
        instead:
          if_does:
            who: you
            action: { pay: { who: you, cost: [{ pay_life: 3 }] } }
            then: { move: { what: { one: this }, to: battlefield } }
            otherwise: { move: { what: { one: this }, to: battlefield_tapped } }
"#;
        let cards = mettle_cards::defs::parse_synthetic(yaml, "shock.yaml")
            .unwrap_or_else(|e| panic!("{e}"));
        let mut old = kiln_engine::CardPool::new();
        for card in &cards {
            let ch = kiln_engine::card::synthetic(&card.name, None, &card.types, None);
            let def = kiln_engine::CardDef::new(ch, card.abilities.clone())
                .unwrap_or_else(|e| panic!("{e}"));
            old.try_add(def).unwrap_or_else(|e| panic!("{e}"));
        }
        let inputs: Vec<_> = cards.iter().map(mettle_library::from_synthetic).collect();
        let pool = mettle_core::CardPool::from_inputs(&inputs).unwrap_or_else(|e| panic!("{e}"));
        let pool = std::sync::Arc::new(pool);
        // Whether the first "if you do" of a game of `card` alone counts.
        let counted = |card: u32| -> bool {
            let deck = vec![mettle_core::DefId(card); 20];
            let mut g = mettle_core::Game::new(
                pool.clone(),
                &mettle_core::GameSetup {
                    rules: mettle_core::GameRules::default(),
                    options: mettle_core::GameOptions {
                        log_events: false,
                        limits: mettle_core::GameLimits::default(),
                    },
                    decks: vec![deck.clone(), deck],
                    seed: 7,
                    first_player: None,
                    commanders: Vec::new(),
                },
            )
            .unwrap_or_else(|e| panic!("{e:?}"));
            for _ in 0..40 {
                let Some(d) = DecisionSnapshot::of_new(&g) else {
                    break;
                };
                if d.tag == "Optional" {
                    return is_shock_question(&old, &g);
                }
                assert!(!is_shock_question(&old, &g));
                let play = d.labels.iter().position(|l| l.starts_with("Play "));
                let option = u32::try_from(play.unwrap_or(0)).unwrap_or(0);
                g.apply_option(option).unwrap_or_else(|e| panic!("{e:?}"));
            }
            panic!("no \"if you do\" was asked");
        };
        assert!(counted(0), "Test Shock");
        assert!(!counted(1), "Test Toll");
    }

    /// The first priority of P1's own main phase, its stack empty, at which
    /// `ready` holds of its untapped permanents' names and its hand's, in an
    /// E4h game of the old engine alone: P1's 40 cards cycle through `cycle`,
    /// P2's are Test Swamps. Until then P1 plays `lands`, in that order of
    /// preference, pays 2 life for a
    /// shockland, and passes; the first seed that gets there is taken.
    fn old_game_where(
        cycle: &[&str],
        lands: &[&str],
        ready: impl Fn(&[String], &[String]) -> bool,
    ) -> kiln_engine::Game {
        let cards = crate::cards::card_sets_e4h().unwrap_or_else(|e| panic!("{e}"));
        let deck = |cycle: &[&str]| -> Vec<kiln_engine::DefId> {
            (0..40)
                .map(|i| {
                    let name = cycle[i % cycle.len()];
                    let new = cards
                        .new
                        .by_name(name)
                        .unwrap_or_else(|| panic!("no {name}"));
                    cards.old_ids[new.0 as usize]
                })
                .collect()
        };
        for seed in 0..200 {
            let mut g = kiln_engine::Game::new(
                cards.old.clone(),
                &kiln_engine::GameSetup {
                    rules: kiln_engine::GameRules {
                        starting_life: 20,
                        starting_hand_size: 7,
                        max_hand_size: 7,
                        turn_limit: Some(20),
                        log_events: true,
                    },
                    decks: vec![deck(cycle), deck(&["Test Swamp"])],
                    seed,
                    first_player: None,
                    commanders: Vec::new(),
                },
            )
            .unwrap_or_else(|e| panic!("{e:?}"));
            while let Some(d) = DecisionSnapshot::of_old(&g) {
                let s = PublicSummary::of_old(&g);
                let own_main = d.player == 0
                    && d.tag == "Priority"
                    && s.active == 0
                    && s.step.ends_with("Main")
                    && s.stack.is_empty();
                let untapped: Vec<String> = s
                    .battlefield
                    .iter()
                    .filter(|p| p.controller == 0 && !p.tapped)
                    .map(|p| p.name.clone())
                    .collect();
                let hand: Vec<String> = g
                    .objects_in(kiln_engine::ZoneId::Hand(PlayerId(0)))
                    .iter()
                    .filter_map(|id| g.object(*id))
                    .map(|o| g.card_pool().get(o.def).name.clone())
                    .collect();
                if own_main && ready(&untapped, &hand) {
                    return g;
                }
                let option = if own_main {
                    lands.iter().find_map(|l| {
                        let has = s.battlefield.iter().any(|p| p.name == *l);
                        // One of each but the last, the basic to repeat.
                        (!has || Some(l) == lands.last())
                            .then(|| starting(&d, &format!("Play {l}")))
                            .flatten()
                    })
                } else if d.player == 0 {
                    starting(&d, "Yes")
                } else {
                    None
                };
                g.apply_option(option.unwrap_or(0))
                    .unwrap_or_else(|e| panic!("{e:?}"));
            }
        }
        panic!("no seed reaches it")
    }

    fn times(names: &[String], name: &str) -> usize {
        names.iter().filter(|n| *n == name).count()
    }

    /// The option of the old game `g`'s pending decision labelled `label`.
    fn old_option(g: &kiln_engine::Game, label: &str) -> usize {
        let d = DecisionSnapshot::of_old(g).unwrap_or_else(|| panic!("the game ended"));
        d.labels
            .iter()
            .position(|l| l == label)
            .unwrap_or_else(|| panic!("no {label:?}: {:?}", d.labels))
    }

    /// [`land_bound`] of the option `label`, the permanent being `name`.
    fn bound_to(g: &kiln_engine::Game, name: &str, label: &str) -> bool {
        let at = g
            .objects_in(kiln_engine::ZoneId::Battlefield)
            .iter()
            .position(|id| {
                g.object(*id)
                    .is_some_and(|o| g.card_pool().get(o.def).name == name)
            })
            .unwrap_or_else(|| panic!("no {name}"));
        land_bound(g, at)[old_option(g, label)]
    }

    #[test] // CR 118.9, CR 601.2b, CR 601.2h: each way to pay a cost
    fn a_spell_with_an_alternative_cost_is_not_the_lands() {
        // Test Will costs {3}{U}{U}, or 1 life and a blue card exiled from
        // hand. With one Test Island, three Test Mountains and a Test Shock
        // Grave untapped, its mana cost needs the Shock Grave for the second
        // {U}; a Test Petal of P1's is on the stack for it to target.
        let game = |blue_cards: usize| {
            let mut g = old_game_where(
                &[
                    "Test Shock Grave",
                    "Test Mountain",
                    "Test Will",
                    "Test Island",
                    "Test Petal",
                    "Test Mountain",
                    "Test Probe",
                    "Test Mountain",
                ],
                &["Test Shock Grave", "Test Island", "Test Mountain"],
                |untapped, hand| {
                    times(untapped, "Test Shock Grave") == 1
                        && times(untapped, "Test Island") == 1
                        && times(untapped, "Test Mountain") >= 3
                        && times(hand, "Test Petal") >= 1
                        && times(hand, "Test Will") == 1
                        && times(hand, "Test Will") + times(hand, "Test Probe") == blue_cards
                },
            );
            let petal = old_option(&g, "Cast Test Petal");
            g.apply_option(u32::try_from(petal).unwrap_or_else(|e| panic!("{e}")))
                .unwrap_or_else(|e| panic!("{e:?}"));
            g
        };
        // With another blue card the alternative cost needs no land.
        assert!(!bound_to(&game(2), "Test Shock Grave", "Cast Test Will"));
        // Without one there is only the mana cost, which needs it.
        assert!(bound_to(&game(1), "Test Shock Grave", "Cast Test Will"));
    }

    #[test] // CR 107.4e, CR 601.2b, CR 601.2h: each way to pay a symbol
    fn a_hybrid_symbol_needs_the_permanent_only_if_both_ways_do() {
        // Test Flare costs {R/G}. P1's Test Brass, which adds any color, is
        // its only source of either beside its Test Islands; with a Test
        // Mountain the {R} way needs no Brass.
        let game = |mountain: bool| {
            let (lands, fourth): (&[&str], &str) = if mountain {
                (
                    &["Test Brass", "Test Mountain", "Test Island"],
                    "Test Mountain",
                )
            } else {
                (&["Test Brass", "Test Island"], "Test Island")
            };
            let cycle = ["Test Island", "Test Brass", "Test Flare", fourth];
            old_game_where(&cycle, lands, |untapped, hand| {
                times(untapped, "Test Brass") == 1
                    && times(hand, "Test Flare") >= 1
                    && (!mountain || times(untapped, "Test Mountain") >= 1)
            })
        };
        assert!(bound_to(&game(false), "Test Brass", "Cast Test Flare"));
        assert!(!bound_to(&game(true), "Test Brass", "Cast Test Flare"));
    }
}
