#!/usr/bin/env bash
# Prints the settings cargo needs to build an Android library, for one
# target, as NAME=value lines. Usage:
#   android-env.sh <ndk folder> <target> >> "$GITHUB_ENV"
set -euo pipefail

ndk="$1"
target="$2"
# Android 9: the oldest with the Vulkan and AAudio the player counts on.
api=28

bin="$(echo "$ndk"/toolchains/llvm/prebuilt/*/bin)"
[ -x "$bin/llvm-ar" ] || { echo "no NDK toolchain in $ndk" >&2; exit 1; }
name="${target//-/_}"
upper="$(echo "$name" | tr '[:lower:]' '[:upper:]')"
clang="$bin/${target%%-*}-linux-android$api-clang"

echo "CC_$name=$clang"
echo "CXX_$name=$clang++"
echo "AR_$name=$bin/llvm-ar"
# The C++ runtime goes inside the library: an app has no other to load.
echo "CXXSTDLIB_$name=c++_static"
echo "CARGO_TARGET_${upper}_LINKER=$clang"
# Phones with 16 KB memory pages refuse a library laid out for 4 KB ones.
echo "CARGO_TARGET_${upper}_RUSTFLAGS=-C link-arg=-lc++abi -C link-arg=-Wl,-z,max-page-size=16384"
