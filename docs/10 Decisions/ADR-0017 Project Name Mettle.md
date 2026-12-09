---
type: adr
status: accepted   # proposed | accepted | open | superseded
decided: 2026-12-09
supersedes: "[[ADR-0013 Project Name]]"
tags: [adr, naming, fork]
updated: 2026-12-09
---

# ADR-0017: Project Name: Mettle

## Context
This project began as a fork of Kiln (https://github.com/SeanMcKeen/kiln-mtg), whose name was set by [[ADR-0013 Project Name]]. On 2026-12-09 the owner decided to stop taking upstream code (card definitions and scenarios stay importable) and to continue the fork as its own project. Sharing the name would make the fork and the upstream hard to tell apart, and the Apache License 2.0 grants no rights to the licensor's names (§6), so the fork needs its own name and repository. Design: `docs/superpowers/specs/2026-12-09-mettle-migration-design.md` (§2 the decisions, §4 the name table). Licensing and attribution: [[Legal & Licensing]].

## Options
1. **Mettle:** a "test of mettle", with a pun on metal; decks are put to the test over thousands of games. Chosen.
2. **Assay, Athanor, Cupel:** rejected. AI and LLM evaluation tools already use these names, and `<name>-core` is taken on crates.io.
3. **Keep Kiln:** rejected. The fork would be confused with the upstream it no longer follows.

## Decision
The project is **Mettle**. Everything that stays is renamed, with the exceptions below.

| Surface | Kiln (ADR-0013) | Mettle |
|---|---|---|
| Workspace crates | `kiln-cards`, `kiln-core`, `kiln-data`, `kiln-mtg`, `kiln-parity`, `kiln-playbook`, `kiln-policy`, `kiln-protocol`, `kiln-search`, `kiln-sim`, `kiln-testkit`, `kiln-types` | `mettle-*` with the same suffixes, in `crates/mettle-*` ([[Crate Layout]]) |
| Rust paths | `kiln_cards::…` etc. | `mettle_cards::…` etc. |
| CLI | `kiln` (crate `kiln-mtg`) | `mettle` (crate `mettle-mtg`) |
| Environment variables | `KILN_BLESS`, `KILN_CARD_DB`, `KILN_CACHE_DIR`, `KILN_TRACE`, `KILN_ROOT`, `KILN_GREEDY_GAMES`, `KILN_CR_PATH` | `METTLE_*` with the same suffixes. The old names are not read; the CLI warns about each leftover `KILN_*` variable and names its replacement |
| Format ids | `kiln-scenario/1`, `kiln-puzzle/1`, `kiln-spec/1`, `kiln-report/1`, schema files `kiln-*.schema.json` | `mettle-scenario/1`, `mettle-puzzle/1`, `mettle-spec/1`, `mettle-report/1`, schema files `crates/mettle-protocol/schemas/mettle-*.schema.json`. New files are always written with the new ids |
| Claude Code skill | `.claude/skills/kiln-sim` | `.claude/skills/mettle-sim` |
| Scryfall User-Agent | `kiln-mtg/…` | `mettle-mtg/…` |
| Planned crates and formats | `kiln-tools`, `kiln-library`, `kiln-spec/2`, `kiln-report/2` | `mettle-tools`, `mettle-library`, `mettle-spec/2`, `mettle-report/2` |

**Kept names.** `kiln-engine` keeps its crate name, its behaviour and its replay format `kiln-replay/1` (the golden replays included) until it is deleted at the engine switch (engine plan E6, [[ADR-0016 New Engine Core (mettle-core)]]). The card DB's magic bytes (`MTGCARDB`) and location (`data/cache`) carry no project name and do not change.

**Compatibility.** Scenario files headed `kiln-scenario/1` and puzzle files headed `kiln-puzzle/1` are read as the same formats as their `mettle-*` ids, so upstream scenarios can still be imported. Specs, reports and game records get no such compatibility: a `kiln-spec/1` spec is refused with an error that names `mettle-spec/1`, never read silently. Plan 3 rebuilds these formats and will not read version 1 anyway.

**Crate names.** On 2026-12-09 all twelve `mettle-*` crate names above were free on crates.io. Nothing is published (`publish = false` in the workspace), so check them again before a first publish.

**Reading earlier records.** In the ADRs before this one, and in other records written under the old name (completed plans, milestones, research notes), read `kiln-X` as `mettle-X`, the `kiln` CLI as `mettle`, and `KILN_*` as `METTLE_*`. The exceptions are `kiln-engine` and `kiln-replay/1`, which keep their names, and the parts removed before the rename (the MCP server `kiln-mcp` and its `kiln_*` tools, `kiln-py`, `kiln-wasm`, [[ADR-0015 Remove MCP Server, LLM Policy and Bindings]]), which never had a Mettle name. The records themselves are not rewritten.

**Repository and attribution.** The repository is https://github.com/Rinno1478/mettle-mtg (public). Its history starts with the commit "Import Kiln at SeanMcKeen/kiln-mtg@c659902", which holds Kiln's tree at upstream commit `c659902979797d30dc4757e8e590414044f365c1` (2026-10-28), followed by the fork's own commits. The licence stays MIT OR Apache-2.0: `LICENSE-MIT` keeps the Kiln copyright line and adds "Copyright (c) 2026 The Mettle contributors", and `NOTICE` records the fork, Kiln's copyright and licence, the import commit, and that Mettle is not affiliated with or endorsed by the Kiln project. The name "Kiln" is used only to refer to the upstream.

ADR-0013 is superseded by this ADR.

## Consequences
- The fork and the upstream are easy to tell apart; `git diff` from the import commit shows everything the fork changed.
- The earlier fork, `Rinno1478/commander-lab`, is archived once the move is merged and stays public. The history before the import commit stays in the upstream repository and in that archive.
- Commands, environment variables and spec files from before the rename have to be updated by hand; leftover `KILN_*` variables get a warning instead of being ignored silently.
- Apart from the compatibility code (the two legacy format ids and the `KILN_*` warning), `kiln-engine` and `kiln-replay/1` are the only Kiln names left in the code until the engine switch deletes the old engine.

**Accept by:** the Mettle migration (accepted 2026-12-09)
