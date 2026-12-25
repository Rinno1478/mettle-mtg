# CLAUDE.md: orientation for AI sessions

## Project
**Mettle** (crate `mettle-mtg`, CLI binary `mettle`) is a Rust MTG rules engine plus a simulation lab. It is a fork of Kiln (https://github.com/SeanMcKeen/kiln-mtg); `NOTICE` gives the attribution and the import commit. Crates use the `mettle-` prefix; only the old engine keeps its name, `kiln-engine`, until it is deleted at the engine switch (see `docs/10 Decisions/ADR-0017 Project Name Mettle.md`). The headline use case: an AI agent runs "deck X vs Y, Z, C in a cEDH pod" for thousands of games and gets statistics. Commander-first, with N players from day one. **Current phase: the engine-core rewrite is in progress (design `docs/superpowers/specs/2026-12-09-engine-core-design.md`, ADR-0016 proposed). Plans E1, E2, E3a, E3b, E4a, E4b, E4c, E4d and E4e are done: the `mettle-core` skeleton, the `mettle-parity` lockstep oracle (3,740-game E1 gate), the casting flow (costs, mana, the stack, resolution, targets; 3,460-game E2 gate), and card definitions and their execution (IR lowered to effect trees, resumable effects, modes, card-specific procedures; 44 synthetic cards, 3,460-game E3a gate), and costs and activation (cost shapes, X, hybrid and Phyrexian symbols, kicker, activated and mana abilities, abilities on the stack; 59 synthetic cards, 3,460-game E3b gate), and creatures and combat (summoning sickness, keywords, attacking and blocking, combat damage, counters, tokens, the remaining state-based actions; 89 synthetic cards, 3,460-game E4a gate), and triggers and loops (triggered abilities and putting them on the stack, intervening "if", delayed triggers, triggered mana abilities, ward, cumulative upkeep, amass, loop shortcuts; 107 synthetic cards, 3,460-game E4b gate with 4,441,992 decisions, 0 unexplained divergences and one game stopped at parity's decision cap, a trigger chain that never ends in either engine, Q55), and replacement effects and rule-modifying static abilities (entering tapped, with counters or by a permanent's own "instead", draw replacements with the drawing player's order choice, skipping the draw step, not untapping, can't be countered, can't cast or activate, creatures whose entering triggers nothing, exile face down; 119 synthetic cards, 3,460-game E4c gate with 4,798,504 decisions, 0 unexplained divergences and four games stopped at parity's decision cap, Test Mirror loops that never end in either engine, Q55), and continuous effects and layers (the layer computation for layers 1, 4, 6, 7b and 7c with dependencies, effects that modify, grant keywords, change control or add subtypes with their durations and the cleanup step, Auras that are cast and Equipment with the state-based actions for attachment, token copies and spell copies with new targets, protection and look-back judged on characteristics after layers; 131 synthetic cards, 3,460-game E4d gate with 5,237,105 decisions, 0 unexplained divergences and four games stopped at parity's decision cap, Test Mirror and Test Bond loops that never end in either engine, Q55), and player rules and remembered exile (life totals that can't change and protection from everything, phasing, remembered exile, copying a card and casting it during resolution without paying, controlling a player as they search and playing the exiled cards with mana of any color, entering as a copy with a granted ability, each turn's first spell and a source's last known information; 136 synthetic cards, 3,460-game E4e gate with 5,208,801 decisions, 0 unexplained divergences and two games stopped at parity's decision cap, a Test Mirror and a Test Bond loop that never end in either engine, Q55), all matching the old engine decision by decision. Plan E4f (commander and real cards) is next. The boundary between E4e and E4f: the resumable move with "as enters" choices (Q47), the host of an Aura put onto the battlefield by an effect, running such a card's own "instead" in place (CR 614.6) and flash granted by a layer moved to E4f, because no E4e card uses them. Before it, M11 (full card pool) was done on its proxy measure; the card long tail continues (`mettle data coverage --dashboard --next N`), and tournament decklists for the real M11 measure wait on data access (Q43).** The engine executes card IR v1; the card library (ADR-0007 hybrid, accepted) supports 3,161 Commander-legal cards, 402 of them verified (see `docs/06 Card Data/Coverage Report.md`). Four verified 100-card Commander test decks are in `tests/fixtures/decks/`; example experiment specs are in `examples/specs/`. Check `docs/09 Roadmap/Roadmap.md` for the active milestone.

## Where things are
- `crates/` is the Cargo workspace (layout in `docs/03 Architecture/Crate Layout.md`). The CLI binary is `mettle` (`crates/mettle-mtg`).
- The engine (`crates/kiln-engine`) is a decision state machine: `Game::pending()` → `Game::apply(choice)`. Rules procedures are tasks on a stack in the state (`engine.rs`); each rule module (`cast.rs`, `combat.rs`, `sba.rs`, `mana.rs`, `counters.rs`, `targets.rs`) adds `impl Game` methods. Card behaviour comes only from `mettle_cards::ir` abilities on each `CardDef` (`card.rs`), executed by the resumable interpreter in `effects.rs`; `support.rs` rejects IR the engine can't run yet, naming the missing feature.
- `cards/defs/*.yaml` are card definitions (IR only, never Oracle text). `tests/scenarios-real/*.yaml` verify real cards (`verifies:` lists) and need the local card DB; `mettle dev verify-cards` reports coverage.
- `tests/scenarios/*.yaml` are CR-cited rules scenarios on synthetic cards (format: `docs/08 Testing/Scenario File Format.md`); `tests/golden/*.json` are golden replays (re-bless with `METTLE_BLESS=1 cargo test -p mettle-sim --test golden` and say why).
- `tests/fixtures/` holds **synthetic** card fixtures (`cards-mini.jsonl` in Scryfall's shape; `synthetic-ir-cards.yaml`, made-up IR cards for engine tests) and decklists. Real card data stays in `data/cache/` (gitignored).
- Experiments: `mettle-protocol` holds the wire formats (`mettle-spec/1`, `mettle-report/1`, game records; JSON Schemas in `crates/mettle-protocol/schemas/`, re-bless with `METTLE_BLESS=1 cargo test -p mettle-protocol --test schemas`). `mettle-sim::experiment` resolves decks, plays games, checkpoints `runs/<name>/games.jsonl` and builds reports from those records. `runs/` is gitignored.
- New engine core (in progress): `crates/mettle-core` is the rewrite of the engine's core (design `docs/superpowers/specs/2026-12-09-engine-core-design.md`, ADR-0016 proposed). It sits beside `kiln-engine` until the switch; E1 covers lands-only games, E2 covers spells (casting, targets, payment, the stack), E3a covers card definitions and their execution (effects, modes, Doomsday and Tainted Pact) and E3b covers costs and activation (cost parts and symbols, kicker, activated and mana abilities) and E4a covers creatures and combat and E4b covers triggers and loops (triggered abilities, delayed triggers, ward, loop shortcuts) and E4c covers replacement effects and rule-modifying static abilities (entering tapped or with counters, draw replacements, skipped steps, can't cast or activate, face-down exile) and E4d covers continuous effects and layers (the layer computation and dependencies, effects that modify, grant keywords or change control, Auras and Equipment, token and spell copies, protection and look-back after layers) and E4e covers player rules and remembered exile (player-rule static abilities and effects, phasing, remembered exile, card copies cast during resolution, search control, entering as a copy, last known information of a source). `crates/mettle-library` builds its card inputs from synthetic YAML or the card DB. `crates/mettle-parity` runs both engines in lockstep and compares them decision by decision (known differences in `crates/mettle-parity/src/known.rs`); it goes away with `kiln-engine` at the switch.
- Search AI: `crates/mettle-search` (SO-ISMCTS, ADR-0014), determinization in `crates/kiln-engine/src/determinize.rs`, puzzles in `tests/puzzles/` (`mettle_testkit::puzzle`).
- Agents: `crates/mettle-playbook` (Rhai playbooks), `.claude/skills/mettle-sim/`. The MCP server, the llm policy, live play and the Python/WASM crates were removed (ADR-0015).
- `tools/corpus-analysis/` has Python scripts for Oracle-text statistics. Run them with `python3 -I`.
- `docs/` is an Obsidian vault and the source of truth for scope and design. The hub is `docs/00 Home.md`.
- Decisions are in `docs/10 Decisions/` (ADRs). **Don't contradict an Accepted ADR. Supersede it with a new ADR instead.**
- Open questions are in `docs/12 Open Questions.md`.
- `docs/_external/` is gitignored and holds local copies of the Comprehensive Rules (`cr-lf.txt`) and Scryfall bulk data. Never commit WotC, Scryfall, or MTGJSON content.

## Conventions
- **Cite CR rule numbers** (e.g. `CR 603.3b`) in specs, code comments, and tests. Verify numbers against `docs/_external/cr-lf.txt`, not from memory. The current CR is effective 2026-06-19.
- **Legality by construction.** The engine only offers legal choices. Never silently auto-resolve a choice the CR gives a player; auto-resolve must be an explicit, opt-in policy.
- Vault notes need frontmatter with `type`, `status`, `tags`, and `updated`. Link with `[[wikilinks]]`. New notes start from `docs/_templates/`.
- Research notes end with a `## Sources` section.
- Update `docs/12 Open Questions.md` and the relevant milestone checklist whenever you resolve or discover something.
- Commits only when asked. Branch: `main`, remote `origin` = https://github.com/Rinno1478/mettle-mtg (public).
- No `HashMap` iteration, wall-clock time or floats in anything that affects output bytes or game logic (ADR-0005). Use `BTreeMap` or sorted `Vec`s.

## Build, test, check
```bash
cargo build --release
cargo nextest run --workspace          # real-data tests skip unless data/cache/current or METTLE_CARD_DB exists
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check
./target/release/mettle dev cr-check      # every `CR x.y` citation in docs/ and crates/ must exist in the CR
python3 -I tools/vault/check_links.py docs   # vault wikilinks whose target is missing (file<TAB>target; empty when all resolve)
./target/release/mettle data build --input docs/_external/oracle-cards.jsonl.gz --source-date 2026-10-20
./target/release/mettle deck check tests/fixtures/decks/kinnan.txt --json
./target/release/mettle dev parity --suite e1 --threads 22   # old engine vs mettle-core, decision by decision (E1: lands-only games)
./target/release/mettle dev parity --suite e2 --threads 22   # E2: spells, targets, payment, the stack
./target/release/mettle dev parity --suite e3 --threads 22   # E3a: card definitions executed (44 synthetic cards)
./target/release/mettle dev parity --suite e3b --threads 22   # E3b: costs and activation (59 synthetic cards)
./target/release/mettle dev parity --suite e4a --threads 22   # E4a: creatures and combat (89 synthetic cards)
./target/release/mettle dev parity --suite e4b --threads 22   # E4b: triggers and loops (107 synthetic cards)
./target/release/mettle dev parity --suite e4c --threads 22   # E4c: replacement effects and rule-modifying static abilities (119 synthetic cards)
./target/release/mettle dev parity --suite e4d --threads 22   # E4d: continuous effects and layers (131 synthetic cards)
./target/release/mettle dev parity --suite e4e --threads 22   # E4e: player rules and remembered exile (136 synthetic cards)
./target/release/mettle dev fuzz --games 10000 --invariants --views --replay-every 100   # engine fuzzing (--verified / --library for real cards; --commander, --concede N)
./target/release/mettle dev fuzz --verified --decks tests/fixtures/decks/{kinnan-verified,thrasios-tymna,najeela,rograkh-silas}.txt --policy mixed   # real decks
./target/release/mettle sim run examples/specs/m6-pod.yaml --threads 2                  # an experiment (mettle-spec/1) → runs/m6-pod/report.md
./target/release/mettle game inspect runs/m6-pod 247                                    # replay one game of a run with its events
./target/release/mettle playbook check tests/fixtures/decks/najeela.txt examples/playbooks/najeela.rhai   # check a playbook
./target/release/mettle data coverage --dashboard --decklists tests/fixtures/decks --next 50   # coverage dashboard and next cards to verify
./target/release/mettle dev verify-cards --list                                          # real-card verification (needs the card DB)
./target/release/mettle dev puzzles --policy search                                      # puzzle suite (tests/puzzles/; --policy greedy, --iterations N)
./target/release/mettle judge examples/judge/us5-oracle-notion-thief.yaml               # rules judge REPL (-c "why-not Cast X" -c 0 …)
./target/release/mettle sim run examples/specs/m9-ladder-najeela.yaml --threads 2        # search vs greedy mirror (about 4 min)
cargo bench -p kiln-engine                                                               # clone / enumeration / game benchmarks
```

## Refreshing local reference data
```bash
# Comprehensive Rules (update the date when WotC publishes a new version)
curl -sSL -o "docs/_external/cr.txt" "https://media.wizards.com/2026/downloads/MagicCompRules%2020260619.txt"
tr -d '\r' < docs/_external/cr.txt | sed 's/^\xEF\xBB\xBF//' > docs/_external/cr-lf.txt
# Scryfall oracle cards: get jsonl_download_uri from https://api.scryfall.com/bulk-data (send User-Agent + Accept headers)
```
