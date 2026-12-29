#!/usr/bin/env bash
# Packs one system's player, what File > Export > Export as App makes games
# with. The editor downloads RbxNative-<version>-player-<system> the first
# time that system is asked for (`rbx_studio/src/app_export/players.rs`).
#
# Usage: player.sh <version> <system> <out dir> <file or folder>[=<name inside>]...
# Run from the repository root, with PLAYER-LICENSES.html already there.
set -euo pipefail

version="$1"
system="$2"
mkdir -p "$3"
out="$(cd "$3" && pwd)"
shift 3

name="RbxNative-$version-player-$system"
work="$(mktemp -d)"
stage="$work/$name"
mkdir "$stage"
for file in "$@"; do
  from="${file%%=*}"
  case "$file" in
    *=*) to="$stage/${file#*=}" ;;
    *) to="$stage/$(basename "$file")" ;;
  esac
  mkdir -p "$(dirname "$to")"
  cp -R "$from" "$to"
done
cp LICENSE "$stage/LICENSE.txt"
# The export puts this one in each game's `licenses` folder.
cp PLAYER-LICENSES.html "$stage/THIRD-PARTY-LICENSES.html"

case "$system" in
  windows-*) (cd "$work" && 7z a -tzip -bso0 "$out/$name.zip" "$name") ;;
  # Without this, macOS tar adds ._* AppleDouble files.
  *) COPYFILE_DISABLE=1 tar -C "$work" -czf "$out/$name.tar.gz" "$name" ;;
esac

rm -rf "$work"
ls -l "$out"
