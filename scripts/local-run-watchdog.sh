#!/usr/bin/env bash
# Local Run against live Roblox: the latest API dump against the one
# COVERAGE.md was generated from, what of the new or changed members Local
# Run lacks (by security level, measured by the coverage probe against the
# latest dump), and whether the linked Luau is behind live Roblox. Writes a
# markdown report (the watchdog issue's body) to the file given, or stdout.
#
# With a second file, also whether native Team Create (crates/rbx_tc) has
# handshake values for the live Studio build, as that issue's body.
#
#   scripts/local-run-watchdog.sh [report.md [team-create.md]]
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-/dev/stdout}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The same source as sync-api-dump.yml.
read -r studio upload < <(curl -fsS https://clientsettingscdn.roblox.com/v2/client-version/WindowsStudio64 |
  jq -r '"\(.version) \(.clientVersionUpload)"')
[[ $upload == version-* ]] || { echo "unexpected Studio version: $upload" >&2; exit 1; }

# Team Create: each Studio release needs its own handshake values in
# crates/rbx_tc/builds.json (editors fetch it from dev at join time). Only a
# release newer than the newest we have counts (a rollback doesn't).
if [[ -n ${2:-} ]]; then
  live=$(cut -d. -f1,2 <<<"$studio")
  manifest=crates/rbx_tc/builds.json
  have=$(jq -r '.builds[].version' "$manifest" | sort -V | tail -1)
  tc_behind=false
  if ! jq -e --arg v "$live" 'any(.builds[]; .version == $v)' "$manifest" >/dev/null &&
    [[ $(printf '%s\n' "$have" "$live" | sort -V | tail -1) == "$live" ]]; then
    tc_behind=true
  fi
  echo "tc_behind=$tc_behind" >>"${GITHUB_OUTPUT:-/dev/null}"
  if $tc_behind; then
    cat >"$2" <<EOF
Daily check by \`scripts/local-run-watchdog.sh\` (\`.github/workflows/local-run-watchdog.yml\`). This issue is rewritten each run.

- Live Studio: \`$studio\`
- Newest handshake values in \`crates/rbx_tc/builds.json\`: \`$have\`

Native Team Create keeps joining with the \`$have\` values, which often still work on a newer release. If the server refuses them, the editor tells the user Roblox updated Team Create's handshake.

**To do** (no app release needed, editors fetch \`builds.json\` from \`dev\` when they join):
1. Capture a real Studio \`$live\` join with \`tools/tc-capture\` (relay with \`RBX_TC_TAP=<out>/tap.hex\`).
2. \`cargo run -p rbx_tc --example build_entry -- <out> $live\` prints the entry.
3. Append it to \`crates/rbx_tc/builds.json\`, run \`RBX_TC_CAPTURE_DIR=<out> cargo test -p rbx_tc\`, merge to \`dev\`. Delete \`<out>\` (it holds a live ticket).

Recipe: \`docs/research/team-create/README.md\`, "Per-build constants".
EOF
  else
    printf 'Native Team Create has handshake values for live Studio `%s` (newest in `crates/rbx_tc/builds.json`: `%s`).\n' "$studio" "$have" >"$2"
  fi
fi

curl -fsS "https://setup.rbxcdn.com/${upload}-API-Dump.json" -o "$work/latest.json"

base=$(git log -1 --format=%H -- docs/research/local-run/COVERAGE.md)
git show "$base:assets/API-Dump.json" >"$work/base.json"

COVERAGE_DUMP="$work/latest.json" COVERAGE_MISSING="$work/missing.tsv" \
  cargo run -q -p rbx_sim --example coverage >"$work/totals.txt"

auth=()
[[ -n ${GITHUB_TOKEN:-} ]] && auth=(-H "Authorization: Bearer $GITHUB_TOKEN")
upstream=$(curl -fsS "${auth[@]}" https://api.github.com/repos/luau-lang/luau/releases/latest | jq -r .tag_name)
linked=0.$(sed -n 's/^version = ".*+luau\([0-9]*\)"/\1/p' vendor/luau0-src/Cargo.toml)
constant=$(sed -n 's/^pub const LUAU_VERSION: &str = "\(.*\)";/\1/p' crates/rbx_lua/src/luau.rs)

python3 scripts/local-run-watchdog.py "$work/base.json" "$work/latest.json" \
  "$work/missing.tsv" "$work/totals.txt" "$studio" "$upstream" "$linked" "$constant" >"$out"
