//! Sets of comparison games: configurations, the smoke set, and running them
//! in parallel with results that do not depend on the number of threads.

use std::collections::BTreeMap;

use kiln_engine::rng::{game_seed, splitmix64};
use rayon::prelude::*;
use serde::Serialize;

use crate::cards::CardSets;
use crate::run::{DEFAULT_MAX_DECISIONS, DeckKind, GameReport, GameSpec, Pilots, run_game};
use crate::snapshot::EndSnapshot;

/// `games` games that share their settings; game `i` gets its own seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Config {
    pub name: String,
    pub players: usize,
    pub deck_size: usize,
    pub starting_life: i64,
    pub max_turns: u32,
    /// Decisions after which a game stops as capped ([`GameSpec::max_decisions`]).
    pub max_decisions: u64,
    pub pass_permille: u64,
    pub keep_permille: u64,
    pub concede_permille: u64,
    /// Run mettle-core's invariants and view audits in every game.
    pub checks: bool,
    pub games: u64,
    pub seed: u64,
    /// The number of the first game: game `index` is game `first_game +
    /// index` of the full set (so a single game picked out keeps its seed).
    pub first_game: u64,
    pub deck: DeckKind,
    pub pilots: Pilots,
    pub concede_other_permille: u64,
}

impl Config {
    /// Game `index` of this configuration.
    pub fn spec(&self, index: u64) -> GameSpec {
        GameSpec {
            players: self.players,
            deck_size: self.deck_size,
            starting_life: self.starting_life,
            max_turns: self.max_turns,
            max_decisions: self.max_decisions,
            pass_permille: self.pass_permille,
            keep_permille: self.keep_permille,
            concede_permille: self.concede_permille,
            checks: self.checks,
            seed: game_seed(self.seed, self.first_game + index),
            deck: self.deck,
            pilots: self.pilots,
            concede_other_permille: self.concede_other_permille,
            game: self.first_game + index,
        }
    }
}

/// One game of a suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameEntry {
    pub config: String,
    pub index: u64,
    pub report: GameReport,
}

/// Every game, in configuration order and, within one, by game number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SuiteReport {
    pub games: Vec<GameEntry>,
}

impl SuiteReport {
    /// Decisions answered in all games.
    pub fn decisions(&self) -> u64 {
        self.games.iter().map(|g| g.report.decisions).sum()
    }

    /// Decisions answered, by kind.
    pub fn tags(&self) -> BTreeMap<String, u64> {
        let mut out = BTreeMap::new();
        for g in &self.games {
            for (tag, n) in &g.report.tags {
                *out.entry(tag.clone()).or_default() += n;
            }
        }
        out
    }

    /// Games by kind of result: `win`, `draw`, `aborted {reason:?}`, or
    /// `none` for a game that did not end.
    pub fn results(&self) -> BTreeMap<String, u64> {
        let mut out = BTreeMap::new();
        for g in &self.games {
            *out.entry(result_kind(g.report.end.as_ref())).or_default() += 1;
        }
        out
    }

    /// Players eliminated, by reason.
    pub fn eliminations(&self) -> BTreeMap<String, u64> {
        let mut out = BTreeMap::new();
        for e in self.games.iter().filter_map(|g| g.report.end.as_ref()) {
            for x in &e.eliminations {
                *out.entry(x.reason.clone()).or_default() += 1;
            }
        }
        out
    }

    /// Games stopped by a divergence that a known difference explains.
    pub fn explained(&self) -> usize {
        self.stopped(true)
    }

    /// Games stopped by a divergence that nothing explains.
    pub fn unexplained(&self) -> usize {
        self.stopped(false)
    }

    fn stopped(&self, explained: bool) -> usize {
        self.games
            .iter()
            .filter_map(|g| g.report.divergence.as_ref())
            .filter(|d| d.explained.is_some() == explained)
            .count()
    }

    /// Games stopped by the decision cap with no divergence
    /// ([`GameSpec::max_decisions`]). They pass, but the report lists them.
    pub fn capped(&self) -> usize {
        self.games
            .iter()
            .filter(|g| g.report.end.as_ref().is_some_and(EndSnapshot::is_capped))
            .count()
    }
}

/// The kind of a result string (see [`EndSnapshot`]): its first word, and the
/// reason too for an aborted game.
fn result_kind(end: Option<&EndSnapshot>) -> String {
    let Some(end) = end else {
        return "none".to_owned();
    };
    let r = end.result.as_str();
    match r.strip_prefix("aborted ") {
        Some(rest) => format!("aborted {}", rest.split(" turn ").next().unwrap_or(rest)),
        None => r.split(' ').next().unwrap_or(r).to_owned(),
    }
}

/// A quick set that reaches every E1 decision and every kind of ending: 60
/// cards with a turn limit (aborted games, cleanup discards), 40 cards played
/// out (wins by decking), always taking mulligans, and 5-card decks (every
/// player draws from an empty library at once: draws). Configuration `i`
/// gets the seed `splitmix64(0x2026_1209 ^ i)`.
pub fn smoke() -> Vec<Config> {
    // (deck label, players, deck size, life, turn limit, pass, keep, concede, games)
    let mut rows = Vec::new();
    for players in [2, 4] {
        for pass in [500, 950] {
            rows.push(("s60", players, 60, 20, 30, pass, 500, 0, 2));
        }
    }
    for players in [2, 4] {
        for pass in [500, 950] {
            rows.push(("c40", players, 40, 20, 200, pass, 500, 0, 2));
        }
    }
    for players in [2, 4] {
        rows.push(("s60", players, 60, 20, 30, 800, 0, 0, 1));
    }
    for players in [2, 3] {
        rows.push(("t5", players, 5, 20, 10, 500, 850, 0, 1));
    }
    for players in [2, 4] {
        rows.push(("s60", players, 60, 20, 30, 500, 700, 5, 2));
    }
    rows.into_iter()
        .enumerate()
        .map(
            |(
                i,
                (deck, players, deck_size, starting_life, max_turns, pass, keep, concede, games),
            )| Config {
                name: if concede == 0 {
                    format!("p{players}-{deck}-pass{pass}-keep{keep}")
                } else {
                    format!("p{players}-{deck}-pass{pass}-keep{keep}-concede{concede}")
                },
                players,
                deck_size,
                starting_life,
                max_turns,
                max_decisions: DEFAULT_MAX_DECISIONS,
                pass_permille: pass,
                keep_permille: keep,
                concede_permille: concede,
                checks: true,
                games,
                seed: splitmix64(0x2026_1209 ^ i as u64),
                first_game: 0,
                deck: DeckKind::Lands,
                pilots: Pilots::Random,
                concede_other_permille: 0,
            },
        )
        .collect()
}

