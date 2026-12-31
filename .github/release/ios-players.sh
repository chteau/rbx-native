#!/usr/bin/env bash
# Builds the iPhone players with the App Store's code, without and with
# Google's ads, and prints the files as player.sh takes them. Needs a Mac with
# Xcode. Google's frameworks are fetched here and nowhere else. Usage, from the
# repository root:
#   ios-players.sh <work dir>
set -euo pipefail

mkdir -p "$1"
work="$(cd "$1" && pwd)"
target=aarch64-apple-ios
swift=crates/rbx_player/ios
# StoreKit 2 starts there; `export/apple.rs` says the same in the app.
export IPHONEOS_DEPLOYMENT_TARGET=15.0

# From the Package.swift of googleads/swift-package-manager-google-mobile-ads
# and googleads/swift-package-manager-google-user-messaging-platform.
fetch() { # name, url, sha256
  curl -fsSL --retry 3 -o "$work/$1.zip" "$2"
  echo "$3  $work/$1.zip" | shasum -a 256 -c - >&2
  unzip -q "$work/$1.zip" -d "$work/$1"
  local found
  found="$(find "$work/$1" -type d -path "*$1.xcframework/ios-arm64/$1.framework" | head -1)"
  [ -n "$found" ] || { echo "no $1.framework for iPhones" >&2; exit 1; }
  cp -R "$found" "$work/Frameworks/"
}

player() { # flavor, feature, what build.sh takes
  local flavor="$1" feature="$2" args=()
  shift 2
  while IFS= read -r arg; do
    args+=(-C "link-arg=$arg")
  done < <("$swift/build.sh" "$work/$flavor" "$@")
  # An error in there doesn't stop this by itself.
  [ "${#args[@]}" -gt 0 ] || { echo "the Swift part didn't build" >&2; exit 1; }
  cargo rustc --release --locked -p rbx_player --bin rbxplayer \
    --features "$feature" --target "$target" -- "${args[@]}" >&2
  cp "target/$target/release/rbxplayer" "$work/rbxplayer-$flavor"
  echo "$work/rbxplayer-$flavor=rbxplayer-$flavor"
}

rm -rf "$work/Frameworks"
mkdir -p "$work/Frameworks"
fetch GoogleMobileAds \
  https://dl.google.com/googleadmobadssdk/9721b8258709181c/googlemobileadsios-spm-13.13.0.zip \
  9721b8258709181c07ccb886f1acb60d2675e56992f70ef0780161ef2cee555b
fetch UserMessagingPlatform \
  https://dl.google.com/googleadmobadssdk/90fe6bf3b0f4ce0d/googleusermessagingplatformios-spm-3.1.0.zip \
  90fe6bf3b0f4ce0d0199628c0871de58b6f673375148b98d52348aecc86db231

player shop ios-store
player ads ios-ads "$work/Frameworks"
# Only for compiling, and Xcode leaves them out of an app too.
find "$work/Frameworks" -type d \
  \( -name Headers -o -name PrivateHeaders -o -name Modules \) -prune -exec rm -rf {} +
echo "$work/Frameworks=Frameworks"
