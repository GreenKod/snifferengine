#!/usr/bin/env bash
# ==============================================================================
# SnifferEngine Docker Pin Maintenance (vault plan 0002 — Stage 4.2)
# ==============================================================================
# Verifies, audits, or bumps the pinned inputs in docker/Dockerfile:
#
#   • base image digest     debian:trixie-slim@sha256:…   (Docker Hub)
#   • rustup archive        version + sha256               (static.rust-lang.org)
#   • cmdline-tools archive URL + sha256                   (dl.google.com)
#
# The Android NDK / build-tools / platform pins are NOT rewritten here:
# .github/workflows/check.yml is their single source of truth (stage 2.3).
# This script only asserts that docker/Dockerfile agrees with it — bump the
# Android pin in check.yml first, mirror it in the sdkmanager line, then run
# `--verify`.
#
# Usage (from anywhere — the script relocates):
#   bash scripts/update-docker-pins.sh            # bump remote pins, then gates
#   bash scripts/update-docker-pins.sh --verify    # remote hashes + check.yml parity
#   bash scripts/update-docker-pins.sh --audit     # offline pin-rule audit
#
# Update mode rewrites only docker/Dockerfile. If Docker is available it then
# builds the image and runs the full in-container gate contract; otherwise it
# prints the exact commands to run on a Docker host.
#
# Cadence: the weekly docker.yml scheduled run opens a `docker-digest-drift`
# issue when the base digest falls behind upstream. Bump on that signal, or at
# least monthly. Android pins follow check.yml's own bump cadence.
# ==============================================================================
set -euo pipefail
# Regex ranges under the tr_TR (and other) collations silently exclude
# letters such as "i", which would corrupt every sha256 matching and rewrite
# below. Force deterministic byte semantics for the whole script.
export LC_ALL=C

DOCKERFILE="docker/Dockerfile"
CHECK_YML=".github/workflows/check.yml"
HUB_TAG_URL="https://hub.docker.com/v2/repositories/library/debian/tags/trixie-slim"
RUSTUP_ARCH="x86_64-unknown-linux-gnu"
PIN_CACHE_DIR="${PIN_CACHE_DIR:-${TMPDIR:-/tmp}/sniffers-docker-pins}"

C_RESET="\033[0m"
C_RED="\033[31m"
C_GREEN="\033[32m"
C_YELLOW="\033[33m"
C_CYAN="\033[36m"

info() { printf "  ${C_CYAN}▶ %s${C_RESET}\n" "$*" >&2; }
ok()   { printf "  ${C_GREEN}✓ %s${C_RESET}\n" "$*" >&2; }
warn() { printf "  ${C_YELLOW}⚠ %s${C_RESET}\n" "$*" >&2; }
fail() { printf "  ${C_RED}✗ %s${C_RESET}\n" "$*" >&2; }
die()  { fail "$*"; exit 1; }

RE_SHA256='^sha256:[0-9a-f]{64}$'
RE_HEX64='^[0-9a-f]{64}$'

# ------------------------------------------------------------------------------
# Dockerfile parsing (everything is read from the file)
# ------------------------------------------------------------------------------
arg_value() { # <ARG-name> — prints the value from the first matching ARG line
  sed -n "s/^ARG $1=//p" "$DOCKERFILE" | head -n1
}

base_digest() { # prints sha256:… from the pinned base FROM line
  sed -n 's/^FROM debian:trixie-slim@\(sha256:[0-9a-f]\{64\}\) AS base$/\1/p' \
    "$DOCKERFILE" | head -n1
}

cmdline_url() { # prints the cmdline-tools archive URL
  grep -o 'https://dl\.google\.com/android/repository/commandlinetools-linux-[0-9]*_latest\.zip' \
    "$DOCKERFILE" | head -n1
}

rustup_url() { # <version>
  printf 'https://static.rust-lang.org/rustup/archive/%s/%s/rustup-init' "$1" "$RUSTUP_ARCH"
}

