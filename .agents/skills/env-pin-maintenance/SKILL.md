---
name: env-pin-maintenance
description: >-
  Maintains pinned Nix (nix/pins.nix) and Docker (docker/Dockerfile) development
  environments, verifies NAR hashes and base image digests, audits for floating
  references, and keeps Android SDK/NDK pins synchronized with check.yml. Use
  when bumping or auditing Nix or Docker pins or fixing environment drift issues.
---

# Nix & Docker Environment Pin Maintenance

Both maintained environments ([`nix/`](../../../nix/README.md) and [`docker/`](../../../docker/Dockerfile)) are strictly pinned — **no floating inputs**.

## 1. Single Source of Truth Rule

- **Rust toolchain:** Defined once in [`rust-toolchain.toml`](../../../rust-toolchain.toml). Both `nix/rust.nix` and `docker/Dockerfile` read it directly; never duplicate the channel number.
- **Android SDK / NDK / build-tools:** Defined first in [`.github/workflows/check.yml`](../../../.github/workflows/check.yml) (`validate-android`), then mirrored into `nix/android.nix` and `docker/Dockerfile`. Parity scripts fail loudly if either drifts.
- **Locale pitfall:** Keep `export LC_ALL=C` in shell scripts parsing regex ranges (`tr_TR` and similar locales silently corrupt `[a-z]` matching).

## 2. Nix Pin Maintenance

Anchor comments (`# pin:<name>-rev`, `# pin:<name>-sha256`) in `nix/pins.nix` are machine-read by [`scripts/update-nix-pins.sh`](../../../scripts/update-nix-pins.sh). Modern Nix `fetchTarball` checks the **NAR hash of the unpacked tree**, never the archive file hash — **never hand-edit a hash**.

```bash
# Bump pins to branch heads and rewrite NAR hashes
bash scripts/update-nix-pins.sh

# Verify rewritten pins evaluate and match anchors
bash scripts/update-nix-pins.sh --verify

# Fail on any floating Nix reference
bash scripts/update-nix-pins.sh --audit

# Check pin age (default warn threshold: 90 days; NIX_PIN_AGE_ENFORCE=1 fails)
bash scripts/nix_pin_age.sh

# Verify Nix <-> check.yml Android pin parity
bash scripts/android_parity_gate.sh

# Full hermetic proof (when Nix is available)
nix-shell --pure --run 'bash scripts/check.sh'
```

Update the Pin Registry table in [`nix/README.md`](../../../nix/README.md) when bumping. If a bump breaks builds, move `nixpkgs` and `rust-overlay` independently.

## 3. Docker Pin Maintenance

`docker/Dockerfile` pins the base image by digest, plus `rustup` and Android `cmdline-tools` by SHA-256.

```bash
# Verify remote hashes and check.yml parity
bash scripts/update-docker-pins.sh --verify

# Fail on floating references
bash scripts/update-docker-pins.sh --audit

# Bump digests/hashes
bash scripts/update-docker-pins.sh

# Rebuild and prove the container end-to-end
docker compose build
docker compose run --rm dev bash docker/android-parity.sh
docker compose run --rm dev bash scripts/check.sh
docker compose run --rm dev bash docker/gl-smoke.sh
```

## 4. Pitfalls

- **Hand-editing hashes:** Causes NAR hash mismatch failures in Nix CI or digest pull failures in Docker. Always use the update scripts.
- **Bumping Nix/Docker Android pins before `check.yml`:** Triggers immediate drift failure in `scripts/android_parity_gate.sh` / `docker/android-parity.sh`. Bump `check.yml` first.
- **Docker cache staleness:** After `rust-toolchain.toml` or `Dockerfile` changes, rebuild the image (`docker compose build`). Remember `docker-compose.yml` uses named volumes (`cargo-registry`, `cargo-git`, `dev-target`).