/// The E1 gate: 80 configurations, 3,740 lands-only games. `x100` is the size
/// of a Commander game (100 cards, 40 life) without commander objects. Every
/// configuration has `checks` on; configuration `i` gets the seed
/// `splitmix64(0x2026_1209 ^ i)`.
pub fn e1() -> Vec<Config> {
    /// (label, deck size, life, turn limit)
    const DECKS: [(&str, usize, i64, u32); 3] = [
        ("c40", 40, 20, 200),
        ("x100", 100, 40, 500),
        ("s60", 60, 20, 30),
    ];
    // (label, players, deck size, life, turn limit, pass, keep, concede, games)
    type Row = (&'static str, usize, usize, i64, u32, u64, u64, u64, u64);
    let mut rows: Vec<Row> = Vec::new();
    for players in 2..=5 {
        for (deck, size, life, limit) in DECKS {
            for pass in [500, 800, 950] {
                for concede in [0, 2] {
                    rows.push((deck, players, size, life, limit, pass, 700, concede, 50));
                }
            }
        }
    }
    for players in 2..=5 {
        rows.push(("t5", players, 5, 20, 10, 500, 850, 0, 10));
    }
    for players in 2..=5 {
        rows.push(("c40", players, 40, 20, 200, 800, 0, 0, 25));
    }
    rows.into_iter()
        .enumerate()
        .map(
            |(i, (deck, players, deck_size, life, turns, pass, keep, concede, games))| Config {
                name: format!("p{players}-{deck}-pass{pass}-keep{keep}-concede{concede}"),
                players,
                deck_size,
                starting_life: life,
                max_turns: turns,
                max_decisions: DEFAULT_MAX_DECISIONS,
                pass_permille: pass,
                keep_permille: keep,
                concede_permille: concede,
                checks: true,
                games,
                seed: splitmix64(0x2026_1209 ^ i as u64),
                first_game: 0,
                deck: DeckKind::Lands,
                pilots: Pilots::Random,
                concede_other_permille: 0,
            },
        )
        .collect()
}

/// One row of an E2 suite.
struct E2Row {
    name: String,
    players: usize,
    deck_size: usize,
    life: i64,
    turns: u32,
    land: u64,
    pass: u64,
    keep: u64,
    concede: u64,
    pilots: Pilots,
    games: u64,
}

/// Configurations from rows: configuration `i` gets the seed
/// `splitmix64(seed ^ i)`, `checks` on, the decision cap `max_decisions`
/// ([`GameSpec::max_decisions`]), and the decks `deck` makes from the row's
/// share of lands.
fn spell_configs(
    rows: Vec<E2Row>,
    seed: u64,
    max_decisions: u64,
    deck: fn(u64) -> DeckKind,
) -> Vec<Config> {
    rows.into_iter()
        .enumerate()
        .map(|(i, r)| Config {
            name: r.name,
            players: r.players,
            deck_size: r.deck_size,
            starting_life: r.life,
            max_turns: r.turns,
            max_decisions,
            pass_permille: r.pass,
            keep_permille: r.keep,
            concede_permille: r.concede,
            checks: true,
            games: r.games,
            seed: splitmix64(seed ^ i as u64),
            first_game: 0,
            deck: deck(r.land),
            pilots: r.pilots,
            concede_other_permille: r.concede,
        })
        .collect()
}

/// The E2 gate: 84 configurations, 3,460 games with spell decks (lands and the
/// seven other E2 cards). `x100` is the size of a Commander game (100 cards,
/// 40 life) without commander objects. Random-AI games vary the share of lands,
/// the pass and concession rates; greedy games use [`Pilots::Greedy`] for
/// every seat; `t10` decks of 10 cards end by decking. Every concession rate
/// applies to the deciding player and to the other players alike.
/// Configuration `i` gets the seed `splitmix64(0x2026_1210 ^ i)`.
pub fn e2() -> Vec<Config> {
    spell_configs(
        e2_rows(),
        0x2026_1210,
        DEFAULT_MAX_DECISIONS,
        |land_permille| DeckKind::Spells { land_permille },
    )
}

/// The E3a gate: E2's 84 rows with E3 decks; seeds splitmix64(0x2026_E3A0 ^ i).
/// The decks hold lands and the 38 other E3a cards ([`DeckKind::E3`]), so
/// the suite needs [`crate::cards::card_sets_e3`]: 3,460 games.
pub fn e3() -> Vec<Config> {
    spell_configs(
        e2_rows(),
        0x2026_E3A0,
        DEFAULT_MAX_DECISIONS,
        |land_permille| DeckKind::E3 { land_permille },
    )
}

/// The E3b gate: E2's 84 rows with E3b decks; seeds splitmix64(0x2026_E3B0 ^ i).
/// The decks hold lands and the 50 other E3b cards ([`DeckKind::E3b`]), so
/// the suite needs [`crate::cards::card_sets_e3b`]: 3,460 games.
pub fn e3b() -> Vec<Config> {
    spell_configs(
        e2_rows(),
        0x2026_E3B0,
        DEFAULT_MAX_DECISIONS,
        |land_permille| DeckKind::E3b { land_permille },
    )
}

/// The E4a gate: E2's 84 rows with E4a decks; seeds splitmix64(0x2026_E4A0 ^ i).
/// The decks hold lands and the 80 other E4a cards ([`DeckKind::E4a`]), so
/// the suite needs [`crate::cards::card_sets_e4a`]: 3,460 games.
pub fn e4a() -> Vec<Config> {
    spell_configs(
        e2_rows(),
        0x2026_E4A0,
        DEFAULT_MAX_DECISIONS,
        |land_permille| DeckKind::E4a { land_permille },
    )
}

/// The decision cap of [`e4b`]'s rows. One of its games is Test Mirror's
/// endless chain, whose every decision costs more as its stack grows: at
/// [`DEFAULT_MAX_DECISIONS`] that one game took most of an 813 s gate, at
/// this cap the gate takes about 283 s. The longest game there that ends
/// takes 11,945 decisions (plan E4b, Task 10).
pub const E4B_MAX_DECISIONS: u64 = 30_000;

/// The E4b gate: E2's 84 rows with E4b decks; seeds splitmix64(0x2026_E4B0 ^ i),
/// and the decision cap [`E4B_MAX_DECISIONS`]. The decks hold lands and the
/// 98 other E4b cards ([`DeckKind::E4b`]), so the suite needs
/// [`crate::cards::card_sets_e4b`]: 3,460 games.
pub fn e4b() -> Vec<Config> {
    spell_configs(e2_rows(), 0x2026_E4B0, E4B_MAX_DECISIONS, |land_permille| {
        DeckKind::E4b { land_permille }
    })
}

/// The decision cap of [`e4c`]'s rows: [`E4B_MAX_DECISIONS`], as its decks
/// keep the E4b cards and with them Test Mirror's endless chain (plan E4c,
/// Task 9).
pub const E4C_MAX_DECISIONS: u64 = E4B_MAX_DECISIONS;

/// The E4c gate: E2's 84 rows with E4c decks; seeds splitmix64(0x2026_E4C0 ^ i),
/// and the decision cap [`E4C_MAX_DECISIONS`]. The decks hold lands (E3b's
/// and Test Tapland) and the 109 other E4c cards ([`DeckKind::E4c`]), so the
/// suite needs [`crate::cards::card_sets_e4c`]: 3,460 games.
pub fn e4c() -> Vec<Config> {
    spell_configs(e2_rows(), 0x2026_E4C0, E4C_MAX_DECISIONS, |land_permille| {
        DeckKind::E4c { land_permille }
    })
}

/// The decision cap of [`e4d`]'s rows: [`E4C_MAX_DECISIONS`], as its decks
/// keep the E4b cards and with them Test Mirror's endless chain (plan E4d,
/// Task 9).
pub const E4D_MAX_DECISIONS: u64 = E4C_MAX_DECISIONS;

/// The E4d gate: E2's 84 rows with E4d decks; seeds splitmix64(0x2026_E4D0 ^ i),
/// and the decision cap [`E4D_MAX_DECISIONS`]. The decks hold eleven lands and
/// the 120 other E4d cards ([`DeckKind::E4d`]), so the suite needs
/// [`crate::cards::card_sets_e4d`]: 3,460 games.
pub fn e4d() -> Vec<Config> {
    spell_configs(e2_rows(), 0x2026_E4D0, E4D_MAX_DECISIONS, |land_permille| {
        DeckKind::E4d { land_permille }
    })
}

/// The decision cap of [`e4e`]'s rows: [`E4D_MAX_DECISIONS`], as its decks
/// keep the E4b cards and with them Test Mirror's endless chain (plan E4e,
/// Task 10).
pub const E4E_MAX_DECISIONS: u64 = E4D_MAX_DECISIONS;

/// The E4e gate: E2's 84 rows with E4e decks; seeds splitmix64(0x2026_E4E0 ^ i),
/// and the decision cap [`E4E_MAX_DECISIONS`]. The decks hold lands and the
/// other E4e cards ([`DeckKind::E4e`]), so the suite needs
/// [`crate::cards::card_sets_e4e`]: 3,460 games.
pub fn e4e() -> Vec<Config> {
    spell_configs(e2_rows(), 0x2026_E4E0, E4E_MAX_DECISIONS, |land_permille| {
        DeckKind::E4e { land_permille }
    })
}

/// The decision cap of [`e4f`]'s rows: [`E4E_MAX_DECISIONS`], as its decks
/// keep the E4b cards and with them Test Mirror's endless chain (plan E4f,
/// Task 9).
pub const E4F_MAX_DECISIONS: u64 = E4E_MAX_DECISIONS;

/// The E4f gate: E2's 84 rows with E4f decks and their commanders; seeds
/// splitmix64(0x2026_E4F0 ^ i), and the decision cap [`E4F_MAX_DECISIONS`].
/// The decks hold lands and the other E4f cards ([`DeckKind::E4f`]), so the
/// suite needs [`crate::cards::card_sets_e4f`]: 3,460 games.
pub fn e4f() -> Vec<Config> {
    spell_configs(e2_rows(), 0x2026_E4F0, E4F_MAX_DECISIONS, |land_permille| {
        DeckKind::E4f { land_permille }
    })
}

/// The decision cap of [`e4f_real`]'s and [`e4f_real_smoke`]'s rows.
pub const E4F_REAL_MAX_DECISIONS: u64 = 50_000;

/// The E4f gate on real cards: 800 Commander games (100 cards, 40 life,
/// commanders) of the four verified decks ([`DeckKind::Real`]); seeds
/// splitmix64(0x2026_E4F8 ^ i), and the decision cap
/// [`E4F_REAL_MAX_DECISIONS`]. Needs [`crate::real::load_real_cards`].
pub fn e4f_real() -> Vec<Config> {
    spell_configs(e4f_real_rows(), 0x2026_E4F8, E4F_REAL_MAX_DECISIONS, |_| {
        DeckKind::Real
    })
}

/// The decision cap of [`e4g`]'s rows: [`E4F_MAX_DECISIONS`], as its decks
/// keep the E4b cards and with them Test Mirror's endless chain (plan E4g,
/// Task 7).
pub const E4G_MAX_DECISIONS: u64 = E4F_MAX_DECISIONS;

/// The E4g gate: E2's 84 rows with E4g decks and their commanders; seeds
/// splitmix64(0x2026_E470 ^ i), and the decision cap [`E4G_MAX_DECISIONS`].
/// The decks hold lands and the other E4g cards ([`DeckKind::E4g`]), so the
/// suite needs [`crate::cards::card_sets_e4g`]: 3,460 games.
pub fn e4g() -> Vec<Config> {
    spell_configs(e2_rows(), 0x2026_E470, E4G_MAX_DECISIONS, |land_permille| {
        DeckKind::E4g { land_permille }
    })
}

/// The decision cap of [`e4g_real`]'s and [`e4g_real_smoke`]'s rows.
pub const E4G_REAL_MAX_DECISIONS: u64 = E4F_REAL_MAX_DECISIONS;

/// The E4g gate on real cards: the rows of [`e4f_real`], 800 games, with
/// seeds splitmix64(0x2026_E478 ^ i) and the decision cap
/// [`E4G_REAL_MAX_DECISIONS`]. Needs [`crate::real::load_real_cards`].
pub fn e4g_real() -> Vec<Config> {
    spell_configs(e4f_real_rows(), 0x2026_E478, E4G_REAL_MAX_DECISIONS, |_| {
        DeckKind::Real
    })
}

/// The decision cap of [`e4h`]'s rows: [`E4G_MAX_DECISIONS`], as its decks
/// keep the E4b cards and with them Test Mirror's endless chain (plan E4h,
/// Task 8).
pub const E4H_MAX_DECISIONS: u64 = E4G_MAX_DECISIONS;

/// The E4h gate: E2's 84 rows with E4h decks and their commanders; seeds
/// splitmix64(0x2026_E480 ^ i), and the decision cap [`E4H_MAX_DECISIONS`].
/// The decks hold lands and the other E4h cards ([`DeckKind::E4h`]), so the
/// suite needs [`crate::cards::card_sets_e4h`]: 3,460 games.
pub fn e4h() -> Vec<Config> {
    spell_configs(e2_rows(), 0x2026_E480, E4H_MAX_DECISIONS, |land_permille| {
        DeckKind::E4h { land_permille }
    })
}

/// The decision cap of [`e4h_real`]'s and [`e4h_real_smoke`]'s rows.
pub const E4H_REAL_MAX_DECISIONS: u64 = E4G_REAL_MAX_DECISIONS;

/// The E4h gate on real cards: the rows of [`e4f_real`], 800 games, with
/// seeds splitmix64(0x2026_E488 ^ i) and the decision cap
/// [`E4H_REAL_MAX_DECISIONS`]. Needs [`crate::real::load_real_cards`].
pub fn e4h_real() -> Vec<Config> {
    spell_configs(e4f_real_rows(), 0x2026_E488, E4H_REAL_MAX_DECISIONS, |_| {
        DeckKind::Real
    })
}

/// The rows of [`e4f_real`], [`e4f_real_smoke`], [`e4g_real`],
/// [`e4g_real_smoke`], [`e4h_real`] and [`e4h_real_smoke`].
fn e4f_real_rows() -> Vec<E2Row> {
    // (name, seats, pass, keep, concede, pilots, games)
    [
        (
            "p4-real-pass300-keep700-concede0-random",
            4,
            300,
            700,
            0,
            Pilots::Random,
            300,
        ),
        (
            "p4-real-pass700-keep700-concede0-random",
            4,
            700,
            700,
            0,
            Pilots::Random,
            200,
        ),
        (
            "p4-real-pass300-keep700-concede2-random",
            4,
            300,
            700,
            2,
            Pilots::Random,
            100,
        ),
        ("p4-real-greedy", 4, 0, 0, 0, Pilots::Greedy, 100),
        (
            "p2-real-pass300-keep700-concede0-random",
            2,
            300,
            700,
            0,
            Pilots::Random,
            100,
        ),
    ]
    .into_iter()
    .map(
        |(name, players, pass, keep, concede, pilots, games)| E2Row {
            name: name.to_owned(),
            players,
            deck_size: 100,
            life: 40,
            turns: 500,
            // The real decks have their lands: nothing reads this share.
            land: 0,
            pass,
            keep,
            concede,
            pilots,
            games,
        },
    )
    .collect()
}

/// The rows of [`e2`], [`e3`], [`e3b`], [`e4a`], [`e4b`], [`e4c`], [`e4d`],
/// [`e4e`], [`e4f`], [`e4g`] and [`e4h`].
fn e2_rows() -> Vec<E2Row> {
    // (label, deck size, life, turn limit)
    const DECKS: [(&str, usize, i64, u32); 2] = [("c40", 40, 20, 200), ("x100", 100, 40, 500)];
    let mut rows = Vec::new();
    for players in 2..=5 {
        for (deck, size, life, limit) in DECKS {
            for land in [400, 600] {
                for pass in [300, 700] {
                    for concede in [0, 3] {
                        rows.push(E2Row {
                            name: format!(
                                "p{players}-{deck}-land{land}-pass{pass}-keep700-concede{concede}-random"
                            ),
                            players,
                            deck_size: size,
                            life,
                            turns: limit,
                            land,
                            pass,
                            keep: 700,
                            concede,
                            pilots: Pilots::Random,
                            games: 40,
                        });
                    }
                }
            }
        }
    }
    for players in 2..=5 {
        for (deck, size, life, limit) in DECKS {
            for concede in [0, 3] {
                rows.push(E2Row {
                    name: format!("p{players}-{deck}-land400-concede{concede}-greedy"),
                    players,
                    deck_size: size,
                    life,
                    turns: limit,
                    land: 400,
                    pass: 0,
                    keep: 0,
                    concede,
                    pilots: Pilots::Greedy,
                    games: 50,
                });
            }
        }
    }
    for players in 2..=5 {
        rows.push(E2Row {
            name: format!("p{players}-t10-land500-pass500-keep850-concede0-random"),
            players,
            deck_size: 10,
            life: 20,
            turns: 20,
            land: 500,
            pass: 500,
            keep: 850,
            concede: 0,
            pilots: Pilots::Random,
            games: 25,
        });
    }
    rows
}

/// A quick set for E2: 3 games in each of four configurations (two and three
/// seats with random AIs, one with concessions, greedy pilots, and 10-card
/// decks that end by decking). Configuration `i` gets the seed
/// `splitmix64(0x2026_1210 ^ i)`.
pub fn e2_smoke() -> Vec<Config> {
    spell_configs(
        e2_smoke_rows(),
        0x2026_1210,
        DEFAULT_MAX_DECISIONS,
        |land_permille| DeckKind::Spells { land_permille },
    )
}

/// 3 games in each of E2-smoke's four rows, with E3 decks and seeds as [`e3`]: `splitmix64(0x2026_E3A0 ^ i)`.
/// Like [`e3`], it needs [`crate::cards::card_sets_e3`].
pub fn e3_smoke() -> Vec<Config> {
    spell_configs(
        e2_smoke_rows(),
        0x2026_E3A0,
        DEFAULT_MAX_DECISIONS,
        |land_permille| DeckKind::E3 { land_permille },
    )
}

/// 30 games in each of E2-smoke's four rows, with E3b decks and seeds as
/// [`e3b`]: `splitmix64(0x2026_E3B0 ^ i)`. Needs [`crate::cards::card_sets_e3b`].
pub fn e3b_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(rows, 0x2026_E3B0, DEFAULT_MAX_DECISIONS, |land_permille| {
        DeckKind::E3b { land_permille }
    })
}

