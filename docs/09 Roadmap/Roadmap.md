---
type: roadmap
status: living
tags: [roadmap]
updated: 2026-12-28
---

# Roadmap

The roadmap is **Commander-first** ([[ADR-0010 Commander-First N-Player Core]]). The headline use case (US-1) becomes credible at **M9**: rules and cards (M6), the harness (M7), agent access (M8), and competent play (M9).

```
M0 Groundwork ─► M1 Foundations & Data ─► M2 Core Game Loop ─► M3 Card Definitions v1
                                                │                     │
                                                ▼                     ▼
                                      (sim skeleton + random)   M4 Triggers & Replacement ─► M5 Layers & Copy
                                                                                               │
                                                     M6 Commander & cEDH Core Pool ◄───────────┘
                                                              │
                                     M7 Simulation Lab v1 ◄───┘
                                              │
                         M8 Agent Integration & Playbooks ─► M9 Search AI ─► M10 LLM Bridge & Judge
                                                                                 │
                                    M11 Full Card Pool (continuous from M6) ◄────┘
                                    M12 More Formats & Bindings
```

| # | Milestone | Goal (one line) | Key exit criterion |
|---|---|---|---|
| M0 | [[M0 Groundwork]] | Scope, research, vault, decisions | This vault. ADRs 1–3, 6 and 10 accepted |
| M1 | [[M1 Foundations & Data]] | Toolchain, workspace, core types, card DB, deck import, CR parser, phase.rs evaluation | `mettle deck check` validates a real Commander list with coverage output |
| M2 | [[M2 Core Game Loop]] | N-player turns, priority, stack, mana, lands, vanilla creatures, basic combat, SBAs, decisions, replay | 1M random 4-player vanilla games, no invariant violations, deterministic replays |
| M3 | [[M3 Card Definitions v1]] | Card-definition spike → ADR-0007, IR v1, evergreen keywords | 100 cards verified, including targeted spells, activated abilities, counterspells |
| M4 | [[M4 Triggers & Replacement]] | Triggers, replacements, full SBAs, loops and shortcuts | Tricky catalog T30–T37 pass (T12 moved to M5); **in review** |
| M5 | [[M5 Layers & Copy]] | Layers, dependencies, copy effects, control change | T50–T55 and T07–T08 pass (T12 deferred, Q26/Q27); **in review** |
| M6 | [[M6 Commander & cEDH Core Pool]] | Commander rules, multiplayer, the ~200-card cEDH pool verified | Four real-ish cEDH decks play full games with random and greedy policies; **in review** |
| M7 | [[M7 Simulation Lab v1]] | Specs, runner, metrics with flags, reports, CLI JSON | US-2 and US-4 work. US-1 runs (with baseline-quality caveats); **in review** |
| M8 | [[M8 Agent Integration & Playbooks]] | MCP server, agent docs, playbook policy | An agent completes US-1 end to end via MCP; **done** 2026-10-27 (in-chat eval 15/15) |
| M9 | [[M9 Search AI]] | ISMCTS player, playbook-guided search, play-quality suite | Meets the [[Measuring Play Quality]] v1 bar; **done** 2026-10-28 (puzzles 8/9 + 5/5, 82% mirror share) |
| M10 | [[M10 LLM Bridge & Judge]] | Live LLM policy, judge REPL with explanations | US-5 and US-6 work; **done** 2026-10-28 (US-6 in chat; API run awaits go-ahead, Q42) |
| M11 | [[M11 Full Card Pool]] | Scale to all Commander-legal cards, cEDH-legal first | ≥ 95% of cEDH-relevant cards verified, coverage dashboard; **done** 2026-10-28 on the proxy measure (99.9% of corpus appearances, Game Changers 81%, EDHREC top 100 93%; tournament data Q43); long tail continues |
| M12 | [[M12 More Formats & Bindings]] | 1v1, 2HG and teams, Limited, Python, WASM | Each format has its own scenario suite. Wheels and npm published |

**Ongoing from M1:** the [[CR Update Process]], card DB refreshes, and validation against [[cEDH Ground-Truth Data]].

**2026-12-09: moved to Mettle** ([[ADR-0017 Project Name Mettle]]). The fork of Kiln continues as its own project in https://github.com/Rinno1478/mettle-mtg, renamed before engine plan E2.

