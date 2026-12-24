---
name: quality-gates
description: >-
  Runs and debugs SnifferEngine's 8-gate pre-flight suite, Windows parity script,
  Cargo feature matrix checks, coverage floor, cargo-deny, supply-chain age gate,
  and PR readiness checklist. Use when verifying changes before finishing a task,
  preparing a pull request, or diagnosing CI failures.
---

# Quality Gates

Use this runbook to verify changes against SnifferEngine's local and CI quality contract.

## 1. Full Local Pre-flight (8 Gates)

Scripts are committed without executable bits — always invoke Bash scripts through `bash`.

- **Linux / macOS / Docker / Nix:**
  ```bash
  bash scripts/check.sh
  ```
- **Windows (PowerShell):**
  ```powershell
  pwsh -File scripts/check.ps1
  ```
- **Container / Nix parity:**
  ```bash
  docker compose run --rm dev bash ./scripts/check.sh
  nix-shell --pure --run 'bash scripts/check.sh'
  ```

The 8 gates run in order:
1. Architecture purity (`bash scripts/purity_gate.sh` — Group A across `crates/` and `framework/`, Group B across generic engine source layers).
2. Formatting (`cargo fmt --all --check`).
3. Framework JS syntax, deterministic build, bundle drift, and `types.d.ts` (`bash scripts/framework_gate.sh`).
4. Compilation with both `--all-features` and `--no-default-features` (`cargo check --locked --workspace ...`).
5. Strict linting (`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`).
6. Tests (`cargo test --locked --workspace --all-features`).
7. Unused dependencies (`cargo machete`, skipped locally if not installed).
8. Patched crate upstream freshness (`python3 .github/scripts/check_patched_crates.py`).

## 2. Additional CI-Only Gates

Check [`.github/workflows/check.yml`](../../../.github/workflows/check.yml) for checks outside `scripts/check.sh`:

```bash
# Default and devkit feature clippy passes
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --workspace --all-targets --features devkit -- -D warnings

# Licenses and security advisories (configured in deny.toml)
cargo deny check

# 24-hour crates.io supply-chain quarantine (strict mode on PRs)
python3 .github/scripts/check_dependency_age.py --strict

# Blocking workspace line coverage floor (>= 55%)
cargo llvm-cov --locked --workspace --all-features --no-report
cargo llvm-cov report --summary-only --fail-under-lines 55
```

CI also runs `actionlint`, `gitleaks`, `dependency-review` (PRs), `crate-ci/typos` ([`_typos.toml`](../../../_typos.toml)), 4-platform builds (Linux, Windows, macOS ARM64, Android 4 ABIs), and 120 Hz Criterion perf tripwires (`bash scripts/perf_gate.sh`).

## 3. Troubleshooting Common Failures

- **Purity gate violation:** Never introduce host-application or launcher-specific tokens into `crates/`, `packages/`, or `framework/`. Also avoid placing markdown documentation inside `crates/` or `framework/`.
- **Clippy `undocumented_unsafe_blocks` / `unwrap_used`:** Add an accurate `// SAFETY:` comment for every `unsafe` block and `pub unsafe fn`. Replace runtime `unwrap()` / `expect()` with fallible error handling (tests are exempt via [`clippy.toml`](../../../clippy.toml)).
- **Android `#[cfg]` blind spot:** Host `cargo test` and `cargo clippy` do not compile `app`, `jni`, or `window` in `crates/sniffer_platform_android`. Use the `android-cross-platform` skill when touching Android or shared APIs.
- **Docs-only PR `typos` blind spot:** `.github/workflows/check.yml` filters via [`.github/paths.yaml`](../../../.github/paths.yaml) and skips `pre-flight` (including `typos`) when only `.md` files change. If `typos` is not installed locally, audit English spelling carefully against `_typos.toml` and trigger `check.yml` via `workflow_dispatch` on GitHub after pushing the PR.
- **Windows `scripts/check.ps1`:** Keep Windows parity in mind if editing gate rules — `scripts/check.ps1` mirrors `scripts/purity_gate.sh` and `scripts/framework_gate.sh`.

## 4. PR Readiness Checklist

Before handing off a PR, confirm every relevant checkbox in [`.github/pull_request_template.md`](../../../.github/pull_request_template.md): purity, tests, clippy, fmt, security gating (for plugin APIs), C ABI compatibility (for native services), and the `Doc-Sync` rule in [`AGENTS.md`](../../../AGENTS.md).