/// 30 games in each of E2-smoke's four rows, with E4a decks and seeds as
/// [`e4a`]: `splitmix64(0x2026_E4A0 ^ i)`. Needs [`crate::cards::card_sets_e4a`].
pub fn e4a_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(rows, 0x2026_E4A0, DEFAULT_MAX_DECISIONS, |land_permille| {
        DeckKind::E4a { land_permille }
    })
}

/// The decision cap of [`e4b_smoke`]'s rows. One of its games is Test
/// Mirror's endless chain, whose every decision costs more as its stack grows,
/// so a debug `cargo test` did not finish it in 7.5 minutes with a cap of
/// 30,000, half of [`DEFAULT_MAX_DECISIONS`]; with this one it takes 87 s.
/// The longest game there that ends takes 2,836 decisions (plan E4b, Task 10).
pub const E4B_SMOKE_MAX_DECISIONS: u64 = 10_000;

/// 30 games in each of E2-smoke's four rows, with E4b decks and the same seed
/// formula as [`e4b`]: `splitmix64(0x2026_E4B0 ^ i)`, and the decision cap
/// [`E4B_SMOKE_MAX_DECISIONS`]. Needs [`crate::cards::card_sets_e4b`].
pub fn e4b_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(
        rows,
        0x2026_E4B0,
        E4B_SMOKE_MAX_DECISIONS,
        |land_permille| DeckKind::E4b { land_permille },
    )
}

