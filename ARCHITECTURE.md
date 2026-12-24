# SnifferEngine Architecture Map

This document is the single-read map of SnifferEngine (`master` @ `911b54d`): layer topology, crate/package modules, core data flows, `build.rs` codegen pipelines, Cargo feature flags, runtime environment variables, CI scripts, and ADRs.

For contributor rules and agent guardrails, see [`AGENTS.md`](AGENTS.md) and [`CONTRIBUTING.md`](CONTRIBUTING.md).

---

## 1. System Layers & Dependency Graph

```mermaid
flowchart TD
    Host["Host Application (Desktop / Android)"] --> Engine["sniffer_engine (Unified Facade)"]
    Engine --> Desktop["sniffer_platform_desktop (winit + glutin)"]
    Engine --> Android["sniffer_platform_android (NativeActivity + JNI)"]

    Desktop --> Core["sniffer_core (AST, Taffy Layout, Physics, DataVault)"]
    Desktop --> Render["sniffer_render (Glow GL/GLES, Blur, Font Atlas)"]
    Desktop --> Plugin["sniffer_plugin (QuickJS Sandbox & Host Bridge)"]
    Desktop --> Pkg["sniffer_pkg (Static Built-ins & C ABI v1 Loader)"]
    Desktop --> Scroll["packages/scroll_view (pkg_scroll, static widget)"]
    Desktop --> Perf["packages/perf_monitor (pkg_perfmon, service)"]

    Android --> Core
    Android --> Render
    Android --> Plugin
    Android --> Pkg
    Android --> Scroll
    Android --> Perf
    Android --> Patched["patches/android-activity (0.6.1 local patch)"]

    Plugin --> Core
    Plugin --> Pkg
    Plugin --> Framework["framework/ (SnifferUI JS DSL -> sniffer_ui.js)"]
    Render --> Core
    Pkg --> Core
    Scroll --> Core
    Scroll --> Pkg
    Perf --> Core
    Perf --> Pkg
```

All workspace members are declared in [`Cargo.toml`](Cargo.toml) (Rust `1.100.1`, Edition 2024, resolver `"3"`).

---

## 2. Crate & Package Module Map

### `crates/sniffer_engine` — Unified Public Facade
- [`src/lib.rs`](crates/sniffer_engine/src/lib.rs): re-exports `core`, `render`, `plugin`, `pkg`, and target-selected `platform` (`sniffer_platform_desktop` on non-Android, `sniffer_platform_android` on Android). Provides `prelude` and entry points `run_desktop()` / `run_android(app)`.
- Tests: `tests/generic_app_integration_tests.rs`.

### `crates/sniffer_core` — Platform-Agnostic Core Engine
- `src/anim/` (`mod.rs`, `spring.rs`): analytical spring solver (`SpringConfig`, `SpringSimulation`, `TransitionManager`).
- `src/layout/mod.rs`: Flexbox layout built on Taffy `0.17` (`LayoutNode`, `calculate_layout`, `calculate_layout_with_taffy`, `collect_layout_rects`).
- `src/log/mod.rs`: `dev_log!` / `dev_err!` logging macros.
- `src/math/mod.rs`: `EdgeInsets`, `Point`, `Rect`, `ScreenMetrics`, `Size`.
- `src/physics/` (`coordinator.rs`, `indicator.rs`, `mod.rs`, `scroll.rs`, `sync.rs`, `velocity.rs`): momentum scrolling, rubber-band overscroll, snap-to-page, and zero-alloc-per-frame `ScrollTickCoordinator`.
- `src/profiler/mod.rs`: frame profiler and debug hitbox/overlay toggles.
- `src/render/mod.rs`: abstract `Renderer` trait and `ClipRegion`.
- `src/style/` (`layout.rs`, `mod.rs`, `parser.rs`, `props.rs`): `Style`, `Transform`, `Easing`, `FlexDirection`, `JustifyContent`, style parser.
- `src/sync.rs`: synchronization helpers.
- `src/text/mod.rs`: embedded default font (`fonts/audiowide.ttf`, `DEFAULT_FONT`).
- `src/types/` (`app.rs`, `element.rs`, `mod.rs`): declarative UI AST (`Element`, `Action`, `DismissDirection`, `ScrollDismissConfig`, `AppInfo`, viewport/version atomics).
- `src/ui/` (`data_map.rs`, `event.rs`, `mod.rs`, `style_map.rs`, `widget.rs`): `EventBus`, `UiEvent`, `WidgetId`, `fnv1a`, `DataMap`, `DataValue`, `StyleMap`.
- `src/vault/` (`files.rs`, `mod.rs`, `models.rs`): `DataVault` and `SystemTheme` state storage.
- `src/virtualization/mod.rs`: scroll-window virtualization.
- Benchmark: [`benches/frame_pipeline.rs`](crates/sniffer_core/benches/frame_pipeline.rs).