# ------------------------------------------------------------------------------
# Network helpers
# ------------------------------------------------------------------------------
json_digest() { # stdin: Docker Hub tag JSON — prints .digest
  if command -v jq >/dev/null 2>&1; then
    jq -r '.digest // empty'
  else
    python3 -c 'import json, sys; print(json.load(sys.stdin).get("digest") or "")'
  fi
}

remote_base_digest() {
  command -v curl >/dev/null 2>&1 || die "curl is required to resolve the upstream digest"
  local json
  json="$(curl -fsSL --max-time 30 "$HUB_TAG_URL")" \
    || die "Docker Hub request failed: $HUB_TAG_URL"
  printf '%s' "$json" | json_digest
}

sha256_of_url() { # <url> — downloads once into the cache, prints the sha256
  command -v curl >/dev/null 2>&1 || die "curl is required to hash remote archives"
  command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required"
  local url="$1" cache_file
  cache_file="$PIN_CACHE_DIR/$(printf '%s' "$url" | sha256sum | cut -d' ' -f1)-${url##*/}"
  mkdir -p "$PIN_CACHE_DIR"
  if [ ! -s "$cache_file" ]; then
    info "downloading ${url##*/} …"
    curl -fsSL --max-time 900 -o "$cache_file" "$url" || die "download failed: $url"
  fi
  sha256sum "$cache_file" | cut -d' ' -f1
}

# ------------------------------------------------------------------------------
# check.yml parity (the Android pins' single source of truth)
# ------------------------------------------------------------------------------
pin_from() { # <file> <grep-pattern> — prints the value after the semicolon
  grep -o "$2" "$1" | head -n1 | cut -d';' -f2
}

assert_ci_parity() {
  [ -f "$CHECK_YML" ] || die "$CHECK_YML not found — run from the repository root"

  local kind check_pin docker_pin ndk
  for kind in ndk build-tools; do
    check_pin="$(pin_from "$CHECK_YML" "${kind};[0-9.]*")"
    docker_pin="$(pin_from "$DOCKERFILE" "${kind};[0-9.]*")"
    [ -n "$check_pin" ] || die "no '${kind};…' pin found in $CHECK_YML"
    [ -n "$docker_pin" ] || die "no '${kind};…' pin found in $DOCKERFILE"
    [ "$check_pin" = "$docker_pin" ] || \
      die "${kind} drift: check.yml pins $check_pin, Dockerfile pins $docker_pin"
    ok "${kind} ${check_pin} matches check.yml"
  done

  check_pin="$(pin_from "$CHECK_YML" 'platforms;android-[0-9]*')"
  docker_pin="$(pin_from "$DOCKERFILE" 'platforms;android-[0-9]*')"
  [ -n "$check_pin" ] || die "no 'platforms;android-…' pin found in $CHECK_YML"
  [ -n "$docker_pin" ] || die "no 'platforms;android-…' pin found in $DOCKERFILE"
  [ "$check_pin" = "$docker_pin" ] || \
    die "platform drift: check.yml pins $check_pin, Dockerfile pins $docker_pin"
  ok "platform ${check_pin} matches check.yml"

  ndk="$(pin_from "$CHECK_YML" 'ndk;[0-9.]*')"
  grep -q "^ENV ANDROID_NDK_ROOT=.*/ndk/${ndk}\$" "$DOCKERFILE" || \
    die "ANDROID_NDK_ROOT in the Dockerfile does not point at ndk/${ndk} (check.yml pin)"
  ok "ANDROID_NDK_ROOT points at ndk/${ndk}"
}