/// The decision cap of [`e4c_smoke`]'s rows: [`E4B_SMOKE_MAX_DECISIONS`],
/// for the same reason, as its decks keep the E4b cards (plan E4c, Task 9).
pub const E4C_SMOKE_MAX_DECISIONS: u64 = E4B_SMOKE_MAX_DECISIONS;

/// 30 games in each of E2-smoke's four rows, with E4c decks and the same seed
/// formula as [`e4c`]: `splitmix64(0x2026_E4C0 ^ i)`, and the decision cap
/// [`E4C_SMOKE_MAX_DECISIONS`]. Needs [`crate::cards::card_sets_e4c`].
pub fn e4c_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(
        rows,
        0x2026_E4C0,
        E4C_SMOKE_MAX_DECISIONS,
        |land_permille| DeckKind::E4c { land_permille },
    )
}

/// The decision cap of [`e4d_smoke`]'s rows: [`E4C_SMOKE_MAX_DECISIONS`]
/// (plan E4d, Task 9).
pub const E4D_SMOKE_MAX_DECISIONS: u64 = E4C_SMOKE_MAX_DECISIONS;

/// 30 games in each of E2-smoke's four rows, with E4d decks and the same seed
/// formula as [`e4d`]: `splitmix64(0x2026_E4D0 ^ i)`, and the decision cap
/// [`E4D_SMOKE_MAX_DECISIONS`]. Needs [`crate::cards::card_sets_e4d`].
pub fn e4d_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(
        rows,
        0x2026_E4D0,
        E4D_SMOKE_MAX_DECISIONS,
        |land_permille| DeckKind::E4d { land_permille },
    )
}

