//! Shared helpers for the known-difference tests (plan E4b, decided 20):
//! builders of states, decisions and divergences, the old engine's game
//! played alone, and the steering of a game by a [`Plan`] or a pilot.

#![allow(
    dead_code,
    reason = "each test binary uses a different part of these helpers"
)]

use mettle_parity::cards::CardSets;
use mettle_parity::decks::{
    e3_deck, e3b_deck, e3b_rod_deck, e4a_deck, e4b_deck, e4c_deck, e4d_deck, e4e_deck,
};
use mettle_parity::known::explain;
use mettle_parity::run::{
    DEFAULT_MAX_DECISIONS, DeckKind, Divergence, DivergenceKind, GameSpec, Input, Pilots,
};
use mettle_parity::snapshot::{
    DecisionDetail, DecisionSnapshot, ObjRef, PermanentSummary, PlanSnapshot, PlayerSummary,
    PublicSummary, StackSummary,
};
use mettle_types::PlayerId;

pub fn summary(turn: u32, active: u8, in_game: [bool; 3]) -> PublicSummary {
    PublicSummary {
        turn,
        active,
        step: "Upkeep".to_owned(),
        players: in_game
            .iter()
            .map(|g| PlayerSummary {
                in_game: *g,
                life: 20,
                hand: Vec::new(),
                library: Vec::new(),
                graveyard: Vec::new(),
                mana_pool: [0; 6],
                lands_played: 0,
                mulligans: 0,
            })
            .collect(),
        battlefield: Vec::new(),
        exile: Vec::new(),
        stack: Vec::new(),
        command: Vec::new(),
        commanders: Vec::new(),
    }
}

/// A permanent of `owner`'s that it controls, untapped, with nothing on it
/// and in no combat; a noncreature (no power or toughness).
pub fn permanent(name: &str, owner: u8) -> PermanentSummary {
    PermanentSummary {
        name: name.to_owned(),
        owner,
        controller: owner,
        tapped: false,
        damage: 0,
        power: None,
        toughness: None,
        counters: Vec::new(),
        token: false,
        attacking: None,
        blocking: None,
    }
}

/// A creature of `owner`'s with this power and toughness.
pub fn creature(name: &str, owner: u8, power: i32, toughness: i32) -> PermanentSummary {
    PermanentSummary {
        power: Some(power),
        toughness: Some(toughness),
        ..permanent(name, owner)
    }
}

