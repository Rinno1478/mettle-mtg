---
type: architecture
status: accepted-in-part
tags: [architecture, rust, crates]
updated: 2026-12-09
---

# Crate Layout (proposed)

This is a single Cargo workspace. The arrows show dependencies, and lower layers never depend on higher ones.

```
kiln-types       ← primitive types: ids, colors, mana symbols, costs, numbers, CR refs
  ▲
kiln-cards       ← card IR (effects, abilities, filters, costs), compiler front-end(s), coverage
  ▲     ▲
  │   kiln-data  ← Scryfall/MTGJSON ingestion → versioned binary card DB (build tool + loader)
  │
kiln-engine      ← GameState, rules procedures, decisions, events, views, replay
  ▲
kiln-policy      ← Policy trait, PlayerView helpers, baselines (random, greedy), composition
  ▲       ▲              ▲
  │  kiln-playbook   kiln-search     ← Rhai (TBD) sandbox  |  ISMCTS search player
  │       ▲              ▲
kiln-sim         ← experiment specs, seating, batch runner, metrics, reports, deck import
  ▲
kiln-protocol    ← serde JSON schema for decisions/choices/views/specs/reports (+ JSON Schema export)
  ▲
kiln-mtg         ← the CLI binary (thin)

kiln-testkit     ← scenario file loader, assertion helpers, golden replay runner, fuzz harness
                   (dev-dependency of engine/cards/sim)
```

| Crate | Kind | Key dependencies (candidates) | Milestone |
|---|---|---|---|
| `kiln-types` | lib | `serde`, `smallvec` | M1 |
| `kiln-data` | lib + bin | `serde_json`, `reqwest` (blocking) or `ureq`, `flate2`, `bincode`/`rkyv` | M1 |
| `kiln-cards` | lib | `nom` or `winnow` (if parser front-end), `serde` | M3 |
| `kiln-engine` | lib | `rand_chacha`, `slotmap` or `rpds`/`im` (benchmark), `smallvec` | M2 |
| `kiln-core` | lib | `kiln-types`, `kiln-cards`, `rand_chacha`, `rand_core`, `serde`, `smallvec`, `thiserror` (not `kiln-data`, not `kiln-engine`) | E1 |
| `kiln-parity` | lib | `kiln-core`, `kiln-engine`, `kiln-policy`, `rayon` | E1 |
| `kiln-policy` | lib | — | M2 |
| `kiln-sim` | lib | `rayon`, `arrow`/`parquet` (optional feature), `statrs` | M7 |
| `kiln-playbook` | lib | `rhai` (sandboxed) | M8 |
| `kiln-search` | lib | — | M9 |
| `kiln-protocol` | lib | `serde`, `schemars` | M7 |
| `kiln-mtg` | bin | `clap` | M2 → M7 |
| `kiln-testkit` | lib (dev) | `proptest`, `insta` | M1 |

**Naming:** every crate uses the `kiln-` prefix. `kiln-core` and `kiln-cli` were already taken on crates.io, so the primitives crate is `kiln-types` and the CLI crate is `kiln-mtg`, which is also the crate users install (`cargo install kiln-mtg` gives the `kiln` binary). See [[ADR-0013 Project Name]].

## As built (M1, 2026-10-20)
All crates exist under `crates/`. The ones M1 doesn't implement are stubs whose crate docs point at their design note and milestone.

| Crate | M1 state | Dependencies chosen |
|---|---|---|
| `kiln-types` | ids, `Color`/`Colors`, `ManaSymbol`/`ManaCost`, `TypeLine`, `PrintedStat`, `CrRef` | `serde`, `smallvec`, `uuid`, `thiserror` |
| `kiln-cards` | only the coverage model (`Coverage`, `Provenance`, `CardDefinition` without IR) | `serde` |
| `kiln-data` | Scryfall fetch, normalization, binary DB, name index | **`postcard`** for the DB (bincode is unmaintained; rkyv deferred until load time matters, since ~210 ms already beats NFR-P6), **`ureq` 3** (blocking, behind the `fetch` feature), `flate2`, `sha2`, `strsim`, `unicode-normalization` |
| `kiln-sim` | deck import and Commander validation only | `csv`, `sha2` |
| `kiln-testkit` | CR rule tree and citation checker | `regex` |
| `kiln-mtg` | `kiln data …`, `kiln deck check`, `kiln dev cr-check` | `clap` (derive, env), `anyhow` |

Workspace conventions:
- edition 2024, toolchain pinned in `rust-toolchain.toml`
- `unsafe_code = "forbid"`, a small set of clippy lints, and CI runs `-D warnings`

### M2 additions (2026-10-21)
| Crate | M2 state | Dependencies chosen |
|---|---|---|
| `kiln-engine` | `Game` (task-stack decision state machine), M2 card IR, mana plans, casting, combat, SBAs, views, replays, invariants, scenario builder, synthetic test decks; criterion benches | **`rand_chacha` 0.10** (ChaCha8; sampling and shuffles are our own code), `smallvec`, `serde_json` (replay pool hash) |
| `kiln-policy` | `Policy` trait; random (pass bias), passive, scripted | — |
| `kiln-sim` | `runner` (rayon batch runner with checks), `vanilla` (real-card pools for M2) | **`rayon`** |
| `kiln-testkit` | YAML scenario loader | **`yaml_serde`** (YAML organization's maintained serde_yaml) |
| `kiln-mtg` | `kiln dev fuzz` | — |

Deck import landed in `kiln-sim` as this note says. If it stays CLI-only through M6, consider moving it to `kiln-data` so the CLI doesn't pull in simulation code.

## Rules
- **The engine doesn't know specific card names.** Card behaviour arrives only through the IR. The one exception is rules that name cards: the CR names a few, and some cards reference others by name, which goes through IR filters.
- **Policies use only `kiln-engine`'s public API.** That keeps the API honest, because bots and third-party users all hold the same capabilities.
- **Interfaces are thin.** Business logic lives in `kiln-sim` and `kiln-engine` so that every interface behaves identically. (`kiln-mcp`, `kiln-py` and `kiln-wasm` were removed: [[ADR-0015 Remove MCP Server, LLM Policy and Bindings]].)
- **Feature flags** cover heavy optional dependencies (parquet, network ingestion).

## Open questions
- `rhai` vs `mlua` vs `wasmtime` for playbooks: see [[B - Playbooks]].
- Persistent (`rpds`/`im`) vs arena-clone state: see [[Performance & Cheap Cloning]].
- Whether to vendor or depend on any of phase.rs ([[ADR-0012 Relationship to phase.rs]]).

## Related
[[Architecture Overview]] · [[Rust Ecosystem]]

## New engine core (engine plan E1)

`kiln-core` is the engine's rewrite, built beside `kiln-engine` ([[ADR-0016 New Engine Core (kiln-core)]], proposed; design in `docs/superpowers/specs/2026-12-09-engine-core-design.md`). It depends only on `kiln-types` and `kiln-cards` among the workspace crates, never on `kiln-data` or `kiln-engine`. `kiln-parity` depends on both engines and the old random policy and runs them in lockstep ([[Testing Strategy]]). At the switch every crate moves to `kiln-core`, and `kiln-engine` and `kiln-parity` are deleted.
