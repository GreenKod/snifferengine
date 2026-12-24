# Contributing to SnifferEngine

Thank you for your interest in contributing to SnifferEngine. SnifferEngine is a lightweight, declarative embedded UI, physics, and graphics engine written in Rust with a sandboxed QuickJS (`SnifferUI`) plugin runtime and a stable C ABI native package architecture.

To maintain architectural purity, performance, and security, all contributors must adhere to the guidelines below. For a detailed map of workspace crates, data flows, build scripts, feature flags, and environment variables, see [ARCHITECTURE.md](ARCHITECTURE.md).

---

## Architectural Purity Rule (Zero Application Leaks)

SnifferEngine is an application-agnostic engine. **Never introduce launcher-specific or host-application-specific identifiers, strings, or workflows (such as `"app_drawer"`, hardcoded plugin names, or app-specific layout hacks) into `crates/*`, `packages/*`, or `framework/*`.**

All engine mechanisms must be parameterized via declarative AST properties (`Element`, `Style`, `ScrollDismissConfig`, `TransitionSpec`) or trait boundaries (`HostPlatformBridge`). Automated CI gates (`! grep -ri "app_drawer" crates/ framework/`) enforce this boundary on every commit and pull request.

---

## Code of Conduct & Style Standards

- **Professional Tone**: Maintain a formal, technical, and objective communication style across issues, pull requests, and commit messages.
- **Zero Warnings**: Code must compile with zero warnings under strict workspace `clippy` lints (`all`, `pedantic`, `nursery`, `cargo`).
- **Per-Frame Hot-Path Discipline**: Avoid heap allocations (`String::clone`, `format!`, temporary `Vec`s) inside per-frame rendering (`sniffer_render`) or touch-move input loops (`sniffer_platform_android`, `sniffer_platform_desktop`). Prefer zero-copy borrows (`as_deref()`) and pre-allocated buffers.

---

## Choosing Your Development Environment

Every supported path runs the **same 8-gate contract** (`scripts/check.sh`) and
consumes the same `rust-toolchain.toml`; they differ only in how the
dependencies are provisioned. Pick one:

| Path | Best for | Entry point | Trade-off |
| --- | --- | --- | --- |
| **Docker** | First-time contributors, Android cross-compilation, exact CI parity | `docker compose run --rm dev bash ./scripts/check.sh` (see [README](README.md#docker-development-environment)) | ~4–5 GB image; Docker Engine 23+ required |
| **Nix** | Host-native hermetic shells on Linux/macOS | `nix-shell`, then `bash ./scripts/check.sh` (see [`shell.nix`](shell.nix)) | Nix installation required; no Android SDK by default |
| **Manual** | No Docker/Nix, or full control over the host | Install the prerequisites below, then `bash ./scripts/check.sh` | You own toolchain and library drift |

Docker and Nix are the two maintained, continuously validated environments;
the manual path remains a documented fallback. Never install a Rust toolchain
by hand when using Docker or Nix — both read `rust-toolchain.toml`, and the
manual path must match its channel exactly.

---

### Nix Environment (one command)

The full environment — pinned Rust 1.100.1 (from `rust-toolchain.toml`),
every system library, and the tooling `scripts/check.sh` needs — is
expressed in Nix and verified continuously by CI:

```bash
nix-shell                        # host development environment
nix-shell shell-android.nix      # optional: pinned Android SDK/NDK cross environment
```

The shell hook asserts toolchain parity on entry, so contributions are
built with the exact toolchain CI uses. Maintenance and pin-bump
procedure: [`nix/README.md`](nix/README.md); usage and a troubleshooting
table: the "Development Environment (Nix)" section of the
[README](README.md).

### Docker Environment

The `docker/` directory packages the same toolchain, system libraries, and
Android SDK/NDK into a digest-pinned image. Build, cache-volume, Android, and
GUI-forwarding details live in the
[Docker Development Environment](README.md#docker-development-environment)
section; the gate entry point is:

```bash
docker compose run --rm dev bash ./scripts/check.sh
```

---

## Manual Setup (Fallback)

### Prerequisites

Without Docker or Nix, install the prerequisites yourself:

1. **Rust Toolchain**: Rust 1.100.1 (supporting Rust 2024 edition), automatically configured via [`rust-toolchain.toml`](rust-toolchain.toml).
2. **Desktop Dependencies (Linux)**:
   - `libx11-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libgl1-mesa-dev`, `libgtk-3-dev`, `libasound2-dev`, `pkg-config`, `cmake`.
3. **Android NDK Cross-Compilation (Optional)**:
   - Android NDK r26+ and `cargo-ndk`; the exact NDK / build-tools / platform versions are pinned in [`.github/workflows/check.yml`](.github/workflows/check.yml).

Both maintained environments (Nix and Docker) are re-proven by CI on every
change; manual setups can drift silently.

### Running Tests

```bash
# Run the full local pre-flight check suite
bash ./scripts/check.sh
```

---

## Quality Checklist

Before submitting a Pull Request, verify that all checks pass cleanly:

```bash
# 1. Verify engine architectural purity
! grep -ri "app_drawer" crates/ framework/

# 2. Run all workspace tests
cargo test --locked --workspace --all-features

# 3. Check for linter warnings (must report 0 warnings)
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings

# 4. Verify code formatting
cargo fmt --all --check
```

---

## Security Guidelines for Contributions

1. **Host Bridge Authorization**:
   - Every platform method in `HostPlatformBridge` requires a `caller_id: &str`.
   - Sensitive platform operations must be gated by `permission_manager` capability checks.
2. **QuickJS Sandboxing**:
   - JavaScript execution is bounded by an atomic execution deadline (`DeadlineGuard`) and per-plugin memory quota (`maxMemoryMb`).
   - All framework and plugin scripts must validate against SHA-256 digests declared in `manifest.json`.
3. **Native Dynamic Packages (`ADR 001`)**:
   - Shared libraries (`.so` / `.dll`) must adhere to the versioned C ABI contract (`"SNIF"` magic bytes, `abi_version == 1`) and pass cryptographic SHA-256 verification before loading.
