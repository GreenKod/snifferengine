## Description

<!-- Provide a clear description of the problem, relevant context, and what this PR accomplishes. -->

## Type of Change

<!-- Mark the relevant options with an [x] -->

- [ ] Bug fix (non-breaking change fixing a defect)
- [ ] New feature (non-breaking change adding functionality)
- [ ] Security hardening / vulnerability remediation
- [ ] Performance optimization
- [ ] Refactoring (no functional changes)
- [ ] Breaking change (fix or feature that alters existing contracts)
- [ ] Documentation update

## Affected Components

<!-- Mark all crates / components touched by this PR -->

- [ ] `sniffer_engine` (Unified facade crate, prelude, integration tests)
- [ ] `sniffer_core` (Declarative UI AST, Flexbox layout engine, 120Hz physics, transitions)
- [ ] `sniffer_plugin` (QuickJS runtime, host bridge, permissions, manifest validation)
- [ ] `sniffer_pkg` (C ABI v1 dynamic services, package manager, integrity)
- [ ] `sniffer_render` (Glow/OpenGL backend, font atlas, Kawase blur, hitbox, culling)
- [ ] `sniffer_platform_android` (Android NativeActivity entry point, JNI bridge, touch loop)
- [ ] `sniffer_platform_desktop` (Desktop winit/glutin runner, visual smoke runner)
- [ ] `packages/*` (static built-in packages: `pkg_scroll`, `pkg_perfmon`)
- [ ] `framework/*` (`SnifferUI` declarative JavaScript framework & TypeScript definitions)
- [ ] CI/CD & Build scripts (`.github/workflows`, `scripts/`)
- [ ] Dev environments & patches (`nix/`, `docker/`, `patches/`)
- [ ] Agent docs & skills (`AGENTS.md`, `ARCHITECTURE.md`, `.agents/skills/*`)

## Related Issues

<!-- Link related issues, e.g. Fixes #123, Relates to #456 -->

Fixes #

## Pre-flight Checklist

<!-- Please ensure all checks pass before submitting -->

- [ ] `bash scripts/purity_gate.sh` passes (zero application-specific leaks in engine).
- [ ] `cargo test --locked --workspace --all-features` passes locally (or full `bash scripts/check.sh` / `pwsh -File scripts/check.ps1`).
- [ ] `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` reports 0 warnings (and every new `unsafe` block has a `// SAFETY:` comment).
- [ ] `cargo fmt --all --check` produces no diff.
- [ ] If changing `framework/*`, `node scripts/build_framework.mjs` was run and `bash scripts/framework_gate.sh` passes.
- [ ] If changing plugin APIs, security gating (permissions / `caller_id`) and any `crates/sniffer_plugin/build.rs` preamble entries have been verified.
- [ ] If changing shaders or renderer code, paired Android/Desktop shaders and `crates/sniffer_render/build.rs` entries have been verified.
- [ ] If changing native dynamic services, C ABI v1 compatibility (ADR 001/002) has been preserved.
- [ ] Doc-Sync: if crates, Cargo features, env vars, shaders, JS preambles, or ADRs changed, `ARCHITECTURE.md` and affected `.agents/skills/*/SKILL.md` files were updated in this PR.