/// The decision cap of [`e4e_smoke`]'s rows: [`E4D_SMOKE_MAX_DECISIONS`]
/// (plan E4e, Task 10).
pub const E4E_SMOKE_MAX_DECISIONS: u64 = E4D_SMOKE_MAX_DECISIONS;

/// 30 games in each of E2-smoke's four rows, with E4e decks and the same seed
/// formula as [`e4e`]: `splitmix64(0x2026_E4E0 ^ i)`, and the decision cap
/// [`E4E_SMOKE_MAX_DECISIONS`]. Needs [`crate::cards::card_sets_e4e`].
pub fn e4e_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(
        rows,
        0x2026_E4E0,
        E4E_SMOKE_MAX_DECISIONS,
        |land_permille| DeckKind::E4e { land_permille },
    )
}

/// The decision cap of [`e4f_smoke`]'s rows: [`E4E_SMOKE_MAX_DECISIONS`]
/// (plan E4f, Task 9).
pub const E4F_SMOKE_MAX_DECISIONS: u64 = E4E_SMOKE_MAX_DECISIONS;

/// 30 games in each of E2-smoke's four rows, with E4f decks and their
/// commanders and the same seed formula as [`e4f`]:
/// `splitmix64(0x2026_E4F0 ^ i)`, and the decision cap
/// [`E4F_SMOKE_MAX_DECISIONS`]. Needs [`crate::cards::card_sets_e4f`].
pub fn e4f_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(
        rows,
        0x2026_E4F0,
        E4F_SMOKE_MAX_DECISIONS,
        |land_permille| DeckKind::E4f { land_permille },
    )
}

/// [`e4f_real`]'s rows with 8 games each: 40 games.
pub fn e4f_real_smoke() -> Vec<Config> {
    const GAMES: u64 = 8;
    e4f_real()
        .into_iter()
        .map(|c| Config { games: GAMES, ..c })
        .collect()
}

/// The decision cap of [`e4g_smoke`]'s rows: [`E4F_SMOKE_MAX_DECISIONS`]
/// (plan E4g, Task 7).
pub const E4G_SMOKE_MAX_DECISIONS: u64 = E4F_SMOKE_MAX_DECISIONS;

/// 30 games in each of E2-smoke's four rows, with E4g decks and their
/// commanders and the same seed formula as [`e4g`]:
/// `splitmix64(0x2026_E470 ^ i)`, and the decision cap
/// [`E4G_SMOKE_MAX_DECISIONS`]. Needs [`crate::cards::card_sets_e4g`].
pub fn e4g_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(
        rows,
        0x2026_E470,
        E4G_SMOKE_MAX_DECISIONS,
        |land_permille| DeckKind::E4g { land_permille },
    )
}

/// [`e4g_real`]'s rows with 8 games each: 40 games.
pub fn e4g_real_smoke() -> Vec<Config> {
    const GAMES: u64 = 8;
    e4g_real()
        .into_iter()
        .map(|c| Config { games: GAMES, ..c })
        .collect()
}

/// The decision cap of [`e4h_smoke`]'s rows: [`E4G_SMOKE_MAX_DECISIONS`]
/// (plan E4h, Task 8).
pub const E4H_SMOKE_MAX_DECISIONS: u64 = E4G_SMOKE_MAX_DECISIONS;

