#!/usr/bin/env bash
# Builds the Swift part of an iPhone player, on a Mac with Xcode, and prints
# what the player is linked with, one argument a line. Usage:
#   ios/build.sh <out dir>                       the App Store
#   ios/build.sh <out dir> <frameworks dir>      and Google's ads
# The frameworks are GoogleMobileAds.framework and
# UserMessagingPlatform.framework, for an iPhone: Google's, fetched by CI.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1"
out="$(cd "$1" && pwd)"
sdk="$(xcrun --sdk iphoneos --show-sdk-path)"
swift="$(dirname "$(dirname "$(xcrun --find swiftc)")")/lib/swift/iphoneos"

more=()
if [ $# -gt 1 ]; then
  frameworks="$(cd "$2" && pwd)"
  more=(-D ADS -F "$frameworks")
fi

xcrun --sdk iphoneos swiftc \
  -target arm64-apple-ios15.0 -sdk "$sdk" -swift-version 5 -O \
  -parse-as-library -emit-library -static -module-name RbxNative \
  ${more[@]+"${more[@]}"} \
  "$here/Bridge.swift" "$here/Shop.swift" "$here/Ads.swift" \
  -o "$out/librbx_native.a" >&2

# Swift itself is part of iOS; its library folders only have the stubs.
printf '%s\n' "$out/librbx_native.a" \
  -L"$sdk/usr/lib/swift" -L"$swift" -Wl,-rpath,/usr/lib/swift \
  -framework StoreKit -framework UIKit
if [ $# -gt 1 ]; then
  printf '%s\n' -ObjC "-F$frameworks" \
    -framework GoogleMobileAds -framework UserMessagingPlatform \
    -Wl,-rpath,@executable_path/Frameworks
fi
