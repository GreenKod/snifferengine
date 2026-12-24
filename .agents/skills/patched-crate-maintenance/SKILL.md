---
name: patched-crate-maintenance
description: >-
  Audits, updates, and regenerates patches for locally vendored crates under
  patches/ (currently android-activity 0.6.1). Use when patch-freshness CI
  reports drift, when modifying patches/android-activity/, or when rebasing
  local-modifications.patch onto a newer crates.io release.
---

# Patched Crate Maintenance (`patches/`)

Root [`Cargo.toml`](../../../Cargo.toml) overrides crates.io dependencies via `[patch.crates-io]`. Currently one crate is vendored:

- `patches/android-activity` (`0.6.1`) — transparent `WINDOW_FORMAT_RGBA_8888` window setup + crash-resilient raw JNI bootstrap (`local-modifications.patch`). `android-games-sdk/` is intentionally stripped to keep the repo lean.

Authoritative reference: [`patches/README.md`](../../../patches/README.md).

## 1. Audit Commands

```bash
# Fast freshness check (also step 8/8 of scripts/check.sh)
python3 .github/scripts/check_patched_crates.py

# Full strict audit: freshness + yank + pristine integrity + upstream activity
python3 .github/scripts/check_patched_crates.py --strict --verify-integrity --track-upstream
```

Exit codes: `0` clean (or warnings in non-strict mode), `1` strict drift or integrity failure, `2` configuration error.

Integrity proves: `vendored tree == sha256-verified pristine release + local-modifications.patch`. Unrecorded edits fail hard.

## 2. Update Procedure (When Upstream Releases a Newer Version)

1. **Enforce the 24-hour quarantine:** Wait at least 24 hours after the upstream crates.io publication before pulling in the new release.
2. **Back up the patch, then download and unpack the pristine release:**
   ```bash
   VERSION=<new-version>
   cp patches/android-activity/local-modifications.patch /tmp/local-modifications.patch
   curl -sL "https://static.crates.io/crates/android-activity/android-activity-${VERSION}.crate" -o /tmp/android-activity.crate
   rm -rf patches/android-activity
   mkdir -p /tmp/android-activity-new && tar xzf /tmp/android-activity.crate -C /tmp/android-activity-new
   mv /tmp/android-activity-new/android-activity-${VERSION} patches/android-activity
   rm -rf patches/android-activity/android-games-sdk
   cp /tmp/local-modifications.patch patches/android-activity/local-modifications.patch
   ```
   (Re-delete `android-games-sdk/` after every unpack.)
3. **Re-apply local modifications:**
   ```bash
   cd patches/android-activity
   git apply local-modifications.patch
   ```
   Resolve any merge conflicts manually if the patch does not apply cleanly.
4. **Regenerate `local-modifications.patch` (relative `--- a/` / `+++ b/` paths):**
   ```bash
   PRISTINE=/tmp/android-activity-new/android-activity-${VERSION}
   cd "$(dirname "$PRISTINE")"
   rm -rf p1 p2 && mkdir p1 p2
   cp -r "$(basename "$PRISTINE")" p1/android-activity
   cp -r /path/to/snifferengine/patches/android-activity p2/android-activity
   (cd p1 && diff -ru \
     --exclude='android-games-sdk' --exclude='.cargo-ok' --exclude='.cargo_vcs_info.json' \
     android-activity ../p2/android-activity \
     | sed -e 's|^--- android-activity/|--- a/|' -e 's|^+++ ../p2/android-activity/|+++ b/|') \
     > /path/to/snifferengine/patches/android-activity/local-modifications.patch
   ```
5. **Update [`patches/README.md`](../../../patches/README.md):** Refresh the vendored version, upstream release, and base commit SHA (from `.cargo_vcs_info.json` inside the pristine archive) in the Patched Crate Registry table.
6. **Verify:**
   ```bash
   python3 .github/scripts/check_patched_crates.py --strict --verify-integrity --track-upstream
   cargo check --locked --workspace
   bash scripts/check.sh
   ```
   Also run Android NDK checks (`android-cross-platform` skill) since `android-activity` is Android-only.

## 3. Pitfalls

- **Direct edits without regenerating the patch:** Breaks the integrity check in `.github/workflows/patch-freshness.yml`.
- **Forgetting to back up `local-modifications.patch` before `rm -rf`:** Copy it out first (or restore it with `git show HEAD:patches/android-activity/local-modifications.patch`).
- **Leaving `android-games-sdk/` behind:** Bloats the repository with unused `game-activity` sources.
