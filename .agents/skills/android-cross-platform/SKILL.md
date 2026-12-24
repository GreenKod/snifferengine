---
name: android-cross-platform
description: >-
  Verifies Android NDK cross-compilation across all 4 ABIs, guards against the
  #[cfg(target_os = "android")] host blind spot, checks cargo-ndk bindgen flags,
  and validates Android SDK/NDK pin parity. Use when modifying
  crates/sniffer_platform_android/, JNI bridges, Android shaders, or shared APIs
  consumed by Android.
---

# Android Cross-Platform Verification

## 1. Host Blind Spot (`#[cfg(target_os = "android")]`)

In [`crates/sniffer_platform_android`](../../../crates/sniffer_platform_android/Cargo.toml), only `idle.rs`, `image_loader/`, `input/`, and `render_messages.rs` compile during host `cargo test` / `cargo clippy`.

These modules and their dependencies (`sniffer_render`, `sniffer_plugin`, `sniffer_pkg`, `pkg_perfmon`, `pkg_scroll`, `glow`, `android-activity`, `jni`, `log`, `ndk*`, `khronos-egl`) are **Android-only** and are **never compiled on Linux/Windows/macOS host checks**:
- `src/app/` (`actions.rs`, `bridge.rs`, `events.rs`, `frame.rs`, `mod.rs`, `physics_sync.rs`, `render_thread.rs`, `state.rs`)
- `src/jni/` (`bridge/`, `intent/`)
- `src/window/mod.rs`

A breaking signature change in `sniffer_core`, `sniffer_render`, `sniffer_plugin`, or `sniffer_pkg` can pass host `scripts/check.sh` while breaking Android CI.

## 2. Feature Policy on Android

- `dynamic-packages` / `sniffer_pkg/dynamic` is **off by default on Android** (ADR 002). Android ships Tier 1 static built-in packages only.
- Do not enable `libloading` / dynamic loading on Android without a dedicated follow-up implementing private `nativeLibraryDir` path containment and SHA-256 verification.

## 3. Running Android NDK Checks (4 CI ABIs)

Run inside either `nix-shell shell-android.nix` or the Docker dev container (`docker compose run --rm dev ...`). Both pin the exact NDK/build-tools/platform versions from [`.github/workflows/check.yml`](../../../.github/workflows/check.yml) (NDK `26.1.10909125`, build-tools `34.0.0`, platform `android-34`).

The `BINDGEN_EXTRA_CLANG_ARGS_*` flags are required by `rquickjs` bindgen:

```bash
# ARM64 (primary clippy + release check)
BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--target=aarch64-linux-android30" \
  cargo ndk --target aarch64-linux-android clippy --locked --workspace --all-targets -- -D warnings

# ARMv7 (check)
BINDGEN_EXTRA_CLANG_ARGS_armv7_linux_androideabi="--target=armv7-linux-androideabi" \
  cargo ndk --target armv7-linux-androideabi check --locked --workspace

# x86_64 emulator (clippy)
BINDGEN_EXTRA_CLANG_ARGS_x86_64_linux_android="--target=x86_64-linux-android" \
  cargo ndk --target x86_64-linux-android clippy --locked --workspace --all-targets -- -D warnings

# x86 32-bit (check)
BINDGEN_EXTRA_CLANG_ARGS_i686_linux_android="--target=i686-linux-android" \
  cargo ndk --target i686-linux-android check --locked --workspace
```

For release artifact build verification:
```bash
BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--target=aarch64-linux-android30" \
  cargo ndk --target aarch64-linux-android build --locked --release --workspace
```

## 4. Pin Parity Checks

```bash
# Nix <-> check.yml parity (runs on any host with bash + coreutils)
bash scripts/android_parity_gate.sh

# Docker image <-> check.yml parity (runs inside container)
docker compose run --rm dev bash docker/android-parity.sh
```

## 5. Pitfalls

- **Do not generate `.cargo/config.toml`:** Per `nix/docs/adr_002_android_build_interface.md`, `cargo-ndk` is the sole Android build interface.
- **No host Android SDK/NDK?** Explicitly note in your final report that Android NDK targets were not verified locally and rely on CI's `validate-android` job before merging.
- **Patched `android-activity`:** Never overwrite `patches/android-activity` manually; follow the `patched-crate-maintenance` skill.
