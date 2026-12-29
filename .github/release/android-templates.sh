#!/usr/bin/env bash
# Builds what Android games with a store or ads, and every app bundle, are
# made from, and prints the files as player.sh takes them. Google's libraries
# are fetched by Gradle here and nowhere else. Usage, from the repository root:
#   android-templates.sh
set -euo pipefail

project=crates/rbx_player/android
gradle --no-daemon --project-dir "$project" \
  :app:assembleShopRelease :app:assembleAdsRelease \
  :app:bundlePlainRelease :app:bundleShopRelease :app:bundleAdsRelease >&2

outputs="$project/app/build/outputs"
aapt="$(find "$ANDROID_HOME/build-tools" -name aapt2 | sort -V | tail -1)"
for flavor in shop ads; do
  apk="$outputs/apk/$flavor/release/app-$flavor-release-unsigned.apk"
  about="$("$aapt" dump badging "$apk")"
  # What the exporter writes over (`crates/rbx_player/src/export/template.rs`).
  for text in rbxnative.placeholder.app RBXNATIVE_TITLE RBXNATIVE_VERSION; do
    grep -q "$text" <<<"$about" || { echo "$apk has no $text" >&2; exit 1; }
  done
  echo "$apk=templates/$flavor.apk"
done
# A game that only sells things must not ask for anything of ads.
if "$aapt" dump permissions "$outputs/apk/shop/release/app-shop-release-unsigned.apk" |
  grep -E 'AD_ID|ADSERVICES|AD_SERVICES' >&2; then
  echo "the shop's app asks for what only ads need" >&2
  exit 1
fi
for flavor in shop ads; do
  gradle --no-daemon --quiet --project-dir "$project" \
    :app:dependencies --configuration "${flavor}ReleaseRuntimeClasspath" >"$outputs/$flavor.txt"
  python3 -I .github/release/android-licenses.py \
    "$outputs/$flavor.txt" "${GRADLE_USER_HOME:-$HOME/.gradle}" >"$outputs/$flavor-licenses.txt"
  echo "$outputs/$flavor-licenses.txt=templates/$flavor-licenses.txt"
done
for flavor in plain shop ads; do
  echo "$outputs/bundle/${flavor}Release/app-$flavor-release.aab=templates/$flavor.aab"
done