### `crates/sniffer_render` — OpenGL ES 3.0 / Glow Renderer
- `src/draw/` (`culling.rs`, `elements.rs`, `image_schemes.rs`, `mod.rs`): AABB culling (`is_aabb_visible`), `draw_ui`, hit-testing (`find_clicked_button*`, `find_hovered_button*`), custom image scheme registry (`ImageProtocolHandler`, `register_image_scheme`).
- `src/glow/` (`batching.rs`, `blur.rs`, `mod.rs`, `renderer_impl.rs`, `shaders.rs`, `text.rs`, `uniforms.rs`): `GlowRenderer`, instanced batching (`QuadBatch`, `ImageBatch`, `TextBatch`), Dual-Kawase `BlurPipeline` & `PingPongTarget`, `SdfClipData`.
- `src/glow/textures/` (`aliases.rs`, `atlas.rs`, `cache.rs`, `drawing.rs`, `mod.rs`): GPU texture atlas, LRU caching, and `MemoryTrimLevel`.
- `src/text/` (`font.rs`, `mod.rs`, `font_atlas/{atlas,discovery,mod,rasterizer,upload}.rs`): `swash`-backed glyph rasterization and atlas upload.
- `src/shaders/`: 20 paired GLSL files (`{shape,text,image,blur,glass}_{android,desktop}.{vs,fs}`).
- `src/secure/mod.rs`: shader/asset helpers.
- [`build.rs`](crates/sniffer_render/build.rs): embeds shaders into `OUT_DIR/shader_assets.rs`.
- Benchmark: [`benches/render_walk.rs`](crates/sniffer_render/benches/render_walk.rs).

### `crates/sniffer_plugin` — Sandboxed QuickJS Runtime & Host Bridge
- `src/js/engine.rs`, `plugin.rs`, `events.rs`, `mod.rs`: `JsPlugin`, `rquickjs` runtime (`maxMemoryMb` clamped `2..=64` MiB, atomic watchdog deadline `500ms` tick / `2000ms` init).
- `src/js/host_bridge.rs`: `HostPlatformBridge` trait (`get_application_list`, `launch_app`, `open_default_home_picker`, `request_permissions`, `wake`). Every platform method takes `caller_id: &str`.
- `src/js/permission_manager.rs`: capability constants and `permission_granted` / `has_launch_permission` / `is_baseline_permission` gating.
- `src/js/bindings_app/` (`apps.rs`, `ipc.rs`, `mod.rs`), `bindings_pkg.rs`, `bindings_ui.rs`, `bindings_vault.rs`: Rust-to-JS host functions (`host_set_ui_fast`, vault, package queries, IPC, app APIs).
- `src/js/preamble/` (`mod.rs`, `ipc.js`, `vault.js`, `system.js`, `timers.js`, `shared_view.js`): JS runtime preamble bundled and XOR-encrypted by `build.rs`.
- `src/loader/` (`android_loader.rs`, `fs_loader.rs`, `manifest.rs`, `mod.rs`): `PluginLoader` and SHA-256 manifest validation.
- `src/logger/` (`dedup.rs`, `formatter.rs`, `mod.rs`, `rate_limiter.rs`): console log formatting, deduplication, and rate limiting.
- `src/registry/mod.rs`: `PluginRegistry` event dispatch.
- `src/secure/mod.rs`: runtime XOR decryption helper (`decrypt()`).
- `src/trait/mod.rs`: `UiPlugin` trait and `WILDCARD_WIDGET_ID`.
- [`build.rs`](crates/sniffer_plugin/build.rs): bundles and XOR-encrypts preamble JS into `OUT_DIR/encrypted_assets.rs`.

