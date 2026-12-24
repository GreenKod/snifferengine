# AGENTS.md — SnifferEngine Agent Guide

SnifferEngine is a lightweight, application-agnostic embedded UI, physics, and OpenGL ES 3.0 / Glow graphics engine written in Rust (Edition 2024) with a sandboxed QuickJS (`SnifferUI`) plugin runtime and a versioned C ABI v1 native package layer.

**Read first when orienting:**

- [`ARCHITECTURE.md`](ARCHITECTURE.md) — complete module map, 4 end-to-end data flows, `build.rs` codegen pipelines, Cargo feature matrix, runtime env vars, and ADR index.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — contributor workflow, dev environments (Docker, Nix, Manual), and security expectations.
- [`SECURITY.md`](SECURITY.md) — threat model, sandbox limits, and vulnerability disclosure.
- `.agents/skills/` — task-specific operational runbooks (loaded on demand via the routing table below).

---

## 1. Toolchain & Essential Commands

Rust is pinned to **`1.100.1`** in [`rust-toolchain.toml`](rust-toolchain.toml) (components: `clippy`, `rustfmt`). Shell scripts under `scripts/` are intentionally committed without executable bits — always invoke them through `bash`.

| Purpose | Command |
| --- | --- |
| Full 8-gate pre-flight (Linux/macOS) | `bash scripts/check.sh` |
| Full 8-gate pre-flight (Windows) | `pwsh -File scripts/check.ps1` |
| Full pre-flight inside Docker | `docker compose run --rm dev bash ./scripts/check.sh` |
| Full pre-flight inside Nix | `nix-shell --pure --run 'bash scripts/check.sh'` |
| Architecture purity gate | `bash scripts/purity_gate.sh` |
| SnifferUI framework gate | `bash scripts/framework_gate.sh` |
| 120 Hz Criterion perf tripwires | `bash scripts/perf_gate.sh` |
| Nix ↔ CI Android pin parity | `bash scripts/android_parity_gate.sh` |
| Licenses & advisories | `cargo deny check` |

---

## 2. Non-Negotiable Technical Rules

1. **Architectural purity (zero host-app leaks):**
   Never introduce host-application or launcher-specific identifiers, strings, IPC channel names, image schemes, or layout hacks into `crates/`, `packages/`, or `framework/`. Express behavior through declarative AST/style properties (`Element`, `Style`, `ScrollDismissConfig`, `TransitionSpec`) or trait boundaries (`HostPlatformBridge`). Enforced by [`scripts/purity_gate.sh`](scripts/purity_gate.sh) (see also `scripts/check.ps1`). Do **not** place documentation files under `crates/` or `framework/`.

2. **Strict compiler & lint discipline:**
   Root [`Cargo.toml`](Cargo.toml) denies `warnings` and enables Clippy `all`, `pedantic`, `nursery`, and `cargo` at `deny`, plus `undocumented_unsafe_blocks = "deny"`.
   - Every `unsafe` block and `pub unsafe fn` **must** carry an accurate `// SAFETY:` comment explaining its invariants.
   - Runtime code must avoid `unwrap()` / `expect()` (`unwrap_used` / `expect_used` are `warn`; test code is exempt via [`clippy.toml`](clippy.toml)).
   - Never add `#[allow(...)]` without an explicit technical justification comment.

3. **120 Hz per-frame hot-path discipline:**
   Avoid heap allocations (`String::clone`, `format!`, temporary `Vec` / `HashMap`) inside per-frame rendering (`sniffer_render`), layout/scroll tick loops (`sniffer_core`), or touch/pointer move loops (`sniffer_platform_*`). Reuse pre-allocated buffers (e.g., `ScrollTickCoordinator`) and prefer zero-copy borrows (`as_deref()`).

4. **Generated JavaScript bundle rule:**
   Never edit `framework/sniffer_ui.js` directly. Edit the modular sources (`framework/{core,channels,style,dsl,system}.js`) and `framework/types.d.ts` (zero npm dependencies), regenerate with `node scripts/build_framework.mjs`, and verify with `bash scripts/framework_gate.sh`.

5. **Build-time codegen registration (`build.rs`):**
   - New QuickJS preamble scripts in `crates/sniffer_plugin/src/js/preamble/` **must** be added to `preamble_files` in [`crates/sniffer_plugin/build.rs`](crates/sniffer_plugin/build.rs) (bundled and XOR-encrypted with `0x5A` into `OUT_DIR/encrypted_assets.rs`).
   - New GLSL shaders in `crates/sniffer_render/src/shaders/` **must** ship paired `*_android.{vs,fs}` and `*_desktop.{vs,fs}` files and be registered in `shader_files` in [`crates/sniffer_render/build.rs`](crates/sniffer_render/build.rs) (embedded into `OUT_DIR/shader_assets.rs`).

