---
type: adr
status: proposed   # proposed | accepted | open | superseded
decided:
supersedes: "parts of [[ADR-0007 Card Definition Approach]] (how definitions reach the engine) and [[ADR-0014 Search AI Design]] (determinization seam); adds the state-hash format that [[ADR-0005 Determinism and Replay]] left unspecified"
tags: [adr, engine, architecture]
updated: 2026-12-09
---

# ADR-0016: New Engine Core (mettle-core)

## Context
The engine core (`kiln-engine`) grew by milestones: state fields spread across the game struct, card behaviour looked up by strings and magic numbers, hand-written state hashing, and no seam for hidden-information models. The user asked for a rewrite of the core's structure rather than bending features around it ([[Roadmap]]). Design: `docs/superpowers/specs/2026-12-09-engine-core-design.md` (§5.11 lists this ADR's scope). Plan E1 builds the skeleton with lands-only games.

## Options
1. **A: migrate the old engine step by step** (move, change representation, change behaviour). Rejected by the user: it bends new features around old code.
2. **B: write a new core beside the old one, compare, then switch.** Chosen.
3. **C: tidy and speed up only.** Does not meet the request.

Within B, how to verify: B1 (copy the old engine's observable behaviour first and compare decision by decision), B2 (compare scenarios and statistics only), B3 (new decision shapes from the start). B1 is chosen; B2 misses combinations no scenario covers, and B3 gives up per-decision comparison.

## Decision
- **Method B with B1.** `mettle-core` is a new crate depending only on `mettle-types` and `mettle-cards` (plus `rand_chacha`, `rand_core`, `serde`, `smallvec`, `thiserror`), never on `mettle-data` or `kiln-engine`. `mettle-parity` runs both engines with the same seed, decks and inputs. At every decision it compares the pending decision (its id, kind, player, rule, option labels and payload) and a summary of the whole state, hidden zones included (every hand and library by card name, in order); at the end it compares the result and the eliminations. It stops at the first divergence. The first version of `mettle-core` copies the old engine's decision order, option order and labels, and RNG use. Behaviour where the old engine breaks the CR is not copied: it is listed as a known difference with its rule (KD-1, CR 800.4k, in `crates/mettle-parity/src/known.rs`). Anything else is a bug to fix. At the switch `kiln-engine` and `mettle-parity` are deleted.
- **`GameState` and `Runtime`.** A `Game` is the game's value (`GameState`, split into parts that each own their data and change it only through their own API; the zone part alone knows which zone an object is in) plus a `Runtime` that is not hashed (pool reference, caches, event log if the harness asks, settings). `fork` copies state and caches, not the log.
- **Derived, versioned state hash.** ADR-0005 requires seeded, replayable games and bit-identical reports, but it leaves the format of the state hash unspecified: the hand-written field list and the hasher were `kiln-engine` code, not part of the ADR. This ADR fixes the format for `mettle-core`: `GameState` derives `Hash` over all its parts, and `(STATE_HASH_VERSION, state)` is hashed with FNV-1a 64-bit, every integer written little-endian (`usize` as eight bytes), the same bytes as the old engine's hasher. Changing the shape of `GameState` bumps the version and re-pins the test values. ADR-0005's rules (seeded, replayable, no `HashMap` iteration, no floats or wall-clock time) stand.
- **Compiled card definitions.** The library produces a `CardInput` (Oracle ID, layout, per-face name, cost, types, P/T, loyalty, colours, IR); `lower` compiles it to a `CardDef` or refuses with what is unsupported, replacing the support check at run time. This changes how definitions reach the engine (part of ADR-0007); the hybrid approach to getting the IR is unchanged. In E1 `lower` accepts lands only and is crate-private; the public door is `CardPool::from_inputs`.
- **Hidden-card model seam.** Each object records which players know its identity and which know its position in a library (`PlayerSet`), updated on every move and cleared by a shuffle. `PlayerView` and `SharedView` are built from that knowledge, so a determinizer (ADR-0014) gets a defined place to fill in unknown cards. This replaces the part of ADR-0014 that assumed the old engine's view code.
- **Kept from M2.** Decision D1 (a decision offers N options and the answer is one of them; legality by construction, ADR-0004, decline is option 0) and D10 (limits on turns and decisions belong to the engine, as configured options, not to the harness).

## Consequences
- Two engines coexist until the switch; every plan after E1 extends both the parity suite and the known-difference list, and parity ends when `kiln-engine` does.
- Parity limits: the runner stops at the first divergence, so a game stopped by KD-1 hides any later divergence in that game.
- Changing the state's shape costs a hash version bump and re-pinning. That is intended.
- The ADR stays proposed until the E1 gate (3,740 lands-only games, 0 unexplained divergences) and review pass; accepting it, or changing it, is the user's call.

**Accept by:** E1 review