pub fn divergence(kind: DivergenceKind, old: PublicSummary, new: PublicSummary) -> Divergence {
    Divergence {
        kind,
        decision: 3,
        turn: old.turn,
        step: old.step.clone(),
        old: String::new(),
        new: String::new(),
        old_summary: Some(old),
        new_summary: Some(new),
        old_events: Vec::new(),
        new_events: Vec::new(),
        explained: None,
        last_input: None,
        previous: None,
        previous_summary: None,
        old_decision: None,
        new_decision: None,
        new_unpaired_first_strikers: 0,
        new_declared_attackers: false,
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

pub fn decision(id: u64, tag: &str, player: u8, detail: DecisionDetail) -> DecisionSnapshot {
    DecisionSnapshot {
        id,
        tag: tag.to_owned(),
        player,
        decider: player,
        cr: String::new(),
        labels: Vec::new(),
        detail,
    }
}

pub fn obj(name: &str, zone: &str, index: usize) -> ObjRef {
    ObjRef {
        name: name.to_owned(),
        zone: zone.to_owned(),
        index,
    }
}

pub fn priority(id: u64, player: u8) -> DecisionSnapshot {
    let detail = DecisionDetail::Priority {
        actions: Vec::new(),
    };
    decision(id, "Priority", player, detail)
}

pub fn spell(name: &str, controller: u8) -> StackSummary {
    StackSummary {
        name: name.into(),
        controller,
        targets: Vec::new(),
        ability: None,
        triggered: false,
        modes: Vec::new(),
    }
}

/// A 40-card deck cycling through `cycle` (names of `cards`' pool).
pub fn deck(cards: &CardSets, cycle: &[&str]) -> Vec<u32> {
    let ids: Vec<u32> = cycle
        .iter()
        .map(|n| {
            cards
                .new
                .by_name(n)
                .map_or_else(|| panic!("no {n:?} in the pool"), |d| d.0)
        })
        .collect();
    (0..40).map(|i| ids[i % ids.len()]).collect()
}

/// `d` changed by `change`, which no known difference may explain.
#[track_caller]
pub fn refused_from(d: &Divergence, change: impl Fn(&mut Divergence)) {
    let mut d = d.clone();
    change(&mut d);
    assert_eq!(explain(&d), None, "{d:#?}");
}

/// The label both engines give `plan`: the sources it taps, then the mana it
/// takes from the pool.
pub fn plan_label(plan: &PlanSnapshot) -> String {
    let mut parts: Vec<String> = plan.activations.iter().map(|a| a.0.name.clone()).collect();
    let produced: u32 = plan
        .activations
        .iter()
        .map(|a| a.2.iter().map(|n| u32::from(*n)).sum::<u32>())
        .sum();
    let from_pool = plan.spend.iter().sum::<u32>().saturating_sub(produced);
    if from_pool > 0 {
        parts.push(format!("{from_pool} from pool"));
    }
    format!("Pay with {}", parts.join(", "))
}

/// A 3-player game of E3a decks with random pilots, where only the script
/// concedes.
pub fn e3_spec(seed: u64) -> GameSpec {
    GameSpec {
        players: 3,
        deck_size: 40,
        starting_life: 20,
        max_turns: 40,
        max_decisions: DEFAULT_MAX_DECISIONS,
        pass_permille: 300,
        keep_permille: 700,
        concede_permille: 0,
        checks: true,
        seed,
        deck: DeckKind::E3 { land_permille: 400 },
        pilots: Pilots::Random,
        concede_other_permille: 0,
        game: 0,
    }
}

/// The decks of `spec`'s E3a, E3b, E4a or E4b game, in new DefIds.
pub fn spec_decks(spec: &GameSpec) -> Vec<Vec<u32>> {
    (0..spec.players)
        .map(|seat| match spec.deck {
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
            _ => panic!("an E3a, E3b, E4a, E4b, E4c, E4d or E4e game"),
        })
        .collect()
}

/// `spec`'s E3a, E3b, E4a or E4b game on the old engine alone, before any
/// input.
pub fn old_game(cards: &CardSets, spec: &GameSpec) -> kiln_engine::Game {
    old_game_with(cards, spec, &spec_decks(spec))
}

/// `spec`'s game with these decks (new DefIds) on the old engine alone,
/// before any input.
pub fn old_game_with(cards: &CardSets, spec: &GameSpec, decks: &[Vec<u32>]) -> kiln_engine::Game {
    old_commander_game(cards, spec, decks, &[])
}

/// [`old_game_with`] with each seat's commanders (new DefIds).
pub fn old_commander_game(
    cards: &CardSets,
    spec: &GameSpec,
    decks: &[Vec<u32>],
    commanders: &[Vec<u32>],
) -> kiln_engine::Game {
    let old = |deck: &Vec<u32>| deck.iter().map(|i| cards.old_ids[*i as usize]).collect();
    let decks = decks.iter().map(old).collect();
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
            decks,
            seed: spec.seed,
            first_player: None,
            commanders: commanders.iter().map(old).collect(),
        },
    )
    .unwrap_or_else(|e| panic!("{e:?}"))
}

/// The old engine's decision before each of `inputs` and the seats in the
/// game then, replaying `spec`'s E3a, E3b, E4a or E4b game on the old engine
/// alone.
pub fn old_decisions(
    cards: &CardSets,
    spec: &GameSpec,
    inputs: &[Input],
) -> Vec<(DecisionSnapshot, Vec<u8>)> {
    let mut g = old_game(cards, spec);
    let mut out = Vec::new();
    for input in inputs {
        let Some(d) = DecisionSnapshot::of_old(&g) else {
            break;
        };
        let seats = (0..spec.players)
            .filter_map(|s| u8::try_from(s).ok())
            .filter(|s| g.player_state(PlayerId(*s)).in_game())
            .collect();
        match *input {
            Input::Choose(o) => g.apply_option(o).unwrap_or_else(|e| panic!("{e:?}")),
            Input::Concede => assert!(g.concede(PlayerId(d.player))),
            Input::ConcedeSeat(p) => assert!(g.concede(PlayerId(p))),
        }
        out.push((d, seats));
    }
    out
}