### `crates/sniffer_pkg` — Native Package Layer (ADR 001 / ADR 002)
- `src/package/` (`mod.rs`, `c_abi/{adapter,mod,types}.rs`): `LauncherPackage`, `WidgetPackage`, `PackageMeta`, `PackageKind`, `MemoryTrimLevel`, and C ABI v1 `CApiPackageAdapter`.
- `src/manifest/` (`mod.rs`, `schema.rs`, `sha256.rs`): `PackageManifest` / `ManifestPackageKind` parsing and SHA-256 verification.
- `src/discovery/` (`loader.rs`, `mod.rs`, `resolver.rs`, `scanner.rs`): `PackageDiscovery` and trusted-directory manifest scanning.
- `src/loader/` (`android.rs`, `dylib.rs`, `mod.rs`): dynamic library loading (behind `dynamic` feature using `libloading`).
- `src/registry/` (`entries.rs`, `lifecycle.rs`, `mod.rs`, `registration.rs`): `PackageRegistry` lifecycle management.
- `src/error/mod.rs`: `PackageError`.

### `crates/sniffer_platform_desktop` — Desktop Host (`winit` + `glutin`)
- [`src/lib.rs`](crates/sniffer_platform_desktop/src/lib.rs): `DesktopHostBridge` (mocked app list / simulator permissions) and `run()`.
- `src/window/mod.rs`: `DesktopWindow` (`winit` + `glutin` OpenGL context setup).
- `src/app/` (`frame.rs`, `helpers.rs`, `icons.rs`, `mod.rs`, `run_loop.rs`, `state.rs`, `input/{drag,mod,mouse,pointer_up,scroll}.rs`): event loop, `AppState`, static & optional dynamic package loading (`SNIFFER_PACKAGES_DIR`).
- `src/input/mod.rs`: shared desktop input helpers.
- [`examples/gl_smoke.rs`](crates/sniffer_platform_desktop/examples/gl_smoke.rs): headless OpenGL smoke test runner used by `docker/gl-smoke.sh`.

### `crates/sniffer_platform_android` — Android Host (`NativeActivity` + JNI)
- **Host-compiled modules** (compiled on Linux/Windows/macOS `cargo test`):
  - `src/idle.rs`: `IdleDetector`.
  - `src/image_loader/` (`mod.rs`, `types.rs`, `worker.rs`): async image loading types/worker.
  - `src/input/` (`gestures.rs`, `key.rs`, `mod.rs`, `touch/{mod,release,scroll}.rs`): touch velocity and gesture logic.
  - `src/render_messages.rs`: UI-to-render thread message types.
- **`#[cfg(target_os = "android")]` modules** (compiled **only** via Android NDK targets):
  - `src/app/` (`actions.rs`, `bridge.rs`, `events.rs`, `frame.rs`, `mod.rs`, `physics_sync.rs`, `render_thread.rs`, `state.rs`): `android_main`, dedicated render thread, physics sync, `HostPlatformBridge` impl.
  - `src/jni/` (`mod.rs`, `bridge/{apps,mod,permissions,settings,wallpaper,icons/{decoder,mod,worker}}.rs`, `intent/{launcher,mod,system}.rs`): JNI bridges and Android intent launching.
  - `src/window/mod.rs`: EGL surface/window management.

