---
name: hot-path-performance
description: >-
  Enforces SnifferEngine's 120 Hz zero-heap-allocation hot-path rules, runs
  Criterion regression tripwires (scripts/perf_gate.sh), and validates QuickJS
  memory/GC stress limits. Use when editing layout, physics, spring animation,
  render-walk, hit-test, scroll/touch input loops, or plugin JS bridge hot paths.
---

# Hot-Path Performance (120 Hz Discipline)

At 120 Hz the total frame budget is **8.33 ms**. Every per-frame allocation or algorithmic regression risks dropped frames and thermal throttling on Android.

## 1. Hot-Path Coding Rules

Inside per-frame loops (`sniffer_core::{layout,anim,physics}`, `sniffer_render::{draw,glow}`, `sniffer_platform_{desktop,android}/src/app/frame.rs`, and touch/pointer move handlers):

- **Zero steady-state heap allocations:** Do not call `String::clone`, `format!`, or allocate temporary `Vec` / `HashMap` inside tick, render-walk, or input-move loops.
- **Reuse pre-allocated buffers:** Follow the `ScrollTickCoordinator` pattern (`crates/sniffer_core/src/physics/coordinator.rs`) — hold scratch buffers on state structs and `clear()` them each frame.
- **Prefer zero-copy borrows:** Use `as_deref()`, slices, and indices instead of cloning `Element` subtrees or strings.
- **Keep JS → Rust updates shallow:** Preserve `SnifferUI.setState`'s shallow check and fast AST deserialization (`host_set_ui_fast`).

## 2. Running the 120 Hz Performance Gate

```bash
bash scripts/perf_gate.sh
```

[`scripts/perf_gate.sh`](../../../scripts/perf_gate.sh) runs 5 Criterion benchmarks in quick mode (`--warm-up-time 0.1 --measurement-time 1`) and fails if any mean exceeds its ceiling:

| Benchmark | Crate / Bench File | Ceiling |
| --- | --- | --- |
| `layout/full_tree` | `sniffer_core` / `frame_pipeline` | `5,000,000 ns` (5.0 ms) |
| `layout/window_culled_tree` | `sniffer_core` / `frame_pipeline` | `1,500,000 ns` (1.5 ms) |
| `transform/200_springs_tick_120hz` | `sniffer_core` / `frame_pipeline` | `500,000 ns` (0.5 ms) |
| `render_walk/full_tree` | `sniffer_render` / `render_walk` | `100,000 ns` (0.1 ms) |
| `render_walk/hit_test_full_tree` | `sniffer_render` / `render_walk` | `10,000 ns` (0.01 ms) |

Run targeted benchmarks directly when iterating:
```bash
cargo bench -p sniffer_core --bench frame_pipeline -- layout/full_tree
cargo bench -p sniffer_render --bench render_walk -- render_walk/full_tree
```

## 3. Physics & QuickJS Memory/GC Gates

```bash
# 120 Hz physics benchmark test suite
cargo test --locked -p sniffer_core --test physics_120hz_benchmark_tests

# QuickJS memory quota & GC stress gate (also run in CI pre-flight)
cargo test --locked -p sniffer_plugin --test plugin_stress_tests
```

## 4. Diagnosing Regressions

1. Isolate which phase crossed its ceiling (layout, transform, render walk, or hit-test).
2. Inspect `git diff` for newly introduced cloning, string formatting, unculled tree walks, broken instanced batching, or lock contention.
3. Re-run `bash scripts/perf_gate.sh` to confirm the regression is resolved without relaxing tripwire ceilings. Never raise a ceiling in `scripts/perf_gate.sh` unless explicitly approved by the maintainer with recorded baseline measurements.
