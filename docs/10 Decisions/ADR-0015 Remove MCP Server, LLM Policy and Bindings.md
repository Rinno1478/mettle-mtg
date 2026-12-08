---
type: adr
status: accepted   # proposed | accepted | open | superseded
decided: 2026-12-09
supersedes: "[[ADR-0008 AI-Agent and External Interfaces]]"
tags: [adr, interfaces, agents, policies]
updated: 2026-12-09
---

# ADR-0015: Remove the MCP Server, the LLM Policy and the Bindings

## Context
The owner decided on 2026-12-09 to delete the parts they will not use before the foundations rewrite (see `docs/superpowers/specs/2026-12-09-foundations-design.md` section 5.6). Each surface is something the rewrite would otherwise have to carry through:
- The MCP server (`kiln-mcp`, `kiln mcp serve`) and its agent docs. It duplicated the experiment-running procedure that the CLI already has, and its `kiln_deck_import` path test failed on Windows.
- The `llm` policy kind (`kiln-sim/src/llm.rs`, `PolicySpec::Llm`). It calls a paid API, and its results are not reproducible (ADR-0005).
- Live play (`kiln-sim/src/live.rs`). Only the MCP server and the `llm` policy used it.
- The empty `kiln-py` and `kiln-wasm` crates, which ADR-0008 planned for M12.

Related: [[ADR-0008 AI-Agent and External Interfaces]], [[ADR-0006 Pluggable Decision-Makers]], [[ADR-0005 Determinism and Replay]].

## Options
1. Keep everything and carry it through the rewrite.
2. Park the code behind a feature flag.
3. Delete it. Git history keeps it.

## Decision
Option 3. Delete `kiln-mcp`, `kiln-py`, `kiln-wasm`, `kiln mcp serve`, `kiln_sim::llm`, `kiln_sim::live`, `PolicySpec::Llm` (a spec with `kind: llm` is now rejected as an unknown kind, and the error lists the known kinds), `docs/agents/` and `llms.txt`.

What stays from [[ADR-0008 AI-Agent and External Interfaces]]: one protocol (`kiln-protocol` types and JSON Schemas), the Rust library API, and the CLI with `--json`. The `kiln-sim` Claude Code skill stays and drives the CLI. The rules judge (`kiln judge`) and `kiln game inspect` stay.

What changes in [[ADR-0006 Pluggable Decision-Makers]]: the policy kinds are random, greedy, passive, playbook, search and compose. The "C: LLM live decisions" kind is dropped.

ADR-0008 is superseded by this ADR.

## Consequences
- Fewer surfaces to carry through the rewrite; the Windows MCP path failure is gone, and CI gains a Windows test job.
- The `kiln-spec/1` schema loses the `llm` kind. Old specs that use it fail with a clear error.
- Agents drive Kiln through the CLI and the skill only. An MCP server can be rebuilt later from git history if it is wanted.
- `GameView::events_since` and the viewer-filtered `describe_events_for` were added for live play and now have no caller in the workspace. They stay for now.

**Accept by:** the foundations phase (plan 1, preparation).
