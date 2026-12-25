#!/usr/bin/env bash
# The quick loop while working: lints and tests only the crates you changed
# and the ones built on them. Changed means since the last push, or since the
# commit you give it, what isn't committed yet included.
#
#   ./scripts/test-changed.sh          # since the last push
#   ./scripts/test-changed.sh dev      # since this branch left dev
#   ./scripts/test-changed.sh --list   # only say what it would test
#
# ./scripts/check.sh is still the gate before merging: it runs everything.
set -euo pipefail
cd "$(dirname "$0")/.."

list=false
since=""
for argument in "$@"; do
  case "$argument" in
    --list) list=true ;;
    *) since="$argument" ;;
  esac
done
if [ -z "$since" ]; then
  since="$(git rev-parse --abbrev-ref '@{upstream}' 2>/dev/null || echo dev)"
fi
base="$(git merge-base "$since" HEAD)"

crates="" everything=""
while IFS= read -r file; do
  case "$file" in
    crates/*/*)
      crate="${file#crates/}"
      crate="${crate%%/*}"
      # A crate this branch deleted has nothing left to test.
      if [ -f "crates/$crate/Cargo.toml" ]; then
        crates="$crates$crate"$'\n'
      fi
      ;;
    # Nothing a test reads.
    docs/* | screenshots/* | .github/* | scripts/*) ;;
    BENCHMARKS.md | CHANGELOG.md | CONTRIBUTING.md | CREDITS.md | GUIDELINES.md) ;;
    README.md | ROADMAP.md | SPECS.md | THEMES.md | UX_GUIDELINES.md) ;;
    # The lock file, vendored crates, shared assets: anyone may read them.
    *) everything="$file" ;;
  esac
done < <(
  git diff --name-only "$base"
  git ls-files --others --exclude-standard
)
crates="$(printf '%s' "$crates" | sort -u)"

if [ -n "$everything" ]; then
  echo "Everything: $everything can reach any crate"
  filter="all()"
elif [ -z "$crates" ]; then
  echo "No crate changed since $since"
  exit 0
else
  echo "Changed since $since: $(echo "$crates" | tr '\n' ' ')"
  filter="$(echo "$crates" | sed 's/.*/rdeps(=&)/' | paste -sd '|' -)"
fi
if $list; then
  echo "Would test: $filter"
  exit 0
fi

cargo fmt --all -- --check
packages=()
if [ -z "$everything" ]; then
  while IFS= read -r crate; do packages+=(-p "$crate"); done <<<"$crates"
else
  packages=(--workspace)
fi
cargo clippy "${packages[@]}" --all-targets -- -D warnings
cargo nextest run --workspace --no-fail-fast -E "$filter"
