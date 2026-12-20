#!/usr/bin/env bash
# ==============================================================================
# SnifferUI Framework Gate
# ==============================================================================
# One command that proves the framework is consistent:
#   1. every framework module parses (node --check),
#   2. the generator is deterministic (two runs are byte-identical),
#   3. the committed bundle matches the generator output (no drift),
#   4. framework/types.d.ts matches the exported JS API surface.
# ==============================================================================
set -euo pipefail

cd "$(dirname "$0")/.."

if ! command -v node >/dev/null 2>&1; then
    echo "[FAIL] node is required for the framework gate." >&2
    exit 1
fi

for file in framework/*.js; do
    node --check "$file"
done

tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

node scripts/build_framework.mjs --out "$tmp_dir/run1.js" >/dev/null
node scripts/build_framework.mjs --out "$tmp_dir/run2.js" >/dev/null

if ! cmp -s "$tmp_dir/run1.js" "$tmp_dir/run2.js"; then
    echo "[FAIL] framework generator is not deterministic." >&2
    exit 1
fi

if ! cmp -s "$tmp_dir/run1.js" framework/sniffer_ui.js; then
    echo "[FAIL] framework/sniffer_ui.js is out of date. Run: node scripts/build_framework.mjs" >&2
    exit 1
fi

node scripts/check_framework_types.mjs

echo "Framework gate passed: syntax, idempotence, bundle drift and types.d.ts are clean."
