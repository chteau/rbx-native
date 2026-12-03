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
# crates/rbx_tc/src/builds/0.<minor>. Only a release newer than the newest we
# have counts (a rollback doesn't).
if [[ -n ${2:-} ]]; then
  live=$(cut -d. -f1,2 <<<"$studio")
  have=$(ls crates/rbx_tc/src/builds | sort -V | tail -1)
  tc_behind=false
  if [[ ! -d crates/rbx_tc/src/builds/$live && $(printf '%s\n' "$have" "$live" | sort -V | tail -1) == "$live" ]]; then
    tc_behind=true
  fi
  echo "tc_behind=$tc_behind" >>"${GITHUB_OUTPUT:-/dev/null}"
  if $tc_behind; then
    cat >"$2" <<EOF
Daily check by \`scripts/local-run-watchdog.sh\` (\`.github/workflows/local-run-watchdog.yml\`). This issue is rewritten each run.

- Live Studio: \`$studio\`
- Newest handshake values in \`crates/rbx_tc/src/builds\`: \`$have\`

Native Team Create keeps joining with the \`$have\` values, which often still work on a newer release. If the server refuses them, the editor tells the user Roblox updated Team Create's handshake and RbxNative needs an update.

**To do:** capture a real Studio \`$live\` join, then add \`crates/rbx_tc/src/builds/$live\` and its \`Build\` in \`session.rs\` (recipe: \`docs/research/team-create/README.md\`, "Per-build constants").
EOF
  else
    printf 'Native Team Create has handshake values for live Studio `%s` (newest in `crates/rbx_tc/src/builds`: `%s`).\n' "$studio" "$have" >"$2"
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
