# SnifferEngine

> A lightweight, declarative embedded UI, physics, and graphics engine written in Rust, featuring VSync-synchronized display pacing, sandboxed QuickJS (`SnifferUI`) plugins, and OpenGL ES / Glow rendering.

[![CI](https://github.com/GreenKod/snifferengine/actions/workflows/check.yml/badge.svg)](https://github.com/GreenKod/snifferengine/actions/workflows/check.yml)
[![Rust 2024 Edition](https://img.shields.io/badge/rust-2024%20edition-orange.svg)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Android%20%7C%20Linux%20%7C%20Windows%20%7C%20macOS-lightgrey.svg)](#requirements)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

SnifferEngine provides a single unified Rust facade (`sniffer_engine`) and a zero-boilerplate JavaScript UI DSL (`SnifferUI`) for building high-frame-rate, physics-driven native applications on Android (`NativeActivity`) and Desktop (`winit` + `glutin`) without a JVM, WebView, or Gradle stack.

---

## Key Capabilities

- **Display-Synchronized Physics & Transitions:** Analytical critically/under-damped spring solver (`TransitionManager`), friction/fling momentum scrolling, rubber-band overscroll, horizontal/vertical page snapping, and configurable `ScrollDismissConfig` handoff gestures.
- **Zero-Boilerplate Declarative JS UI (`SnifferUI`):** Write reactive UI plugins in vanilla JavaScript (`SnifferUI.start`, `SnifferUI.setState`, `SnifferUI.on`) executed inside a memory-capped, watchdog-protected QuickJS runtime with direct Rust AST deserialization (`host_set_ui_fast`).
- **OpenGL ES 3.0 / Glow Renderer:** Instanced geometry batching, SDF and color emoji font atlas caching, multi-pass Dual-Kawase frosted glass backdrop blur, and hierarchical scissor/stencil clipping.
- **Single Facade Crate:** Host applications depend only on `sniffer_engine` (`sniffer_engine::prelude::*`, `sniffer_engine::run_desktop()`, `sniffer_engine::run_android(app)`).
- **Versioned C ABI Native Services:** Build with statically linked packages, or opt into runtime `.so` / `.dll` **service** packages on desktop through the versioned C ABI (`sniffer_pkg`, ADR 001/002). Native widgets stay statically linked under ABI v1.

---

## Architecture

> For a complete module-by-module map, data flows, build-time codegen pipelines, Cargo feature matrix, and runtime environment variables, see [ARCHITECTURE.md](ARCHITECTURE.md).

```mermaid
flowchart TD
    Host["Host Application (e.g. SnifferLauncher or Custom App)"] --> Facade["sniffer_engine (Unified Facade)"]
    Facade --> Android["sniffer_platform_android (NativeActivity & JNI)"]
    Facade --> Desktop["sniffer_platform_desktop (winit + glutin)"]
    Android --> Core["sniffer_core (UI AST, Taffy Layout, Spring & Scroll Physics)"]
    Desktop --> Core
    Android --> Render["sniffer_render (Glow OpenGL ES, Blur, Font Atlas)"]
    Desktop --> Render
    Android --> Plugin["sniffer_plugin (QuickJS Sandbox & Host Bridge)"]
    Desktop --> Plugin
    Plugin --> Framework["framework/ (SnifferUI Declarative JS DSL)"]
    Facade --> Pkg["sniffer_pkg & packages/* (scroll_view, perf_monitor)"]
```

### Workspace Crates

| Crate / Directory                                                    | Responsibility                                                                                                |
| -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| [`crates/sniffer_engine`](crates/sniffer_engine)                     | Unified public facade crate (`core`, `render`, `plugin`, `pkg`, `platform`, `prelude`).                       |
| [`crates/sniffer_core`](crates/sniffer_core)                         | Platform-agnostic UI AST (`Element`), Flexbox layout (`Taffy`), spring/scroll physics, and `DataVault`.       |
| [`crates/sniffer_render`](crates/sniffer_render)                     | OpenGL / Glow renderer, Dual-Kawase backdrop blur, text shaping, and batching.                                |
| [`crates/sniffer_plugin`](crates/sniffer_plugin)                     | Sandboxed QuickJS runtime, capability permission manager, watchdog, and SHA-256 manifest loader.              |
| [`crates/sniffer_pkg`](crates/sniffer_pkg)                           | Two-tier package model (ADR 002): static built-ins plus a versioned C ABI v1 dynamic **service** loader on desktop (ADR 001), with SHA-256 verification. |
| [`crates/sniffer_platform_android`](crates/sniffer_platform_android) | Android `NativeActivity` event loop, multi-pointer velocity tracker, and JNI bridge.                          |
| [`crates/sniffer_platform_desktop`](crates/sniffer_platform_desktop) | Desktop windowing, input simulation, and headless/visual smoke testing runner.                                |
| [`packages/scroll_view`](packages/scroll_view)                       | Native scroll container package (`pkg_scroll`).                                                               |
| [`packages/perf_monitor`](packages/perf_monitor)                     | Frame-time and memory telemetry package (`pkg_perfmon`).                                                      |
| [`framework/`](framework)                                            | `SnifferUI` declarative JavaScript runtime (`sniffer_ui.js`, `core.js`, `types.d.ts`).                        |

### Native Packages

`pkg_scroll` and `pkg_perfmon` are compiled in as built-ins. Desktop builds can additionally load C ABI v1 **service** packages at runtime: point `SNIFFER_PACKAGES_DIR` at a trusted directory whose subdirectories each contain a `PackageManifest.toml` and the matching `.so` / `.dll`. Native widgets are statically linked under ABI v1; dynamic widgets await a future ABI v2. See [`crates/sniffer_pkg/docs/adr_002_package_loading_model.md`](crates/sniffer_pkg/docs/adr_002_package_loading_model.md).

---

## Quick Start

### 1. Embedding `sniffer_engine` in a Host Application

Add `sniffer_engine` to your host application's `Cargo.toml`:

```toml
[dependencies]
sniffer_engine = { path = "../snifferengine/crates/sniffer_engine" }
```

Desktop entry point (`src/main.rs`):

```rust
fn main() {
    sniffer_engine::run_desktop();
}
```

Android entry point (`src/lib.rs`):

```rust
#[cfg(target_os = "android")]
use android_activity::AndroidApp;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    sniffer_engine::run_android(app);
}
```

### 2. Building Declarative UI in JavaScript (`SnifferUI`)

```javascript
SnifferUI.start(
  (state) => {
    return Container({
      id: "sheet_card",
      style: {
        width: pct(100),
        height: pct(100),
        background_color: "#12131A",
        transition: { duration: 260, spring: { stiffness: 320, damping: 26 } },
      },
      children: [
        ScrollView({
          id: "main_scroll",
          rubber_band: 0.55,
          dismiss_config: {
            direction: "Down",
            threshold: 75.0,
            target_container_id: "sheet_card",
            action_event: "close_sheet",
          },
          children: [
            Label({
              id: "counter_btn",
              text: "Clicks: " + state.count,
              style: { font_size: 20, text_color: "#FFFFFF" },
            }),
          ],
        }),
      ],
    });
  },
  { count: 0, sheetOpen: true },
);

SnifferUI.on("Click", "counter_btn", () => {
  SnifferUI.setState({ count: SnifferUI.getState().count + 1 });
  return true;
});

SnifferUI.onDismiss("close_sheet", () => {
  SnifferUI.setState({ sheetOpen: false });
  return true;
});
```

> **State updates are shallow.** `SnifferUI.setState` re-renders when a
> top-level value changes by primitive value or reference. Mutating a nested
> object/array in place (`SnifferUI.getState().items.push(x)`) is intentionally
> not detected by default for performance; replace the container
> (`setState({ items: [...] })`), call `SnifferUI.forceUpdate(true)` after the
> mutation, or opt into bounded structural comparison with
> `SnifferUI.setState(patch, { structural: true })`.

---

## Development Environment (Nix)

One command, everything included, nothing floating:

```bash
nix-shell                            # host environment: pinned Rust 1.100.1 (parsed
                                     # from rust-toolchain.toml), GL/X11/Wayland
                                     # libraries, build tools, check.sh runtime
nix-shell --run "cargo test"         # one command inside, no interactive shell
nix-shell shell-android.nix          # Android cross environment: pinned SDK/NDK
                                     # (26.1.10909125), ANDROID_* + BINDGEN exports
```

Both shells hard-assert on entry that `rustc`/`cargo`/`cargo-clippy`
resolve into the pinned toolchain, so a host toolchain cannot silently
shadow the environment. CI proves the whole thing continuously:
[`.github/workflows/nix.yml`](.github/workflows/nix.yml) runs the full
`scripts/check.sh` inside `nix-shell --pure` on every change to the Nix
surface and weekly on a schedule.

**direnv (optional):** with direnv + nix-direnv installed, an `.envrc`
containing `use nix` (or `use nix shell-android.nix`) activates the
environment automatically on `cd`.

Pin bumps and maintenance have their own guide:
[`nix/README.md`](nix/README.md).

### Troubleshooting

| Symptom | Meaning / fix |
| ------- | ------------- |
| `Toolchain parity FAILED` or `Toolchain resolution FAILED` on shell entry | A host toolchain is shadowing the pinned one; the hook prints expected vs resolved. Run builds inside `nix-shell`, not on the host PATH. |
| `error: toolchain '1.100.1-…' is not installed` (a rustup message) | A rustup shim was reached — cargo consults `$CARGO_HOME/bin` before `PATH`. The shell hook neutralizes this; seeing the error means the command ran **outside** the Nix shell. |
| `NDK layout missing at …` on entering the android shell | The composed SDK lacks the NDK layout. Check the pinned versions against CI: `bash scripts/android_parity_gate.sh`. |
| Android SDK license / unfree error | The SDK needs `allowUnfree` + `android_sdk.accept_license`, centralized in `shell-android.nix` config — do not remove them. |
| `hash mismatch` when Nix downloads a pin | A hand-edited hash. `fetchTarball` verifies the NAR hash of the unpacked tree; regenerate pins with `bash scripts/update-nix-pins.sh`, never by hand. |

---

## Development & Quality Checks

Run the local pre-flight verification script before submitting changes:

```bash
bash ./scripts/check.sh
```

> The script is committed without an executable bit (the same convention the
> consolidated CI follows), so invoke it through `bash` on every platform.

Or run the individual checks manually:

```bash
# 1. Verify no application-specific leaks exist in engine crates
! grep -ri "app_drawer" crates/ framework/

# 2. Check formatting
cargo fmt --all --check

# 3. Run strict Clippy linter across all workspace targets
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings

# 4. Run all unit and integration tests
cargo test --locked --workspace --all-features
```

---

## Docker Development Environment

The `docker/` directory packages the complete dependency contract — Debian
system libraries, the Rust toolchain from [`rust-toolchain.toml`](rust-toolchain.toml),
and the pinned Android SDK/NDK — into one reproducible image. It is the
container twin of the Nix shell: pick whichever fits your machine (see
[Choosing Your Development Environment](CONTRIBUTING.md#choosing-your-development-environment)).

Requirements: Docker Engine 23+ with the Compose v2 plugin (BuildKit is the
default). No host-side Rust, Android SDK, or system libraries are needed.

### Build and run the quality gates

```bash
docker compose build
docker compose run --rm dev bash ./scripts/check.sh
```

This runs the same 8-gate contract as CI **inside** the image: purity, `fmt`,
framework JavaScript syntax, workspace compilation, strict `clippy`, tests,
unused dependencies, and patched-crate freshness. The Android SDK/NDK pins are
asserted against `.github/workflows/check.yml` before any cross-compilation.

### Interactive shell and hybrid workflow

```bash
docker compose run --rm dev bash
```

A productive pattern is **edit on the host, run in the container**: your host
editor and rust-analyzer stay responsive, while builds, tests, and Android
cross-checks execute against the exact CI environment.

### Android cross-compilation

The image ships the SDK/NDK versions pinned in `check.yml` (NDK 26.1,
build-tools 34.0.0, platform android-34) plus the four Rust Android targets and
`cargo-ndk`:

```bash
docker compose run --rm dev \
  cargo ndk --target aarch64-linux-android clippy --locked --workspace --all-targets -- -D warnings
docker compose run --rm dev bash docker/android-parity.sh   # image-vs-check.yml drift assert
```

### Headless graphics smoke

The image includes `xvfb` and Mesa's llvmpipe, so the desktop renderer can be
proven without a GPU or display:

```bash
docker compose run --rm dev bash docker/gl-smoke.sh
```

The example renders a full-screen triangle through the production
`DesktopWindow` stack, reads the framebuffer back, asserts the center pixel,
and writes `smoke_screenshot.png`. CI runs the same script and uploads the
screenshot as an artifact.

### Cache volumes

`docker-compose.yml` keeps three named volumes outside the image and outside
the host filesystem:

| Volume | Container path | Purpose |
| --- | --- | --- |
| `cargo-registry` | `/usr/local/cargo/registry` | crates.io downloads |
| `cargo-git` | `/usr/local/cargo/git` | git dependencies |
| `dev-target` | `/workspace/target` | container build artifacts (shadows the host `target/`) |

They persist across `run` invocations and are removed with
`docker compose down -v`. The image itself contains no build caches.

### X11 / Wayland forwarding (interactive windows)

The container starts as root and has no display by default. For desktop GUI
runs, forward the host socket:

```bash
# X11 (the container runs as root; grant only that local user)
xhost +SI:localuser:root
docker compose run --rm \
  -e DISPLAY -v /tmp/.X11-unix:/tmp/.X11-unix:rw dev bash
xhost -SI:localuser:root
```

```bash
# Wayland (compositor-provided socket)
docker compose run --rm \
  -e WAYLAND_DISPLAY -e XDG_RUNTIME_DIR=/tmp/runtime-root \
  -v "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY:/tmp/runtime-root/$WAYLAND_DISPLAY" \
  dev bash
```

If hardware acceleration is unavailable or the GL driver misbehaves, force the
software path with `-e LIBGL_ALWAYS_SOFTWARE=1 -e GALLIUM_DRIVER=llvmpipe` —
the same configuration the headless smoke uses.

### Pin maintenance

Every external input is pinned: the base image by digest, rustup and
cmdline-tools by sha256, and the Android pieces against `check.yml`. The helper
mirrors `scripts/update-nix-pins.sh`:

```bash
bash scripts/update-docker-pins.sh --verify   # remote hashes + check.yml parity
bash scripts/update-docker-pins.sh --audit    # fail on floating references
bash scripts/update-docker-pins.sh            # bump digests/hashes, then run gates
```

Cadence: the weekly `docker.yml` scheduled run opens a `docker-digest-drift`
issue when the pinned base digest falls behind upstream. Bump on that signal,
or at least monthly; security fixes in the base image are the main driver.
Android pins are bumped in `check.yml` first (the single source of truth), then
mirrored in the Dockerfile — `--verify` fails loudly if the two disagree.

### Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `entrypoint: ✗ … declares X but this image ships Y` | The repository moved ahead of a stale image | `docker compose build` (or `--no-cache` if the layer is corrupt) |
| `entrypoint: ✗ rust-toolchain.toml … not installed` | Toolchain changed in the toml | `docker compose build` — the image installs the toml channel, never a copy |
| `manifest unknown` / digest pull failure | The pinned base digest was retired upstream | `bash scripts/update-docker-pins.sh` |
| `android-parity: ✗ NDK drift` | Dockerfile and `check.yml` pins disagree | Bump the pin in `check.yml`, mirror it in `docker/Dockerfile`, then rebuild |
| `cannot open display` / X11 permission denied | No socket mount or missing `xhost` grant | Follow the X11/Wayland section above; or use the headless smoke |
| `xvfb-run: error: xauth command not found` | Image predates the explicit `xauth` package that `xvfb-run` requires | `docker compose build` |
| `Error on ZipFile unknown archive` during build | `sdkmanager` received a truncated package download from dl.google.com (transient; the pinned archive is intact) | The android layer retries 3× automatically — rerun the build if it still fails, earlier layers stay cached |
| `bash: ./scripts/check.sh: Permission denied` | The script is intentionally not executable in git | Prefix with `bash` (`bash ./scripts/check.sh`) |
| `detected dubious ownership in repository` | Custom mount layout without the safe-directory entry | Rebuild the image; the `dev` stage configures `/workspace` globally |
| Build runs out of disk | Image (~4–5 GB) plus caches | `docker system df`, then `docker builder prune` / `docker compose down -v` |

The environment is validated continuously by the standalone
[`docker.yml`](.github/workflows/docker.yml) workflow: every push runs the full
in-container gate contract and Android cross-checks, while scheduled runs track
environment and base-digest drift through labeled issues.

---

## License

SnifferEngine is distributed under the [Apache License 2.0](LICENSE).
