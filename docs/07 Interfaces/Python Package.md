---
type: design
status: superseded
tags: [interfaces, python]
updated: 2026-12-09
---

# Python Package (M12)

> Superseded 2026-12-09: the Python package (kiln-py) was removed by [[ADR-0015 Remove MCP Server, LLM Policy and Bindings]]. Kept as history.


`pip install kiln-mtg`, imported as `kiln_mtg` (the bare `kiln` name is taken on PyPI; see [[ADR-0013 Project Name]]). PyO3 + maturin wheels for macOS, Linux and Windows.

## Use cases
1. **Run experiments and analyze results** in notebooks: `run = kiln_mtg.sim.run("spec.yaml")` → `run.games_df()` (pandas/polars) for per-game and per-card tables. Parquet artifacts load directly.
2. **Custom policies in Python:** implement `decide(view, decision)`. It's slower (GIL and FFI per decision), so it suits research rather than bulk runs. Batched decision APIs can reduce overhead.
3. **RL research:** a gym-style environment (`reset`/`step`) over `PendingDecision`, with action masking from the legal-option list. Observation encoding is an open design question.

## Notes
- Release the GIL during engine-only stretches, and run batches in Rust threads.
- Keep it thin: logic stays in Rust.

## Related
[[Library API]] · [[Policy Interface]]
