---
name: render-and-shaders
description: >-
  Maintains paired Android GLES 3.0 and Desktop GL shaders, sniffer_render's
  build.rs shader embedding table, instanced batching, Dual-Kawase blur, font
  atlas, and headless GL smoke verification. Use when editing GLSL shaders,
  crates/sniffer_render/, or verifying visual rendering without a physical GPU.
---

# Rendering & Paired GLSL Shaders

`sniffer_render` targets both **Desktop OpenGL** and **Android OpenGL ES 3.0** via `glow`. All shader changes must keep both targets in parity and registered in `build.rs`.

## 1. Paired Shader Architecture

Shaders live under `crates/sniffer_render/src/shaders/` as **20 paired files** (5 pipelines × 2 targets × 2 stages):

- `shape_{android,desktop}.{vs,fs}`
- `text_{android,desktop}.{vs,fs}`
- `image_{android,desktop}.{vs,fs}`
- `blur_{android,desktop}.{vs,fs}`
- `glass_{android,desktop}.{vs,fs}`

[`crates/sniffer_render/build.rs`](../../../crates/sniffer_render/build.rs) reads the explicit `shader_files` table, validates UTF-8 at build time, and emits `OUT_DIR/shader_assets.rs` (`include_str!`).

### Rules When Changing or Adding Shaders
1. Always update **both** `*_android` (GLES 3.0) and `*_desktop` (Desktop GL) variants together — never let uniforms, attribute locations, or outputs drift.
2. If adding a **new** shader file, add its `(filename, CONST_NAME)` tuple to `shader_files` in `crates/sniffer_render/build.rs`. Unlisted shader files are never embedded.
3. Ensure files are valid UTF-8 (non-UTF-8 files fail `build.rs` immediately).
4. Update [`ARCHITECTURE.md`](../../../ARCHITECTURE.md) if the shader table changes (Doc-Sync rule).

## 2. Renderer Safety & Batching Invariants

- **Document all GL `unsafe` blocks:** Every `glow` / raw OpenGL call must carry an accurate `// SAFETY:` comment (`undocumented_unsafe_blocks = "deny"`).
- **Preserve instanced batching:** Avoid breaking `QuadBatch`, `ImageBatch`, or `TextBatch` flush boundaries in `crates/sniffer_render/src/glow/batching.rs`.
- **Keep Dual-Kawase blur and clipping coherent:** Verify changes touching `blur.rs` or `SdfClipData` with unit tests.
- **Avoid per-frame allocations:** No temporary `Vec` / `String` allocations in `draw_ui` or flush loops (see `hot-path-performance`).

## 3. Verification

### Unit tests & benchmarks
```bash
cargo test --locked -p sniffer_render --all-features
cargo clippy --locked -p sniffer_render --all-targets --all-features -- -D warnings
bash scripts/perf_gate.sh   # checks render_walk/full_tree & hit_test_full_tree
```

### Headless GL Smoke (no GPU / no physical display)
[`docker/gl-smoke.sh`](../../../docker/gl-smoke.sh) runs [`examples/gl_smoke.rs`](../../../crates/sniffer_platform_desktop/examples/gl_smoke.rs) under `xvfb-run` + Mesa `llvmpipe` and verifies the output is a non-trivial PNG (`> 1000` bytes):

```bash
# Inside the Docker dev container (exact CI parity)
docker compose run --rm dev bash docker/gl-smoke.sh

# Or directly on a Linux host with xvfb + xauth + Mesa llvmpipe installed
bash docker/gl-smoke.sh 3
```

Optional overrides:
- `GL_SMOKE_PROFILE=release` (defaults to `dev` to reuse cached build artifacts).
- `SNIFFER_SMOKE_TEST_FRAMES=<N>` (default `3` in `gl-smoke.sh`).
- `SNIFFER_SCREENSHOT_PATH=<path>` (defaults to `smoke_screenshot.png`).

## 4. Pitfalls

- **Host test blind spot for Android shaders:** Desktop smoke runs only compile `*_desktop.{vs,fs}`. Always verify GLES 3.0 qualifiers/version directives and run Android checks via the `android-cross-platform` skill when changing shaders.
- **Missing `xauth`:** `xvfb-run` fails if `xauth` is not installed (fixed in the Docker image; rebuild with `docker compose build` if hit).
