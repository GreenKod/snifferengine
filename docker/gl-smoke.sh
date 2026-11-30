#!/usr/bin/env bash
# ==============================================================================
# SnifferEngine — headless GL smoke runner (vault plan 0002 — Stage 2.5)
# ==============================================================================
# Renders the platform's gl_smoke example under xvfb with llvmpipe software
# rasterization and verifies the produced screenshot. Proves the graphics
# closure end-to-end: winit window + glutin context + glow pipeline + mesa
# software rendering — with no GPU and no physical display.
#
# Usage (inside the dev container, or on any host with the engine deps):
#   bash docker/gl-smoke.sh [frame-count]
#
# Profile selection (GL_SMOKE_PROFILE):
#   dev      default — reuses the target cache produced by scripts/check.sh,
#            which is what makes the CI step incremental
#   release  production-optimized build (slower cold compile)
# ==============================================================================
set -euo pipefail
export LC_ALL=C

# xvfb-run needs the wrapper AND xauth (Debian's --no-install-recommends drops
# the latter). Fail with the remedy instead of xvfb-run's terse error.
command -v xvfb-run >/dev/null 2>&1 || {
  printf "gl-smoke: ✗ xvfb-run not found — install the xvfb package (it ships the wrapper)\n" >&2
  exit 1
}
command -v xauth >/dev/null 2>&1 || {
  printf "gl-smoke: ✗ xauth not found — xvfb-run requires it; rebuild the dev image (it is in the base layer)\n" >&2
  exit 1
}

FRAMES="${1:-3}"
WORKSPACE_DIR="${WORKSPACE:-$(pwd)}"
SHOT="${SNIFFER_SCREENSHOT_PATH:-${WORKSPACE_DIR}/smoke_screenshot.png}"
PROFILE="${GL_SMOKE_PROFILE:-dev}"
case "$PROFILE" in
  dev)     PROFILE_ARGS=() ;;
  release) PROFILE_ARGS=(--release) ;;
  *)       printf "gl-smoke: ✗ unknown GL_SMOKE_PROFILE '%s' (dev|release)\n" "$PROFILE" >&2; exit 2 ;;
esac
rm -f "$SHOT"

# Force llvmpipe so no GPU is required; xvfb provides the headless X server
# (Debian's xvfb package ships xvfb-run; -a picks a free display number).
export LIBGL_ALWAYS_SOFTWARE=1
export GALLIUM_DRIVER=llvmpipe

cd "$WORKSPACE_DIR"
xvfb-run -a \
  env SNIFFER_SMOKE_TEST_FRAMES="$FRAMES" SNIFFER_SCREENSHOT_PATH="$SHOT" \
  cargo run ${PROFILE_ARGS[@]+"${PROFILE_ARGS[@]}"} --locked \
  -p sniffer_platform_desktop --example gl_smoke

# ── Verify the produced screenshot ─────────────────────────────────────────
[ -s "$SHOT" ] || { printf "gl-smoke: ✗ no screenshot produced\n" >&2; exit 1; }
if ! head -c 4 "$SHOT" | od -An -tx1 | tr -d ' \n' | grep -q "^89504e47$"; then
  printf "gl-smoke: ✗ output is not a PNG\n" >&2
  exit 1
fi
SIZE="$(stat -c %s "$SHOT")"
if [ "$SIZE" -le 1000 ]; then
  printf "gl-smoke: ✗ suspiciously small screenshot (%s bytes)\n" "$SIZE" >&2
  exit 1
fi
printf "gl-smoke: ✓ rendered %s frame(s); screenshot %s (%s bytes)\n" \
  "$FRAMES" "$SHOT" "$SIZE" >&2
