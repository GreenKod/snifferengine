# The Pinned Nix Development Environment

This directory expresses the complete SnifferEngine development
environment in Nix (classic pinned style — decision record:
[`docs/adr_001_nix_environment_style.md`](docs/adr_001_nix_environment_style.md)).
Every external input is frozen at an exact revision with a verified
hash; nothing floats. The environment is proven continuously by
[`.github/workflows/nix.yml`](../.github/workflows/nix.yml), which runs
the full local quality gate inside `nix-shell --pure` on every change to
the Nix surface and weekly on a schedule.

## Entry Points

| Command | Environment |
| ------- | ---------- |
| `nix-shell` | Host development: pinned Rust toolchain, GL/X11/Wayland client libraries, build tools, and the `scripts/check.sh` runtime (node, python3, git, cargo-machete, cargo-binstall). |
| `nix-shell shell-android.nix` | Android cross-compilation: everything above plus the pinned SDK/NDK composition and `ANDROID_*` / `BINDGEN_EXTRA_CLANG_ARGS_*` exports. The host shell stays SDK-free on purpose. |
| `nix-shell --pure --run 'bash scripts/check.sh'` | The validation primitive CI uses: the 8-gate proof against the pinned closure only. |
| `nix-shell --run "cargo test"` | One command inside the environment, no interactive shell. |

The shell hook asserts on entry that `rustc`/`cargo`/`cargo-clippy`
resolve into the pinned toolchain (version parity AND binary identity),
so a host toolchain cannot silently shadow the environment.

## Pin Registry

| Input | Branch | Revision | Hash (NAR of the unpacked tree) |
| ----- | ------ | -------- | -------------------------------- |
| nixpkgs | `nixos-26.05` | `ab5c18fdedfc8f9bbc9d773f10a540790e2787a7` | `0zbbcrl62rigv70w68k8r293zpvpq25izrzdidkz0qdagqvw59c8` |
| rust-overlay | `master` | `52db20539ec0ba063479d66092992d9efcf456ff` | `10l9f3818z7nnpqdkh8b8gkrkggvazk78i4mmayk2209r21r43jn` |

Both live in [`pins.nix`](pins.nix) with `# pin:<name>-rev` and
`# pin:<name>-sha256` anchor comments directly above their value lines —
machine-read by `scripts/update-nix-pins.sh` (bump/verify) and the
audit (floating-reference detection). **Hash semantics:** modern Nix
`fetchTarball` verifies the NAR hash of the *unpacked tree*, not the
archive file hash — the first CI run proved file hashes are rejected.
Never hand-edit a hash; the update script serializes the correct value.

The Rust toolchain itself is not pinned here as a number:
[`rust.nix`](rust.nix) parses the channel out of
[`rust-toolchain.toml`](../rust-toolchain.toml), so the Nix toolchain
cannot drift from the repository declaration. The Android SDK/NDK set
([`android.nix`](android.nix)) is pinned to exactly what the CI android
job uses, and [`scripts/android_parity_gate.sh`](../scripts/android_parity_gate.sh)
fails when either side moves alone.

## Update Procedure

```bash
# 1. Bump every pin to its branch head (downloads, unpacks, and
#    serializes the NAR hash of each tree; rewrites pins.nix anchors)
bash scripts/update-nix-pins.sh

# 2. Verify the rewritten pins evaluate and match their anchors
bash scripts/update-nix-pins.sh --verify

# 3. Fail on any floating nix reference sneaking back in
bash scripts/update-nix-pins.sh --audit

# 4. Prove the environment end-to-end before pushing
nix-shell --pure --run 'bash scripts/check.sh'   # if Nix is available
bash scripts/android_parity_gate.sh               # nix ↔ check.yml pins
```

A pin bump is an ordinary reviewed commit; CI re-proves the whole
environment on the push. If the pins fail to build after a bump, prefer
moving one pin at a time — nixpkgs and rust-overlay move independently.

## How Often Pins Are Expected to Move

Upstream, both branches move continuously (nixpkgs stable receives
fixes daily). This repository bumps **deliberately, not eagerly**:

- Bump when a needed fix reaches the pinned nixpkgs branch, or roughly
  monthly otherwise — pins are allowed to age.
- [`scripts/nix_pin_age.sh`](../scripts/nix_pin_age.sh) warns when any
  pin is older than `NIX_PIN_MAX_AGE` days (default 90). The warning is
  non-fatal by design and becomes blocking only via
  `NIX_PIN_AGE_ENFORCE=1` after a bake-in period.
- The weekly scheduled run is the watchdog: it validates the
  environment against a moving GitHub-runner world and keeps a
  `nix-environment-drift` labeled issue open until a green run closes
  it.

## Related Decision Records

- [`docs/adr_001_nix_environment_style.md`](docs/adr_001_nix_environment_style.md) — classic pinned Nix over flakes.
- [`docs/adr_002_android_build_interface.md`](docs/adr_002_android_build_interface.md) — cargo-ndk is the sole Android interface; no generated `.cargo/config.toml`.
- [`docs/adr_003_windows_musl_cross_toolchains.md`](docs/adr_003_windows_musl_cross_toolchains.md) — no MinGW/musl cross toolchains; the MSVC runner is the Windows oracle.