### `packages/` — Built-in & Dynamic Native Packages
- [`packages/scroll_view`](packages/scroll_view/src/lib.rs) (`pkg_scroll`, `rlib` + `cdylib`): `ScrollViewPackage` implementing `WidgetPackage` (`constants.rs`, `physics.rs`, `render.rs`, `state.rs`). `PackageManifest.toml` declares `kind = "widget"`; statically linked under C ABI v1.
- [`packages/perf_monitor`](packages/perf_monitor/src/lib.rs) (`pkg_perfmon`, `rlib` + `cdylib`): `PerfMonitorPackage` implementing `LauncherPackage` (`c_abi.rs`, `constants.rs`, `query.rs`, `worker.rs`). `PackageManifest.toml` declares `kind = "service"` and `symbol = "sniffer_package_v1_create"`; statically linked as Tier 1 and dynamically loadable as Tier 2 on desktop.

### `framework/` — `SnifferUI` Declarative JS DSL (Zero npm)
- Modular sources (concatenated in this exact order by [`scripts/build_framework.mjs`](scripts/build_framework.mjs)):
  1. `framework/core.js` — `SnifferUI` runtime core, shallow `setState` (with `{ structural: true }` opt-in and `forceUpdate(true)`).
  2. `framework/channels.js` — IPC channel helpers.
  3. `framework/style.js` — style helper shims.
  4. `framework/dsl.js` — declarative UI element builders (`Container`, `ScrollView`, `Label`, etc.).
  5. `framework/system.js` — host/system helpers.
- Generated bundle: `framework/sniffer_ui.js` (**do not edit directly**).
- TypeScript declarations: `framework/types.d.ts` (drift-checked by [`scripts/check_framework_types.mjs`](scripts/check_framework_types.mjs)).

### `patches/android-activity` — Locally Patched Dependency
- Vendored `android-activity` `0.6.1`, wired via `[patch.crates-io]` in root [`Cargo.toml`](Cargo.toml).
- Local changes tracked in `patches/android-activity/local-modifications.patch` (transparent `WINDOW_FORMAT_RGBA_8888` window + crash-resilient raw JNI bootstrap; `android-games-sdk/` stripped).
- Maintenance guide: [`patches/README.md`](patches/README.md).

---

## 3. Core Data Flows

### 3.1 Frame & Render Pipeline
1. Plugin produces a declarative `Element` AST tree (via `host_set_ui_fast` or Rust API).
2. `sniffer_core::layout` computes Flexbox geometry via Taffy `0.17`.
3. `sniffer_core::anim::TransitionManager` advances spring animations; `sniffer_core::physics::ScrollTickCoordinator` updates scroll offsets, snap-to-page state, and indicator position using reused buffers (zero steady-state heap allocations).
4. `sniffer_render::draw::draw_ui` walks the tree with AABB culling (`is_aabb_visible`) and hierarchical scissor/SDF clipping.
5. `GlowRenderer` records instanced `QuadBatch`, `ImageBatch`, and `TextBatch` draws, runs multi-pass Dual-Kawase `BlurPipeline` passes where requested, pulls glyphs from `font_atlas`, and swaps the GL/GLES framebuffer.

### 3.2 Input & Gesture Pipeline
1. Platform backend (`winit` on Desktop, `NativeActivity` on Android) captures pointer, wheel, touch, and key events.
2. Scroll/drag handlers update velocity trackers, `ScrollPhysics`, and `ScrollDismissConfig` handoff targets.
3. Hit-testing (`sniffer_render::draw::find_clicked_button_with_scroll` / `find_hovered_button_with_scroll`) maps coordinates back to `WidgetId`s.
4. Events dispatch through `EventBus` and `PluginRegistry` into QuickJS `SnifferUI.on` / `onDismiss` callbacks.
5. Async updates call `HostPlatformBridge::wake()` to wake idle event loops reactively.

