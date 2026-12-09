---
type: strategy
status: draft
tags: [testing]
updated: 2026-12-09
---

# Testing Strategy

The rules engine has to be trustworthy, because every simulation result depends on it. Testing is therefore layered and **CR-traceable**.

| Layer | What | Where | Gate |
|---|---|---|---|
| Unit | Pure functions: mana algebra, filters, layer ordering, CR-ref parsing | each crate | PR |
| **CR-cited scenarios** | Board state → actions → expected state/events, tagged with CR rules | [[CR-Cited Scenario Tests]] | PR |
| **Card verification** | Per-card scenarios that promote a card to `verified` | `cards/tests/` | PR |
| **Golden replays** | Full games replayed, with the final hash asserted | [[Golden Replays]] | PR |
| **Invariants / property tests** | Random states and actions never break invariants | [[Invariants & Property Tests]] | PR (short), nightly (long) |
| **Parity (old vs new)** | While `mettle-core` is built beside `kiln-engine`, both run the same seeds, decks and inputs in lockstep. The pending decision (id, kind, player, labels and payload) and a summary of the whole state, hidden zones included (hand and library names in order), are compared at every decision and the ending at the end; `mettle-core`'s invariants and view audit run alongside, and the first divergence stops the game with what reproduces it. `mettle dev parity --suite e1|smoke` | `crates/mettle-parity` | every plan that touches `mettle-core`; ends at the engine switch |
| **Fuzzing via random play** | Millions of random-policy games: no panics, no invariant violations, deterministic replays | [[Fuzzing via Random Play]] | nightly |
| Benchmarks | Throughput and clone cost regressions | `benches/` | nightly; alerts |
| Agent evals | Realistic MCP/CLI tasks with Claude | [[MCP Server Tool Catalog]] | per release |
| Play-quality suite | Puzzle positions, policy ladder | [[Measuring Play Quality]] | per release |

## Principles
- **A test's expected outcome must be authoritative:** cite the CR rule or the Oracle ruling. ⚠-confidence entries in [[Tricky Interactions Catalog]] are verified before blessing.
- **Scenario tests are data, not code**, so agents and humans can write them ([[Scenario File Format]]).
- **Every bug fix adds a scenario** that reproduces it.
- **Coverage is reported per CR rule** (which rules have at least one test) and per card.

## Tooling candidates
`cargo-nextest`, `proptest`, `insta` (snapshot tests for event logs), `criterion`, `cargo-fuzz` (libFuzzer) for parser fuzzing.

## Parity (old engine against `mettle-core`)

`mettle dev parity --suite e1 --threads 22` plays 3,740 lands-only games (E1) in both engines and exits 1 on any divergence that no known difference explains (2 for an unknown suite or configuration, or `--game` without `--only`). A divergence prints its configuration, game number, seed, the inputs and decks, the last events of both engines and a `reproduce:` line (`--only CONFIG --game N`; the game keeps its seed).

Differences explained by the Comprehensive Rules are listed in `crates/mettle-parity/src/known.rs`, each with its rule and a narrow test for recognising it. A divergence that matches none is a bug in one engine and gets fixed, not listed.

- **KD-1** (CR 800.4k): the old engine begins turn 1 with the starting player even when they conceded before it; `mettle-core` begins it with the next player still in the game.

Limits to know: the runner stops at the first divergence of a game, so a game stopped by a KD-1 divergence hides any later divergence in that game (the other games of the suite still cover those rules). Where `mettle-core` is changed for a rule fix, the old engine is not, so the fix gets a KD entry only if the old engine is the one that breaks the CR.