**Engine-core rewrite** ([[ADR-0016 New Engine Core (mettle-core)]], [[2026-12-09-engine-core-design]]): `mettle-core` is built beside the old engine and compared with it decision by decision (`mettle dev parity`, [[Testing Strategy]]). Plans E1 (the skeleton, lands-only games), E2 (casting), E3a, E3b, E4a, E4b, E4c, E4d, E4e, E4f and E4g are done. On 2026-12-11 plan E3a ([[2026-12-10-engine-e3a-definitions]]: card definitions and their execution, 44 synthetic cards) passed its gate: 3,460 games, 8,164,813 decisions, 0 unexplained divergences. On 2026-12-15 plan E3b ([[2026-12-12-engine-e3b-costs-activation]]: costs and activation, 59 synthetic cards) passed its gate: 3,460 games, 5,168,439 decisions, 0 unexplained divergences. On 2026-12-21 plan E4a ([[2026-12-16-engine-e4a-creatures-combat]]: creatures and combat, 89 synthetic cards) passed its gate: 3,460 games, 4,744,343 decisions, 0 unexplained divergences (`mettle dev parity --suite e4a`). On 2026-12-22 plan E4b ([[2026-12-21-engine-e4b-triggers-loops]]: triggers and loops, 107 synthetic cards) passed its gate: 3,460 games, 4,441,992 decisions, 0 unexplained divergences (`mettle dev parity --suite e4b`); one game, a trigger chain that never ends in either engine, stopped at parity's decision cap (Q55 in [[12 Open Questions]]). On 2026-12-23 plan E4c ([[2026-12-22-engine-e4c-replacement-statics]]: replacement effects and rule-modifying static abilities, 119 synthetic cards) passed its gate: 3,460 games, 4,798,504 decisions, 0 unexplained divergences (`mettle dev parity --suite e4c`); four games, Test Mirror loops that never end in either engine, stopped at parity's decision cap (Q55 in [[12 Open Questions]]). On 2026-12-23 plan E4d ([[2026-12-23-engine-e4d-continuous-layers]]: continuous effects and layers, 131 synthetic cards) passed its gate: 3,460 games, 5,237,105 decisions, 0 unexplained divergences (`mettle dev parity --suite e4d`); four games, Test Mirror and Test Bond loops that never end in either engine, stopped at parity's decision cap (Q55 in [[12 Open Questions]]). Plan E4d split the rest of E4 again, into E4e (player rules and remembered exile) and E4f (commander and real cards). On 2026-12-25 plan E4e ([[2026-12-23-engine-e4e-player-rules-exile]]: player rules, phasing, remembered exile, card copies cast during resolution, search control and entering as a copy, 136 synthetic cards) passed its gate: 3,460 games, 5,208,801 decisions, 0 unexplained divergences (`mettle dev parity --suite e4e`); two games, a Test Mirror and a Test Bond loop that never end in either engine, stopped at parity's decision cap (Q55 in [[12 Open Questions]]). On 2026-12-26 plan E4f ([[2026-12-25-engine-e4f-commander-real-cards]]: the commander rules, shocklands and the first real cards; 142 synthetic cards with commanders, and the four verified decks on real cards) passed its two gates: 3,460 games and 3,730,300 decisions on synthetic cards (`mettle dev parity --suite e4f`), and 800 games and 3,830,907 decisions on real cards (`--suite e4f-real`, card DB `scryfall-2026-12-24#dd87b7fe`, 113 of the decks' 159 cards accepted), each with 0 unexplained divergences; two synthetic games, endless Test Mirror and Test Bond loops in both engines, stopped at parity's decision cap (Q55 in [[12 Open Questions]]). Plan E4f split the rest of E4 into E4g (the verified decks' mana and lands), E4h (their commanders and combat) and E4i (their remaining cards and E4's exit). On 2026-12-28 plan E4g ([[2026-12-27-engine-e4g-mana-lands]]: abilities that work from a hand, with the cost reduction of an ability (Boseiju, Who Endures, Otawara, Soaring City and Elvish Spirit Guide), mana abilities with a condition or a timing limit (Mox Opal, Lion's Eye Diamond), restricted mana (Delighted Halfling), opening-hand actions (Gemstone Caverns), mana whose colors or amount vary (Exotic Orchard, Fellwar Stone, Gaea's Cradle, Chrome Mox, Mox Amber, Carpet of Flowers), becoming tapped (City of Brass) and "if this is tapped" (Mana Vault); 156 synthetic cards with commanders, E4f's 142 and 14 made-up mana and land cards, and the four verified decks on real cards) passed its two gates: 3,460 games and 3,335,094 decisions on synthetic cards (`mettle dev parity --suite e4g`), and 800 games and 3,080,892 decisions on real cards with other seeds than E4f's (`--suite e4g-real`, card DB `scryfall-2026-12-24#dd87b7fe`, 128 of the decks' 159 cards accepted), each with 0 unexplained divergences. The E4f real-card gate, whose pool grows with the cards `mettle-core` accepts, also played its 800 games again (3,155,459 decisions) with 0 unexplained divergences; one of them, a Kinnan, Bonder Prodigy and Basalt Monolith mana loop that both engines agree on and the random pilot keeps choosing, stopped at parity's decision cap (Q55 in [[12 Open Questions]]). Plan E4g added four known differences, KD-26 to KD-29, and widened KD-14, all places where the old engine departs from the Comprehensive Rules ([[Testing Strategy]]). Next is E4h: Thrasios, Tymna, Silas Renn and Najeela, modal triggers (Pestermite, Deceiver Exarch), flickering (Displacer Kitten), Kiki-Jiki, Heat Shimmer and Faerie Mastermind, and running a card's own "instead" in place when an effect puts it onto the battlefield (CR 614.6; Displacer Kitten can flicker Mox Diamond). Then E4i: the remaining spells and static abilities of the verified decks, planeswalkers, and E4's exit, which is parity on the four verified decks with no card replaced (design section 5.10). What no card of those decks reaches, such as the resumable move's "as enters" choices and flash granted by a layer, moved to E5 (faster parity over the whole library; Q55).

## GitHub mirroring (later)
Each milestone becomes a GitHub milestone. Each `- [ ]` item becomes an issue labelled `area:<subsystem>`, `kind:<feature|research|test|docs>`, and `cr:<section>` where applicable.