### 3.3 QuickJS Plugin & `SnifferUI` Bridge
1. `PluginLoader` validates plugin and framework scripts against manifest SHA-256 digests before evaluation.
2. `JsPlugin` creates a memory-capped `rquickjs` runtime (`maxMemoryMb` clamped `2..=64` MiB) guarded by an atomic execution deadline (`500ms` tick, `2000ms` init).
3. Runtime decrypts and loads `IPC_PREAMBLE_JS`, then loads `framework/sniffer_ui.js`.
4. `SnifferUI.start` renders initial AST; shallow `SnifferUI.setState` triggers re-renders sent through `host_set_ui_fast`.
5. Host operations cross `bindings_app` / `bindings_vault` / `bindings_pkg` → `permission_manager` capability check (with `caller_id`) → `HostPlatformBridge` platform implementation.

### 3.4 Native Package Lifecycle (Tier 1 & Tier 2)
- **Tier 1 (Static built-ins, all platforms):** `pkg_scroll` (`WidgetPackage`) and `pkg_perfmon` (`LauncherPackage`) are compiled into the host and registered directly with `PackageRegistry`.
- **Tier 2 (Dynamic services, Desktop default via `dynamic-packages`):** Host scans `SNIFFER_PACKAGES_DIR` via `PackageDiscovery` → parses `PackageManifest.toml` → verifies SHA-256 digest, canonical path containment, and directory permissions → loads shared library and resolves `sniffer_package_v1_create` → verifies `"SNIF"` magic (`[0x53, 0x4E, 0x49, 0x46]`) and `abi_version == 1` before invoking any vtable hook → wraps in `CApiPackageAdapter` → unloads strictly via guest-owned `vtable.destroy`. Dynamic widgets are rejected under ABI v1.

---

## 4. Build-Time Codegen Pipelines (`build.rs`)

| Crate | Build Script | Inputs | Output (`OUT_DIR`) | Behavior & Rule |
| --- | --- | --- | --- | --- |
| `sniffer_plugin` | [`crates/sniffer_plugin/build.rs`](crates/sniffer_plugin/build.rs) | `src/js/preamble/{ipc,vault,system,timers,shared_view}.js` | `encrypted_assets.rs` (`IPC_PREAMBLE_JS`) | Concatenates files with `\n`, XOR-encrypts with `0x5A`, decrypted at runtime via `crate::secure::decrypt()`. New preamble JS files are ignored until added to `preamble_files`. |
| `sniffer_render` | [`crates/sniffer_render/build.rs`](crates/sniffer_render/build.rs) | 20 files in `src/shaders/` (`{shape,text,image,blur,glass}_{android,desktop}.{vs,fs}`) | `shader_assets.rs` | Generates `include_str!` constants from explicit `shader_files` table and validates UTF-8 at build time. Always add paired Android + Desktop `.vs`/`.fs` entries. |

---

## 5. Cargo Feature & Platform Matrix

| Crate | `default` | Custom Features | Forwarding / Platform Notes |
| --- | --- | --- | --- |
| `sniffer_engine` | `["dynamic-packages"]` | `dynamic-packages`, `devkit` | `dynamic-packages` forwards `sniffer_pkg/dynamic` + `sniffer_platform_desktop/dynamic-packages`. `devkit` forwards to `core`, `render`, `plugin`, `desktop`, `android`. |
| `sniffer_core` | `[]` | `devkit` | Platform-agnostic. |
| `sniffer_render` | `[]` | `devkit` | Forwards `sniffer_core/devkit`. |
| `sniffer_plugin` | `[]` | `devkit` | Forwards `sniffer_core/devkit`. `ndk` dep is Android-only. |
| `sniffer_pkg` | `[]` | `dynamic` | `dynamic = ["dep:libloading"]`; disabled on Android by default. |
| `sniffer_platform_desktop` | `["dynamic-packages"]` | `dynamic-packages`, `devkit` | `dynamic-packages = ["sniffer_pkg/dynamic"]`. |
| `sniffer_platform_android` | `[]` | `devkit` | `app`, `jni`, `window`, and GPU/plugin/pkg/NDK deps are gated behind `#[cfg(target_os = "android")]` — **not compiled on host `cargo test`**. |
| `pkg_scroll` (`packages/scroll_view`) | — | — | `crate-type = ["rlib", "cdylib"]`. Static widget under ABI v1. |
| `pkg_perfmon` (`packages/perf_monitor`) | — | — | `crate-type = ["rlib", "cdylib"]`. Exports `sniffer_package_v1_create`. |