/// 30 games in each of E2-smoke's four rows, with E4h decks and their
/// commanders and the same seed formula as [`e4h`]:
/// `splitmix64(0x2026_E480 ^ i)`, and the decision cap
/// [`E4H_SMOKE_MAX_DECISIONS`]. Needs [`crate::cards::card_sets_e4h`].
pub fn e4h_smoke() -> Vec<Config> {
    const GAMES: u64 = 30;
    let rows = e2_smoke_rows()
        .into_iter()
        .map(|r| E2Row { games: GAMES, ..r })
        .collect();
    spell_configs(
        rows,
        0x2026_E480,
        E4H_SMOKE_MAX_DECISIONS,
        |land_permille| DeckKind::E4h { land_permille },
    )
}

/// [`e4h_real`]'s rows with 8 games each: 40 games.
pub fn e4h_real_smoke() -> Vec<Config> {
    const GAMES: u64 = 8;
    e4h_real()
        .into_iter()
        .map(|c| Config { games: GAMES, ..c })
        .collect()
}

/// The rows of [`e2_smoke`], [`e3_smoke`], [`e3b_smoke`], [`e4a_smoke`],
/// [`e4b_smoke`], [`e4c_smoke`], [`e4d_smoke`], [`e4e_smoke`], [`e4f_smoke`],
/// [`e4g_smoke`] and [`e4h_smoke`].
fn e2_smoke_rows() -> Vec<E2Row> {
    let random = |name: &str, players, deck_size, turns, land, pass, keep, concede| E2Row {
        name: name.to_owned(),
        players,
        deck_size,
        life: 20,
        turns,
        land,
        pass,
        keep,
        concede,
        pilots: Pilots::Random,
        games: 3,
    };
    vec![
        random(
            "p2-c40-land500-pass300-keep700-concede0-random",
            2,
            40,
            200,
            500,
            300,
            700,
            0,
        ),
        random(
            "p3-c40-land500-pass300-keep700-concede5-random",
            3,
            40,
            200,
            500,
            300,
            700,
            5,
        ),
        E2Row {
            name: "p4-c40-land400-concede0-greedy".to_owned(),
            players: 4,
            deck_size: 40,
            life: 20,
            turns: 200,
            land: 400,
            pass: 0,
            keep: 0,
            concede: 0,
            pilots: Pilots::Greedy,
            games: 3,
        },
        random(
            "p2-t10-land500-pass500-keep850-concede0-random",
            2,
            10,
            20,
            500,
            500,
            850,
            0,
        ),
    ]
}

/// Narrows `configs` to the one named `only` and, with `game`, to that single
/// game (which keeps its seed, see [`Config::first_game`]). `game` needs
/// `only`; unknown names and games past the end are errors.
pub fn select(
    configs: Vec<Config>,
    only: Option<&str>,
    game: Option<u64>,
) -> Result<Vec<Config>, String> {
    let Some(only) = only else {
        return match game {
            Some(_) => Err("--game needs --only".to_owned()),
            None => Ok(configs),
        };
    };
    let Some(mut config) = configs.into_iter().find(|c| c.name == only) else {
        return Err(format!("no configuration named {only}"));
    };
    if let Some(g) = game {
        if g >= config.games {
            return Err(format!("{only} has {} games, no game {g}", config.games));
        }
        config.first_game = g;
        config.games = 1;
    }
    Ok(vec![config])
}