# ------------------------------------------------------------------------------
# Modes
# ------------------------------------------------------------------------------
verify() {
  local pinned upstream version expected actual failed=0

  pinned="$(base_digest)"
  [[ "$pinned" =~ $RE_SHA256 ]] || die "no full digest pin on the base FROM line (expected debian:trixie-slim@sha256:<64 hex> AS base)"
  info "verifying base image digest …"
  upstream="$(remote_base_digest)"
  [ -n "$upstream" ] || die "Docker Hub returned no digest for debian:trixie-slim"
  if [ "$upstream" = "$pinned" ]; then
    ok "base image digest matches upstream (${pinned:0:19}…)"
  else
    fail "base image digest drift — pinned $pinned, upstream $upstream"
    failed=1
  fi

  version="$(arg_value RUSTUP_VERSION)"
  expected="$(arg_value RUSTUP_SHA256)"
  [ -n "$version" ] || die "ARG RUSTUP_VERSION not found in $DOCKERFILE"
  [[ "$expected" =~ $RE_HEX64 ]] || die "ARG RUSTUP_SHA256 is missing or not a 64-hex sha256"
  info "verifying rustup $version archive …"
  actual="$(sha256_of_url "$(rustup_url "$version")")"
  if [ "$actual" = "$expected" ]; then
    ok "rustup $version sha256 verified"
  else
    fail "rustup $version sha256 mismatch — pinned $expected, actual $actual"
    failed=1
  fi

  expected="$(arg_value CMDLINE_TOOLS_SHA256)"
  [[ "$expected" =~ $RE_HEX64 ]] || die "ARG CMDLINE_TOOLS_SHA256 is missing or not a 64-hex sha256"
  local url
  url="$(cmdline_url)"
  [ -n "$url" ] || die "cmdline-tools archive URL not found in $DOCKERFILE"
  info "verifying cmdline-tools archive …"
  actual="$(sha256_of_url "$url")"
  if [ "$actual" = "$expected" ]; then
    ok "cmdline-tools sha256 verified"
  else
    fail "cmdline-tools sha256 mismatch — pinned $expected, actual $actual"
    failed=1
  fi

  assert_ci_parity
  [ "$failed" -eq 0 ] || die "pin verification FAILED"
  ok "all Docker pins verified"
}

audit() {
  local failed=0 line image digest

  # Every external FROM must be digest-pinned; stage references are exempt.
  while IFS= read -r line; do
    image="${line#FROM }"
    image="${image%% AS *}"
    case "$image" in
      base|toolchain|android|dev) continue ;;
    esac
    case "$image" in
      *":latest") fail "floating :latest tag: $line"; failed=1 ;;
    esac
    case "$image" in
      *"@sha256:"*)
        digest="${image##*@}"
        [[ "$digest" =~ $RE_SHA256 ]] || { fail "malformed digest pin: $line"; failed=1; }
        ;;
      *)
        fail "external FROM without digest pin: $line"
        failed=1
        ;;
    esac
  done < <(grep '^FROM ' "$DOCKERFILE")

  # The rustup installer must be the versioned archive, never the sh entry point.
  # Comment lines are documentation, not build instructions, so they are excluded.
  if grep -n 'sh\.rustup\.rs' "$DOCKERFILE" | grep -vE '^[0-9]+:[[:space:]]*#' >/dev/null 2>&1; then
    fail "floating rustup installer found (sh.rustup.rs) — use the versioned static archive"
    failed=1
  fi

  # Every cargo install must carry an explicit --version.
  while IFS= read -r line; do
    case "$line" in
      *--version*) ;;
      *) fail "cargo install without --version: $line"; failed=1 ;;
    esac
  done < <(grep 'cargo install' "$DOCKERFILE" | grep -vE '^[0-9]+:[[:space:]]*#')

  # Static archive hashes must be present and well-formed.
  [[ "$(arg_value RUSTUP_SHA256)" =~ $RE_HEX64 ]] || {
    fail "ARG RUSTUP_SHA256 missing or malformed"; failed=1;
  }
  [[ "$(arg_value CMDLINE_TOOLS_SHA256)" =~ $RE_HEX64 ]] || {
    fail "ARG CMDLINE_TOOLS_SHA256 missing or malformed"; failed=1;
  }
  [ -n "$(cmdline_url)" ] || { fail "cmdline-tools archive URL missing"; failed=1; }

  # The Android pins must agree with check.yml even in offline audits.
  if [ -f "$CHECK_YML" ]; then
    assert_ci_parity
  else
    fail "$CHECK_YML not found — cannot audit Android parity"
    failed=1
  fi

  [ "$failed" -eq 0 ] || die "pin-rule audit FAILED"
  ok "no floating references; Android pins agree with check.yml"
}