/// How every seat of a [`steered`] game plays: it plays a land when it can
/// and casts the first of `casts` it can in its own main phases; the
/// creatures `attacks(seat, name)` allows attack (each the player at its
/// place on the battlefield, modulo the players it may attack); a creature
/// blocks the first attacker `blocks(state, blocker, attacker)` allows; and
/// at a
/// priority with an empty stack where `bolt_when` holds, Test Bolt is cast
/// at the first target whose label starts with `Target {bolt_at}`.
/// Everything else is the first option: a pass, no attack, no block, the
/// first plan of payment.
pub struct Plan<'a> {
    pub casts: &'a [&'a str],
    pub attacks: fn(u8, &str) -> bool,
    pub blocks: fn(&PublicSummary, &str, &str) -> bool,
    pub bolt_when: fn(&PublicSummary) -> bool,
    pub bolt_at: &'a str,
}

/// The first option of `d` whose label starts with `prefix`.
pub fn labelled(d: &DecisionSnapshot, prefix: &str) -> Option<u32> {
    d.labels
        .iter()
        .position(|l| l.starts_with(prefix))
        .and_then(|i| u32::try_from(i).ok())
}

/// The option `plan` takes at `d`, the state being `s`.
pub fn steer(plan: &Plan, d: &DecisionSnapshot, s: &PublicSummary) -> u32 {
    let at = |i: usize| u32::try_from(i).unwrap_or(0);
    match &d.detail {
        DecisionDetail::Priority { .. } if s.stack.is_empty() => {
            let own_main = s.active == d.player && s.step.ends_with("Main");
            let bolt = (plan.bolt_when)(s).then(|| labelled(d, "Cast Test Bolt"));
            let land = own_main.then(|| labelled(d, "Play "));
            let cast = own_main.then(|| {
                plan.casts
                    .iter()
                    .find_map(|c| labelled(d, &format!("Cast {c}")))
            });
            [bolt, land, cast]
                .into_iter()
                .find_map(Option::flatten)
                .unwrap_or(0)
        }
        DecisionDetail::DeclareAttacker { creature, targets } => {
            let players: Vec<usize> = (0..targets.len())
                .filter(|i| targets[*i].is_some())
                .collect();
            if (plan.attacks)(d.player, &creature.name) && !players.is_empty() {
                at(players[creature.index % players.len()])
            } else {
                targets.iter().position(Option::is_none).map_or(0, at)
            }
        }
        DecisionDetail::DeclareBlocker {
            creature,
            attackers,
        } => attackers
            .iter()
            .position(|a| {
                a.as_ref()
                    .is_some_and(|a| (plan.blocks)(s, &creature.name, &a.name))
            })
            .or_else(|| attackers.iter().position(Option::is_none))
            .map_or(0, at),
        DecisionDetail::ChooseTarget { spell, .. } if spell.name == "Test Bolt" => {
            labelled(d, &format!("Target {}", plan.bolt_at)).unwrap_or(0)
        }
        _ => 0,
    }
}

/// `spec`'s game played by `plan` on the old engine alone, to its end: each
/// decision, the state then and the input given.
pub fn steered(
    cards: &CardSets,
    spec: &GameSpec,
    plan: &Plan,
) -> Vec<(DecisionSnapshot, PublicSummary, Input)> {
    piloted(cards, spec, &spec_decks(spec), |d, s| {
        Input::Choose(steer(plan, d, s))
    })
}

/// `spec`'s game with these decks played by `pilot` on the old engine
/// alone, to its end: each decision, the state then and the input given,
/// a concession (CR 104.3a) included.
pub fn piloted(
    cards: &CardSets,
    spec: &GameSpec,
    decks: &[Vec<u32>],
    pilot: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Input,
) -> Vec<(DecisionSnapshot, PublicSummary, Input)> {
    pilot_to_end(old_game_with(cards, spec, decks), pilot)
}

/// [`piloted`] from the start of `g`.
pub fn pilot_to_end(
    mut g: kiln_engine::Game,
    mut pilot: impl FnMut(&DecisionSnapshot, &PublicSummary) -> Input,
) -> Vec<(DecisionSnapshot, PublicSummary, Input)> {
    let mut out = Vec::new();
    while let Some(d) = DecisionSnapshot::of_old(&g) {
        let s = PublicSummary::of_old(&g);
        let input = pilot(&d, &s);
        match input {
            Input::Choose(o) => g.apply_option(o).unwrap_or_else(|e| panic!("{e:?}")),
            Input::Concede => assert!(g.concede(PlayerId(d.player))),
            Input::ConcedeSeat(p) => assert!(g.concede(PlayerId(p))),
        }
        out.push((d, s, input));
    }
    out
}

/// The inputs of a [`steered`] or [`piloted`] game.
pub fn script_of(trace: &[(DecisionSnapshot, PublicSummary, Input)]) -> Vec<Input> {
    trace.iter().map(|(_, _, i)| *i).collect()
}