/// Runs every game of every configuration, on `threads` threads (rayon's
/// default when `None`). The report does not depend on the thread count.
pub fn run_suite(cards: &CardSets, configs: &[Config], threads: Option<usize>) -> SuiteReport {
    let jobs: Vec<(&Config, u64)> = configs
        .iter()
        .flat_map(|c| (0..c.games).map(move |i| (c, i)))
        .collect();
    let run = || -> Vec<GameEntry> {
        jobs.par_iter()
            .map(|(c, i)| GameEntry {
                config: c.name.clone(),
                index: c.first_game + *i,
                report: run_game(cards, &c.spec(*i), &[]),
            })
            .collect()
    };
    let pool = threads.and_then(|n| rayon::ThreadPoolBuilder::new().num_threads(n).build().ok());
    let games = match pool {
        Some(pool) => pool.install(run),
        None => run(),
    };
    SuiteReport { games }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_has_twenty_four_games_in_table_order() {
        let configs = smoke();
        let names: Vec<&str> = configs.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "p2-s60-pass500-keep500",
                "p2-s60-pass950-keep500",
                "p4-s60-pass500-keep500",
                "p4-s60-pass950-keep500",
                "p2-c40-pass500-keep500",
                "p2-c40-pass950-keep500",
                "p4-c40-pass500-keep500",
                "p4-c40-pass950-keep500",
                "p2-s60-pass800-keep0",
                "p4-s60-pass800-keep0",
                "p2-t5-pass500-keep850",
                "p3-t5-pass500-keep850",
                "p2-s60-pass500-keep700-concede5",
                "p4-s60-pass500-keep700-concede5",
            ]
        );
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 24);
        assert!(configs.iter().all(|c| c.deck == DeckKind::Lands));
        assert_eq!(configs[3].seed, splitmix64(0x2026_1209 ^ 3));
        assert_eq!(configs[3].spec(1).seed, game_seed(configs[3].seed, 1));
        let c40 = &configs[4];
        assert_eq!(
            (c40.deck_size, c40.starting_life, c40.max_turns),
            (40, 20, 200)
        );
    }

    /// `derived` is `e2` with decks of the same share of lands made by
    /// `kind` and the seeds `splitmix64(seed_base ^ i)`; nothing else
    /// changes: the names and every other value of each row are E2's
    /// (plan E4b, decided 20).
    fn assert_derived_from_e2(
        e2: Vec<Config>,
        derived: Vec<Config>,
        seed_base: u64,
        kind: fn(u64) -> DeckKind,
    ) {
        assert_eq!(derived.len(), e2.len());
        for (i, (old, new)) in e2.into_iter().zip(derived).enumerate() {
            let DeckKind::Spells { land_permille } = old.deck else {
                panic!(
                    "{}: an E2 row without spell decks: {:?}",
                    old.name, old.deck
                );
            };
            let want = Config {
                seed: splitmix64(seed_base ^ i as u64),
                deck: kind(land_permille),
                ..old
            };
            assert_eq!(new, want, "configuration {i}");
        }
    }

    /// E2-smoke's rows with 30 games each, as the E3b, E4a, E4b and E4c
    /// smoke sets have them.
    fn e2_smoke_with_30_games() -> Vec<Config> {
        e2_smoke()
            .into_iter()
            .map(|c| Config { games: 30, ..c })
            .collect()
    }

    #[test]
    fn e3_has_the_e2_rows_with_e3_decks() {
        let configs = e3();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E3 { .. }))
        );
        let e3 = |land_permille| DeckKind::E3 { land_permille };
        assert_derived_from_e2(e2(), configs, 0x2026_E3A0, e3);
        let smoke = e3_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 12);
        assert_derived_from_e2(e2_smoke(), smoke, 0x2026_E3A0, e3);
    }

    #[test]
    fn e3b_has_the_e2_rows_with_e3b_decks() {
        let configs = e3b();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E3b { .. }))
        );
        let e3b = |land_permille| DeckKind::E3b { land_permille };
        assert_derived_from_e2(e2(), configs, 0x2026_E3B0, e3b);
        let smoke = e3b_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        assert_derived_from_e2(e2_smoke_with_30_games(), smoke, 0x2026_E3B0, e3b);
    }

    #[test]
    fn e4a_has_the_e2_rows_with_e4a_decks() {
        let configs = e4a();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4a { .. }))
        );
        let e4a = |land_permille| DeckKind::E4a { land_permille };
        assert_derived_from_e2(e2(), configs, 0x2026_E4A0, e4a);
        let smoke = e4a_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        assert_derived_from_e2(e2_smoke_with_30_games(), smoke, 0x2026_E4A0, e4a);
    }

    #[test] // plan E4b, Task 10
    fn e4b_has_the_e2_rows_with_e4b_decks() {
        let configs = e4b();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4b { .. }))
        );
        let e4b = |land_permille| DeckKind::E4b { land_permille };
        // The gate's rows and the smoke rows have their own decision caps.
        let e2_capped = e2()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4B_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_capped, configs, 0x2026_E4B0, e4b);
        let smoke = e4b_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        let e2_smoke_capped = e2_smoke_with_30_games()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4B_SMOKE_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_smoke_capped, smoke, 0x2026_E4B0, e4b);
    }

    #[test] // plan E4c, Task 9
    fn e4c_has_the_e2_rows_with_e4c_decks() {
        let configs = e4c();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4c { .. }))
        );
        let e4c = |land_permille| DeckKind::E4c { land_permille };
        // The gate's rows and the smoke rows have their own decision caps.
        let e2_capped = e2()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4C_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_capped, configs, 0x2026_E4C0, e4c);
        let smoke = e4c_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        let e2_smoke_capped = e2_smoke_with_30_games()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4C_SMOKE_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_smoke_capped, smoke, 0x2026_E4C0, e4c);
    }

    #[test] // plan E4d, Task 9
    fn e4d_has_the_e2_rows_with_e4d_decks() {
        let configs = e4d();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4d { .. }))
        );
        let e4d = |land_permille| DeckKind::E4d { land_permille };
        let e2_capped = e2()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4D_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_capped, configs, 0x2026_E4D0, e4d);
        let smoke = e4d_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        let e2_smoke_capped = e2_smoke_with_30_games()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4D_SMOKE_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_smoke_capped, smoke, 0x2026_E4D0, e4d);
    }

    #[test] // plan E4e, Task 10
    fn e4e_has_the_e2_rows_with_e4e_decks() {
        let configs = e4e();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4e { .. }))
        );
        let e4e = |land_permille| DeckKind::E4e { land_permille };
        // The gate's rows and the smoke rows have their own decision caps.
        let e2_capped = e2()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4E_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_capped, configs, 0x2026_E4E0, e4e);
        let smoke = e4e_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        let e2_smoke_capped = e2_smoke_with_30_games()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4E_SMOKE_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_smoke_capped, smoke, 0x2026_E4E0, e4e);
    }

    #[test] // plan E4f, Task 9
    fn e4f_has_the_e2_rows_with_e4f_decks() {
        let configs = e4f();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4f { .. }))
        );
        let e4f = |land_permille| DeckKind::E4f { land_permille };
        // The gate's rows and the smoke rows have their own decision caps.
        let e2_capped = e2()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4F_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_capped, configs, 0x2026_E4F0, e4f);
        let smoke = e4f_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        let e2_smoke_capped = e2_smoke_with_30_games()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4F_SMOKE_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_smoke_capped, smoke, 0x2026_E4F0, e4f);
    }

    #[test] // plan E4f, Task 9
    fn e4f_real_has_its_five_rows() {
        // (name, games, seats, pass, keep, concede, pilots)
        let rows = [
            (
                "p4-real-pass300-keep700-concede0-random",
                300,
                4,
                300,
                700,
                0,
                Pilots::Random,
            ),
            (
                "p4-real-pass700-keep700-concede0-random",
                200,
                4,
                700,
                700,
                0,
                Pilots::Random,
            ),
            (
                "p4-real-pass300-keep700-concede2-random",
                100,
                4,
                300,
                700,
                2,
                Pilots::Random,
            ),
            ("p4-real-greedy", 100, 4, 0, 0, 0, Pilots::Greedy),
            (
                "p2-real-pass300-keep700-concede0-random",
                100,
                2,
                300,
                700,
                0,
                Pilots::Random,
            ),
        ];
        let want: Vec<Config> = rows
            .into_iter()
            .zip(0u64..)
            .map(
                |((name, games, players, pass, keep, concede, pilots), i)| Config {
                    name: name.to_owned(),
                    players,
                    deck_size: 100,
                    starting_life: 40,
                    max_turns: 500,
                    max_decisions: E4F_REAL_MAX_DECISIONS,
                    pass_permille: pass,
                    keep_permille: keep,
                    concede_permille: concede,
                    checks: true,
                    games,
                    seed: splitmix64(0x2026_E4F8 ^ i),
                    first_game: 0,
                    deck: DeckKind::Real,
                    pilots,
                    concede_other_permille: concede,
                },
            )
            .collect();
        assert_eq!(E4F_REAL_MAX_DECISIONS, 50_000);
        assert_eq!(want.iter().map(|c| c.games).sum::<u64>(), 800);
        assert_eq!(e4f_real(), want);
        let smoke: Vec<Config> = want.into_iter().map(|c| Config { games: 8, ..c }).collect();
        assert_eq!(e4f_real_smoke(), smoke);
    }

    #[test] // plan E4g, Task 7
    fn e4g_has_the_e2_rows_with_e4g_decks() {
        let configs = e4g();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4g { .. }))
        );
        let e4g = |land_permille| DeckKind::E4g { land_permille };
        // The gate's rows and the smoke rows have their own decision caps.
        let e2_capped = e2()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4G_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_capped, configs, 0x2026_E470, e4g);
        let smoke = e4g_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        let e2_smoke_capped = e2_smoke_with_30_games()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4G_SMOKE_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_smoke_capped, smoke, 0x2026_E470, e4g);
    }

    #[test] // plan E4g, Task 7
    fn e4g_real_has_the_five_real_rows() {
        let want: Vec<Config> = e4f_real()
            .into_iter()
            .zip(0u64..)
            .map(|(c, i)| Config {
                seed: splitmix64(0x2026_E478 ^ i),
                max_decisions: E4G_REAL_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_eq!(want.len(), 5);
        assert_eq!(want.iter().map(|c| c.games).sum::<u64>(), 800);
        assert_eq!(e4g_real(), want);
        let smoke: Vec<Config> = want.into_iter().map(|c| Config { games: 8, ..c }).collect();
        assert_eq!(e4g_real_smoke(), smoke);
    }

    #[test] // plan E4h, Task 8
    fn e4h_has_the_e2_rows_with_e4h_decks() {
        let configs = e4h();
        assert_eq!(configs.len(), 84);
        assert_eq!(configs.iter().map(|c| c.games).sum::<u64>(), 3_460);
        assert!(
            configs
                .iter()
                .all(|c| matches!(c.deck, DeckKind::E4h { .. }))
        );
        let e4h = |land_permille| DeckKind::E4h { land_permille };
        // The gate's rows and the smoke rows have their own decision caps.
        let e2_capped = e2()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4H_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_capped, configs, 0x2026_E480, e4h);
        let smoke = e4h_smoke();
        assert_eq!(smoke.iter().map(|c| c.games).sum::<u64>(), 120);
        let e2_smoke_capped = e2_smoke_with_30_games()
            .into_iter()
            .map(|c| Config {
                max_decisions: E4H_SMOKE_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_derived_from_e2(e2_smoke_capped, smoke, 0x2026_E480, e4h);
    }

    #[test] // plan E4h, Task 8
    fn e4h_real_has_the_five_real_rows() {
        let want: Vec<Config> = e4f_real()
            .into_iter()
            .zip(0u64..)
            .map(|(c, i)| Config {
                seed: splitmix64(0x2026_E488 ^ i),
                max_decisions: E4H_REAL_MAX_DECISIONS,
                ..c
            })
            .collect();
        assert_eq!(want.len(), 5);
        assert_eq!(want.iter().map(|c| c.games).sum::<u64>(), 800);
        assert_eq!(e4h_real(), want);
        let smoke: Vec<Config> = want.into_iter().map(|c| Config { games: 8, ..c }).collect();
        assert_eq!(e4h_real_smoke(), smoke);
    }

    #[test] // plan E4b, Task 10, and plan E4c, Task 9: the harness's decision cap
    fn every_suite_row_has_its_decision_cap() {
        for (cap, configs) in [
            (E4B_MAX_DECISIONS, e4b()),
            (E4B_SMOKE_MAX_DECISIONS, e4b_smoke()),
            (E4C_MAX_DECISIONS, e4c()),
            (E4C_SMOKE_MAX_DECISIONS, e4c_smoke()),
            (E4D_MAX_DECISIONS, e4d()),
            (E4D_SMOKE_MAX_DECISIONS, e4d_smoke()),
            (E4E_MAX_DECISIONS, e4e()),
            (E4E_SMOKE_MAX_DECISIONS, e4e_smoke()),
            (E4F_MAX_DECISIONS, e4f()),
            (E4F_SMOKE_MAX_DECISIONS, e4f_smoke()),
            (E4F_REAL_MAX_DECISIONS, e4f_real()),
            (E4F_REAL_MAX_DECISIONS, e4f_real_smoke()),
            (E4G_MAX_DECISIONS, e4g()),
            (E4G_SMOKE_MAX_DECISIONS, e4g_smoke()),
            (E4G_REAL_MAX_DECISIONS, e4g_real()),
            (E4G_REAL_MAX_DECISIONS, e4g_real_smoke()),
            (E4H_MAX_DECISIONS, e4h()),
            (E4H_SMOKE_MAX_DECISIONS, e4h_smoke()),
            (E4H_REAL_MAX_DECISIONS, e4h_real()),
            (E4H_REAL_MAX_DECISIONS, e4h_real_smoke()),
        ] {
            for c in configs {
                assert_eq!(c.max_decisions, cap, "{}", c.name);
                assert_eq!(c.spec(1).max_decisions, c.max_decisions, "{}", c.name);
            }
        }
        for (suite, configs) in [
            ("smoke", smoke()),
            ("e1", e1()),
            ("e2", e2()),
            ("e2-smoke", e2_smoke()),
            ("e3", e3()),
            ("e3-smoke", e3_smoke()),
            ("e3b", e3b()),
            ("e3b-smoke", e3b_smoke()),
            ("e4a", e4a()),
            ("e4a-smoke", e4a_smoke()),
        ] {
            for c in configs {
                assert_eq!(c.max_decisions, DEFAULT_MAX_DECISIONS, "{suite} {}", c.name);
                assert_eq!(
                    c.spec(1).max_decisions,
                    c.max_decisions,
                    "{suite} {}",
                    c.name
                );
            }
        }
    }

    #[test]
    fn result_kinds() {
        let end = |r: &str| EndSnapshot {
            result: r.to_owned(),
            eliminations: Vec::new(),
        };
        for (r, kind) in [
            ("win P2 turn 61", "win"),
            ("draw turn 1", "draw"),
            ("aborted TurnLimit turn 30", "aborted TurnLimit"),
            ("capped at 30000 decisions", "capped"),
            ("none", "none"),
        ] {
            assert_eq!(result_kind(Some(&end(r))), kind);
        }
        assert_eq!(result_kind(None), "none");
    }
}
