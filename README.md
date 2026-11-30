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
- **Versioned C ABI Native Packages:** Extend the engine with dynamically verified `.so` / `.dll` native packages (`sniffer_pkg`).

---

## Architecture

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
| [`crates/sniffer_pkg`](crates/sniffer_pkg)                           | Versioned C ABI dynamic package loader (`ADR 001`) and cryptographic package verification.                    |
| [`crates/sniffer_platform_android`](crates/sniffer_platform_android) | Android `NativeActivity` event loop, multi-pointer velocity tracker, and JNI bridge.                          |
| [`crates/sniffer_platform_desktop`](crates/sniffer_platform_desktop) | Desktop windowing, input simulation, and headless/visual smoke testing runner.                                |
| [`packages/scroll_view`](packages/scroll_view)                       | Native scroll container package (`pkg_scroll`).                                                               |
| [`packages/perf_monitor`](packages/perf_monitor)                     | Frame-time and memory telemetry package (`pkg_perfmon`).                                                      |
| [`framework/`](framework)                                            | `SnifferUI` declarative JavaScript runtime (`sniffer_ui.js`, `core.js`, `types.d.ts`).                        |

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

---

## Development Environment (Nix)

One command, everything included, nothing floating:

```bash
nix-shell                            # host environment: pinned Rust 1.98.0 (parsed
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
| `error: toolchain '1.98.0-…' is not installed` (a rustup message) | A rustup shim was reached — cargo consults `$CARGO_HOME/bin` before `PATH`. The shell hook neutralizes this; seeing the error means the command ran **outside** the Nix shell. |
| `NDK layout missing at …` on entering the android shell | The composed SDK lacks the NDK layout. Check the pinned versions against CI: `bash scripts/android_parity_gate.sh`. |
| Android SDK license / unfree error | The SDK needs `allowUnfree` + `android_sdk.accept_license`, centralized in `shell-android.nix` config — do not remove them. |
| `hash mismatch` when Nix downloads a pin | A hand-edited hash. `fetchTarball` verifies the NAR hash of the unpacked tree; regenerate pins with `bash scripts/update-nix-pins.sh`, never by hand. |

---

## Development & Quality Checks

Run the local pre-flight verification script before submitting changes:

```bash
./scripts/check.sh
```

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

## License

SnifferEngine is distributed under the [Apache License 2.0](LICENSE).