6. **Security boundaries:**
   - Every `HostPlatformBridge` method requires `caller_id: &str`, and sensitive operations must pass `permission_manager` capability checks (master-only gating for administrative operations).
   - QuickJS plugins execute under `maxMemoryMb` (clamped `2..=64` MiB), atomic watchdog deadlines (`500ms` tick, `2000ms` init), and manifest SHA-256 verification.
   - Dynamic native packages use the ADR 001/002 C ABI v1 contract (`"SNIF"` magic, `abi_version == 1`, `sniffer_package_v1_create`, guest-owned `destroy`, SHA-256 check, canonical path containment). ABI v1 supports dynamic **services only**; native widgets remain statically linked.

7. **Cross-platform & feature-flag awareness:**
   In `crates/sniffer_platform_android`, `app`, `jni`, and `window` are gated behind `#[cfg(target_os = "android")]` and are **not** compiled by host `cargo test` or host `clippy`. Keep default features, `--no-default-features`, and `--features devkit` compiling cleanly.

---

## 3. Engineering & Workflow Guardrails

- **Branch protection:** Never commit or push directly to `master`. Work on dedicated topic branches/worktrees.
- **Commit style:** Use Conventional Commits (`feat(scope):`, `fix(scope):`, `perf(scope):`, `refactor(scope):`, `test(scope):`, `ci(scope):`, `build(scope):`, `docs(scope):`, `security(scope):`, `chore(scope):`).
- **Scoped changes only:** Keep diffs minimal and strictly tied to the task. Do not perform unrelated refactors, formatting sweeps, or config churn.
- **Mandatory verification:** Run the relevant quality gate(s) before declaring a task done (`bash scripts/check.sh` or `pwsh -File scripts/check.ps1`, `framework_gate.sh` for JS edits, `perf_gate.sh` for hot-path edits). Align pull requests with [`.github/pull_request_template.md`](.github/pull_request_template.md).
- **Dependency hygiene:** Every new or bumped crate must pass the 24-hour `crates.io` supply-chain quarantine (`.github/scripts/check_dependency_age.py`), license/advisory policy ([`deny.toml`](deny.toml)), `cargo machete`, and `--locked` builds. Wait at least 24 hours after upstream publication before updating.
- **Doc-Sync rule:** Whenever a change adds, removes, or modifies a crate, Cargo feature flag, runtime environment variable, GLSL shader, QuickJS preamble script, build script, or ADR, update [`ARCHITECTURE.md`](ARCHITECTURE.md) and any affected `.agents/skills/*/SKILL.md` in the **same PR**.
- **Repository file hygiene:** Root `/docs/` is gitignored (reserved for local planning). Write committed documentation in English so it matches existing docs and `crate-ci/typos` ([`_typos.toml`](_typos.toml)).

---

## 4. Task → Skill Routing

Load the matching skill before starting work in any area below:

| Task | Skill |
| --- | --- |
| Running local/CI checks, fixing clippy/fmt/deny/coverage, PR readiness | [`.agents/skills/quality-gates/SKILL.md`](.agents/skills/quality-gates/SKILL.md) |
| Editing `framework/*.js`, `types.d.ts`, or regenerating `sniffer_ui.js` | [`.agents/skills/sniffer-ui-framework/SKILL.md`](.agents/skills/sniffer-ui-framework/SKILL.md) |
| Adding/changing `HostPlatformBridge`, permissions, JS bindings, or preamble JS | [`.agents/skills/host-bridge-and-js-bindings/SKILL.md`](.agents/skills/host-bridge-and-js-bindings/SKILL.md) |
| Creating/modifying static built-in or C ABI v1 dynamic native packages | [`.agents/skills/native-package-dev/SKILL.md`](.agents/skills/native-package-dev/SKILL.md) |
| Optimizing frame/input/render loops, Criterion tripwires, QuickJS GC stress | [`.agents/skills/hot-path-performance/SKILL.md`](.agents/skills/hot-path-performance/SKILL.md) |
| Editing GLSL shaders, batching/blur/atlas renderer code, headless GL smoke | [`.agents/skills/render-and-shaders/SKILL.md`](.agents/skills/render-and-shaders/SKILL.md) |
| Touching Android `#[cfg]` code, JNI, `cargo-ndk` ABIs, or Android parity | [`.agents/skills/android-cross-platform/SKILL.md`](.agents/skills/android-cross-platform/SKILL.md) |
| Updating `patches/android-activity` or regenerating `local-modifications.patch` | [`.agents/skills/patched-crate-maintenance/SKILL.md`](.agents/skills/patched-crate-maintenance/SKILL.md) |
| Bumping/auditing Nix (`pins.nix`) or Docker (`Dockerfile`) pinned inputs | [`.agents/skills/env-pin-maintenance/SKILL.md`](.agents/skills/env-pin-maintenance/SKILL.md) |