CI verifies default features, `--features devkit`, and `--no-default-features` on Linux, Windows, and macOS ARM64, plus 4 Android NDK ABIs (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`, `i686-linux-android`).

---

## 6. Runtime & Build Environment Variables

| Variable | Owning File(s) | Default / Values | Purpose |
| --- | --- | --- | --- |
| `SNIFFER_PACKAGES_DIR` | `crates/sniffer_platform_desktop/src/app/state.rs` | Unset | Trusted root directory scanned for desktop dynamic C ABI v1 service packages. |
| `SNIFFER_SMOKE_TEST_FRAMES` | `crates/sniffer_platform_desktop/src/app/run_loop.rs`, `examples/gl_smoke.rs` | Unset (`3` in `gl-smoke.sh`) | Runs for N frames and exits automatically for smoke tests. |
| `SNIFFER_SCREENSHOT_PATH` | `crates/sniffer_platform_desktop/src/app/run_loop.rs`, `examples/gl_smoke.rs`, `docker/gl-smoke.sh` | Unset (`smoke_screenshot.png` in `gl-smoke.sh`) | Writes captured PNG framebuffer on smoke exit. |
| `SNIFFER_WINDOW_TITLE` | `crates/sniffer_platform_desktop/src/window/mod.rs` | `"SnifferEngine"` | Overrides desktop window title. |
| `SNIFFER_DEBUG_HITBOXES` / `SNIFFER_DEBUG_OVERLAYS` | `crates/sniffer_core/src/profiler/mod.rs` | Unset | Enables debug hitbox/overlay visualization. |
| `SNIFFER_TEST_PKG_SO` | `crates/sniffer_pkg/tests/dynamic_load.rs` | Unset | Explicit shared library path override for dynamic loader integration test. |
| `GL_SMOKE_PROFILE` | `docker/gl-smoke.sh` | `dev` (`dev` \| `release`) | Selects build profile for headless `gl_smoke` execution. |
| `BINDGEN_EXTRA_CLANG_ARGS_<target>` | `.github/workflows/check.yml`, `nix/shell-hook.nix` | Set per ABI | Clang `--target=...` flags required by `rquickjs` bindgen under `cargo-ndk`. |
| `NIX_PIN_MAX_AGE` / `NIX_PIN_AGE_ENFORCE` | `scripts/nix_pin_age.sh` | `90` days / unset (`1` = fail) | Controls Nix pin staleness warning or hard failure. |

---

## 7. Scripts, CI Workflows & ADR Index

### Scripts
- **Quality gates:** [`scripts/check.sh`](scripts/check.sh) (8 gates), [`scripts/check.ps1`](scripts/check.ps1) (Windows PowerShell parity), [`scripts/purity_gate.sh`](scripts/purity_gate.sh).
- **Framework (zero npm):** [`scripts/framework_gate.sh`](scripts/framework_gate.sh), [`scripts/build_framework.mjs`](scripts/build_framework.mjs), [`scripts/check_framework_types.mjs`](scripts/check_framework_types.mjs).
- **Performance:** [`scripts/perf_gate.sh`](scripts/perf_gate.sh) (5 Criterion 120 Hz tripwires).
- **Environment parity & pins:** [`scripts/android_parity_gate.sh`](scripts/android_parity_gate.sh), [`scripts/nix_pin_age.sh`](scripts/nix_pin_age.sh), [`scripts/update-nix-pins.sh`](scripts/update-nix-pins.sh), [`scripts/update-docker-pins.sh`](scripts/update-docker-pins.sh), [`docker/android-parity.sh`](docker/android-parity.sh), [`docker/gl-smoke.sh`](docker/gl-smoke.sh).
- **Supply-chain & patches:** [`.github/scripts/check_dependency_age.py`](.github/scripts/check_dependency_age.py), [`.github/scripts/check_patched_crates.py`](.github/scripts/check_patched_crates.py).

### GitHub Actions Workflows
- [`.github/workflows/check.yml`](.github/workflows/check.yml) — path-filtered via [`.github/paths.yaml`](.github/paths.yaml); runs pre-flight (`purity_gate`, `actionlint`, `gitleaks`, `dependency-review`, `fmt`, `framework_gate`, `typos`, `cargo-deny`, `cargo-machete`, manifest/integration/stress tests, 24h dep age gate), 4-platform builds (Linux, Windows, macOS ARM64, Android 4 ABIs), `perf-gates`, blocking `coverage` (`--fail-under-lines 55`), advisory VirusTotal scan, and consolidated `ci-gate`. Note: docs-only PRs skip `pre-flight` (including `typos`).
- [`.github/workflows/docker.yml`](.github/workflows/docker.yml) — in-container `scripts/check.sh`, Android parity/cross-checks, headless `gl-smoke.sh`, and base-digest drift checks.
- [`.github/workflows/nix.yml`](.github/workflows/nix.yml) — `nix-shell --pure` validation of `scripts/check.sh`, pin parity, and weekly drift tracking.
- [`.github/workflows/patch-freshness.yml`](.github/workflows/patch-freshness.yml) — weekly strict audit of `patches/` against upstream crates.io releases and local patch integrity.
- [`.github/dependabot.yml`](.github/dependabot.yml) — weekly grouped updates (`rquickjs-ecosystem`, `rust-dependencies`, `actions-dependencies`).

### Architecture Decision Records & Environment Guides
| Document | Status on `master` | Topic |
| --- | --- | --- |
| [`crates/sniffer_pkg/docs/adr_001_c_abi_package_contract.md`](crates/sniffer_pkg/docs/adr_001_c_abi_package_contract.md) | Accepted | Versioned C ABI v1 contract (`"SNIF"`, vtable, guest `destroy`, SHA-256). |
| [`crates/sniffer_pkg/docs/adr_002_package_loading_model.md`](crates/sniffer_pkg/docs/adr_002_package_loading_model.md) | Proposed (header on `master` `911b54d`; code implemented in Plan 0003) | Two-tier package model: static built-ins + desktop dynamic services only under ABI v1. |
| [`nix/docs/adr_001_nix_environment_style.md`](nix/docs/adr_001_nix_environment_style.md) | Accepted | Classic pinned Nix over flakes. |
| [`nix/docs/adr_002_android_build_interface.md`](nix/docs/adr_002_android_build_interface.md) | Accepted | `cargo-ndk` as the sole Android build interface. |
| [`nix/docs/adr_003_windows_musl_cross_toolchains.md`](nix/docs/adr_003_windows_musl_cross_toolchains.md) | Accepted | MSVC CI runner as the Windows oracle (no MinGW/musl cross). |
| [`docker/docs/adr_001_base_image_and_toolchain.md`](docker/docs/adr_001_base_image_and_toolchain.md) | Accepted | Digest-pinned Debian base image and toolchain setup. |
| [`docker/docs/adr_002_promotion_and_registry.md`](docker/docs/adr_002_promotion_and_registry.md) | Accepted | Container promotion and registry policy. |
| [`nix/README.md`](nix/README.md) | Active | Nix shell entry points and pin-bump guide. |
| [`patches/README.md`](patches/README.md) | Active | Vendored `android-activity` patch registry and update procedure. |
