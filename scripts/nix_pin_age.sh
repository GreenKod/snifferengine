#!/usr/bin/env bash
# ==============================================================================
# SnifferEngine Nix Pin Age Report (vault plan 0001 — Stage 4.4)
# ==============================================================================
# Reports how old the pinned inputs in nix/pins.nix are, by querying the
# commit date of each pinned revision from the GitHub API. Pins are allowed
# to age (they are bumped deliberately, not eagerly — see nix/README.md),
# but the repository's dependency age-gate culture wants a visible warning
# when a pin goes stale.
#
# Semantics (mirrors scripts/check.sh step 8 / check_patched_crates.py):
#   * fresh pins, or unknown ages (network trouble)  → warnings only, exit 0
#   * a pin older than the threshold                 → warning, exit 0 unless
#     NIX_PIN_AGE_ENFORCE=1 (the documented blocking switch, to be flipped
#     after a bake-in period)
#   * misconfiguration (pins.nix not parseable)      → hard failure, exit 2
#
# Usage:
#   bash scripts/nix_pin_age.sh                    # report + warn (non-fatal)
#   NIX_PIN_MAX_AGE=60 bash scripts/nix_pin_age.sh
#   NIX_PIN_AGE_ENFORCE=1 bash scripts/nix_pin_age.sh   # stale = failure
#
# Non-goals: this script never edits anything and never downloads trees;
# it reads nix/pins.nix and makes one API request per pin.
# ==============================================================================
set -euo pipefail
# Regex ranges under the tr_TR (and other) collations silently exclude
# letters such as "i", which would corrupt every [a-z] match below.
export LC_ALL=C

# Relocate to the repository root so relative paths resolve from anywhere.
cd "$(dirname "$0")/.."

PINS_NIX="nix/pins.nix"
if [ ! -f "$PINS_NIX" ]; then
    echo "FATAL: $PINS_NIX not found" >&2
    exit 2
fi

NIX_PIN_MAX_AGE="${NIX_PIN_MAX_AGE:-90}"

rc=0
python3 - "$PINS_NIX" "$NIX_PIN_MAX_AGE" <<'PY' || rc=$?
import datetime
import json
import os
import re
import sys
import urllib.error
import urllib.request

pins_path, max_age = sys.argv[1], int(sys.argv[2])
in_ci = os.environ.get("GITHUB_ACTIONS") == "true"

# Parse the pin blocks of nix/pins.nix: each block carries owner, repo and a
# rev directly above the machine-read "# pin:<name>-rev" anchor comment.
try:
    src = open(pins_path, encoding="utf-8").read()
except OSError as exc:
    print(f"::error::cannot read {pins_path}: {exc}", file=sys.stderr)
    sys.exit(2)

blocks = re.findall(
    r"(\w+)\s*=\s*pin\s*\{(.*?)\};", src, re.DOTALL
)
pins = []
for name, body in blocks:
    def field(key):
        m = re.search(rf'{key}\s*=\s*"([^"]+)"', body)
        return m.group(1) if m else None

    owner, repo, rev = field("owner"), field("repo"), field("rev")
    if not (owner and repo and rev):
        print(f"::error file={pins_path}::pin '{name}' is missing owner/repo/rev")
        sys.exit(2)
    pins.append((name, owner, repo, rev))

if not pins:
    print(f"::error file={pins_path}::no pin blocks found")
    sys.exit(2)

print(f"Nix pin age report (threshold: {max_age} days)")
today = datetime.datetime.now(datetime.timezone.utc)
stale = 0

for name, owner, repo, rev in pins:
    url = f"https://api.github.com/repos/{owner}/{repo}/commits/{rev}"
    req = urllib.request.Request(url, headers={"User-Agent": "snifferengine-pin-age"})
    try:
        with urllib.request.urlopen(req, timeout=15) as resp:
            # The date lives on the git commit object (top-level "committer"
            # is the GitHub *user*, which has no date and may be null).
            date_str = json.load(resp)["commit"]["committer"]["date"]
        committed = datetime.datetime.strptime(date_str, "%Y-%m-%dT%H:%M:%SZ").replace(
            tzinfo=datetime.timezone.utc
        )
    except (urllib.error.URLError, KeyError, ValueError, TimeoutError):
        print(f"  [warn] {name}: commit date unknown (network/API unavailable) — skipped")
        continue

    age = (today - committed).days
    short = rev[:9]
    if age > max_age:
        stale += 1
        line = (
            f"  [stale] {name}: rev {short}… is {age} days old "
            f"(threshold {max_age}) — bump with scripts/update-nix-pins.sh"
        )
        print(line)
        if in_ci:
            print(f"::warning file=nix/pins.nix::{name} pin is {age} days old")
    else:
        print(f"  [ok] {name}: rev {short}… committed {date_str[:10]} → age {age} days")

if stale:
    print(f"{stale} pin(s) over the {max_age}-day threshold")
    sys.exit(1)
print("All pins within the age threshold.")
PY

case "$rc" in
    0) ;;
    1)
        if [ "${NIX_PIN_AGE_ENFORCE:-0}" = "1" ]; then
            echo "Nix pin age gate (ENFORCED): stale pins fail the run."
            exit 1
        fi
        echo "Nix pin age gate: stale pin(s) reported as warnings (non-fatal)."
        echo "Set NIX_PIN_AGE_ENFORCE=1 to make staleness blocking after the bake-in period."
        ;;
    2)
        echo "Nix pin age gate: configuration error in nix/pins.nix." >&2
        exit 2
        ;;
    *)
        echo "Nix pin age gate: unexpected exit code $rc." >&2
        exit "$rc"
        ;;
esac