update() {
  local changed=0 pinned upstream version expected actual url
  local rustup_sha cmdline_sha

  pinned="$(base_digest)"
  [[ "$pinned" =~ $RE_SHA256 ]] || die "no full digest pin on the base FROM line"
  info "resolving upstream base digest …"
  upstream="$(remote_base_digest)"
  [ -n "$upstream" ] || die "Docker Hub returned no digest for debian:trixie-slim"
  if [ "$upstream" = "$pinned" ]; then
    ok "base image digest already current (${pinned:0:19}…)"
  else
    info "bumping base digest: ${pinned:0:19}… → ${upstream:0:19}…"
    sed -i "s|^FROM debian:trixie-slim@sha256:[0-9a-f]* AS base\$|FROM debian:trixie-slim@${upstream} AS base|" "$DOCKERFILE"
    changed=1
  fi

  version="$(arg_value RUSTUP_VERSION)"
  [ -n "$version" ] || die "ARG RUSTUP_VERSION not found in $DOCKERFILE"
  expected="$(arg_value RUSTUP_SHA256)"
  info "resolving rustup $version sha256 …"
  rustup_sha="$(sha256_of_url "$(rustup_url "$version")")"
  if [ "$rustup_sha" = "$expected" ]; then
    ok "rustup $version sha256 already current"
  else
    info "bumping rustup sha256: ${expected:0:12}… → ${rustup_sha:0:12}…"
    sed -i "s|^ARG RUSTUP_SHA256=.*|ARG RUSTUP_SHA256=${rustup_sha}|" "$DOCKERFILE"
    changed=1
  fi

  url="$(cmdline_url)"
  [ -n "$url" ] || die "cmdline-tools archive URL not found in $DOCKERFILE"
  expected="$(arg_value CMDLINE_TOOLS_SHA256)"
  info "resolving cmdline-tools sha256 …"
  cmdline_sha="$(sha256_of_url "$url")"
  if [ "$cmdline_sha" = "$expected" ]; then
    ok "cmdline-tools sha256 already current"
  else
    info "bumping cmdline-tools sha256: ${expected:0:12}… → ${cmdline_sha:0:12}…"
    sed -i "s|^ARG CMDLINE_TOOLS_SHA256=.*|ARG CMDLINE_TOOLS_SHA256=${cmdline_sha}|" "$DOCKERFILE"
    changed=1
  fi

  verify

  if [ "$changed" -eq 0 ]; then
    ok "no pin changes needed"
    return
  fi

  # Structural gates always run; the container gates need Docker.
  local script
  for script in docker/entrypoint.sh docker/android-parity.sh docker/gl-smoke.sh scripts/update-docker-pins.sh; do
    bash -n "$script" || die "shell syntax error in $script"
  done
  ok "shell syntax verified"

  if command -v docker >/dev/null 2>&1 && docker compose version >/dev/null 2>&1; then
    info "running the in-container gate contract …"
    docker compose build
    docker compose run --rm dev bash ./scripts/check.sh
    ok "Dockerfile updated and gates passed — review the diff, then commit:"
    ok "  git add docker/Dockerfile && git commit -m 'build(docker): bump pinned inputs'"
  else
    warn "Dockerfile updated, but Docker is not available here — run the gates on a Docker host:"
    warn "  docker compose build"
    warn "  docker compose run --rm dev bash ./scripts/check.sh"
  fi
}

# ------------------------------------------------------------------------------
# Entry point
# ------------------------------------------------------------------------------
cd "$(dirname "$0")/.."
[ -f "$DOCKERFILE" ] || die "$DOCKERFILE not found — run from the repository root"

case "${1:-}" in
  --verify) verify ;;
  --audit)  audit ;;
  "")       update ;;
  --help|-h)
    sed -n '3,30p' "$0" | sed 's/^# \{0,1\}//'
    ;;
  *)        die "usage: $0 [--verify | --audit]" ;;
esac
