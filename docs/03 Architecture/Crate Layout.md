---
type: architecture
status: accepted-in-part
tags: [architecture, rust, crates]
updated: 2026-12-11
---

# Crate Layout (proposed)

This is a single Cargo workspace. The arrows show dependencies, and lower layers never depend on higher ones.

```
mettle-types       ← primitive types: ids, colors, mana symbols, costs, numbers, CR refs
  ▲
mettle-cards       ← card IR (effects, abilities, filters, costs), compiler front-end(s), coverage
  ▲     ▲
  │   mettle-data  ← Scryfall/MTGJSON ingestion → versioned binary card DB (build tool + loader)
  │
kiln-engine        ← GameState, rules procedures, decisions, events, views, replay
  ▲
mettle-policy      ← Policy trait, PlayerView helpers, baselines (random, greedy), composition
  ▲         ▲                ▲
  │  mettle-playbook   mettle-search     ← Rhai (TBD) sandbox  |  ISMCTS search player
  │         ▲                ▲
mettle-sim         ← experiment specs, seating, batch runner, metrics, reports, deck import
  ▲
mettle-protocol    ← serde JSON schema for decisions/choices/views/specs/reports (+ JSON Schema export)
  ▲
mettle-mtg         ← the CLI binary (thin)

mettle-testkit     ← scenario file loader, assertion helpers, golden replay runner, fuzz harness
                     (dev-dependency of engine/cards/sim)
```

| Crate | Kind | Key dependencies (candidates) | Milestone |
|---|---|---|---|
| `mettle-types` | lib | `serde`, `smallvec` | M1 |
| `mettle-data` | lib + bin | `serde_json`, `reqwest` (blocking) or `ureq`, `flate2`, `bincode`/`rkyv` | M1 |
| `mettle-cards` | lib | `nom` or `winnow` (if parser front-end), `serde` | M3 |
| `kiln-engine` | lib | `rand_chacha`, `slotmap` or `rpds`/`im` (benchmark), `smallvec` | M2 |
| `mettle-core` | lib | `mettle-types`, `mettle-cards`, `rand_chacha`, `rand_core`, `serde`, `smallvec`, `thiserror` (not `mettle-data`, not `kiln-engine`) | E1 |
| `mettle-library` | lib | `mettle-core`, `mettle-cards`, `mettle-data`, `mettle-types`; holds the constructors of `mettle-core`'s card inputs from synthetic cards, database records and card files (the only crate that knows both the core and the card database); after the engine switch, the users of the pool (`mettle-sim`, the CLI, `mettle-testkit`) | E3a |
| `mettle-parity` | lib | `mettle-core`, `kiln-engine`, `mettle-policy`, `rayon` | E1 |
| `mettle-policy` | lib | — | M2 |
| `mettle-sim` | lib | `rayon`, `arrow`/`parquet` (optional feature), `statrs` | M7 |
| `mettle-playbook` | lib | `rhai` (sandboxed) | M8 |
| `mettle-search` | lib | — | M9 |
| `mettle-protocol` | lib | `serde`, `schemars` | M7 |
| `mettle-mtg` | bin | `clap` | M2 → M7 |
| `mettle-testkit` | lib (dev) | `proptest`, `insta` | M1 |

**Naming:** every crate uses the `mettle-` prefix ([[ADR-0017 Project Name Mettle]]), except the old engine, which keeps the name `kiln-engine` until it is deleted at the engine switch. The suffixes come from Kiln ([[ADR-0013 Project Name]]), where `kiln-core` and `kiln-cli` were taken on crates.io: the primitives crate is `mettle-types`, and the CLI crate is `mettle-mtg`, which builds the `mettle` binary. `mettle-core` is the new engine core (below). All twelve `mettle-*` names were free on crates.io on 2026-12-09; nothing is published (`publish = false`).

## As built (M1, 2026-10-20)
All crates exist under `crates/`. The ones M1 doesn't implement are stubs whose crate docs point at their design note and milestone.

| Crate | M1 state | Dependencies chosen |
|---|---|---|
| `mettle-types` | ids, `Color`/`Colors`, `ManaSymbol`/`ManaCost`, `TypeLine`, `PrintedStat`, `CrRef` | `serde`, `smallvec`, `uuid`, `thiserror` |
| `mettle-cards` | only the coverage model (`Coverage`, `Provenance`, `CardDefinition` without IR) | `serde` |
| `mettle-data` | Scryfall fetch, normalization, binary DB, name index | **`postcard`** for the DB (bincode is unmaintained; rkyv deferred until load time matters, since ~210 ms already beats NFR-P6), **`ureq` 3** (blocking, behind the `fetch` feature), `flate2`, `sha2`, `strsim`, `unicode-normalization` |
| `mettle-sim` | deck import and Commander validation only | `csv`, `sha2` |
| `mettle-testkit` | CR rule tree and citation checker | `regex` |
| `mettle-mtg` | `mettle data …`, `mettle deck check`, `mettle dev cr-check` | `clap` (derive, env), `anyhow` |

Workspace conventions:
- edition 2024, toolchain pinned in `rust-toolchain.toml`
- `unsafe_code = "forbid"`, a small set of clippy lints, and CI runs `-D warnings`

### M2 additions (2026-10-21)
| Crate | M2 state | Dependencies chosen |
|---|---|---|
| `kiln-engine` | `Game` (task-stack decision state machine), M2 card IR, mana plans, casting, combat, SBAs, views, replays, invariants, scenario builder, synthetic test decks; criterion benches | **`rand_chacha` 0.10** (ChaCha8; sampling and shuffles are our own code), `smallvec`, `serde_json` (replay pool hash) |
| `mettle-policy` | `Policy` trait; random (pass bias), passive, scripted | — |
| `mettle-sim` | `runner` (rayon batch runner with checks), `vanilla` (real-card pools for M2) | **`rayon`** |
| `mettle-testkit` | YAML scenario loader | **`yaml_serde`** (YAML organization's maintained serde_yaml) |
| `mettle-mtg` | `mettle dev fuzz` | — |

Deck import landed in `mettle-sim` as this note says. If it stays CLI-only through M6, consider moving it to `mettle-data` so the CLI doesn't pull in simulation code.

## Rules
- **The engine doesn't know specific card names.** Card behaviour arrives only through the IR. The one exception is rules that name cards: the CR names a few, and some cards reference others by name, which goes through IR filters.
- **Policies use only `kiln-engine`'s public API.** That keeps the API honest, because bots and third-party users all hold the same capabilities.
- **Interfaces are thin.** Business logic lives in `mettle-sim` and `kiln-engine` so that every interface behaves identically. (The MCP server and the Python and WASM crates were removed: [[ADR-0015 Remove MCP Server, LLM Policy and Bindings]].)
- **Feature flags** cover heavy optional dependencies (parquet, network ingestion).

## Open questions
- `rhai` vs `mlua` vs `wasmtime` for playbooks: see [[B - Playbooks]].
- Persistent (`rpds`/`im`) vs arena-clone state: see [[Performance & Cheap Cloning]].
- Whether to vendor or depend on any of phase.rs ([[ADR-0012 Relationship to phase.rs]]).

## Related
[[Architecture Overview]] · [[Rust Ecosystem]]

## New engine core (engine plan E1)

`mettle-core` is the engine's rewrite, built beside `kiln-engine` ([[ADR-0016 New Engine Core (mettle-core)]], proposed; design in `docs/superpowers/specs/2026-12-09-engine-core-design.md`). It depends only on `mettle-types` and `mettle-cards` among the workspace crates, never on `mettle-data` or `kiln-engine`. `mettle-parity` depends on both engines and the old random policy and runs them in lockstep ([[Testing Strategy]]). At the switch every crate moves to `mettle-core`, and `kiln-engine` and `mettle-parity` are deleted.
