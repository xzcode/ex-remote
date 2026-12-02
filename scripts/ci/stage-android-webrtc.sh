#!/usr/bin/env bash
# Pinned upstream SDK candidate, full software codecs and all four ABIs.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=150.7871.04
sha=1872dda4e3bf7d6ea6f7c6e11861332081c57081a1e62fc82fab72415c69c84c
dir=build/android-webrtc
mkdir -p "$dir"
tmp=$(mktemp "$dir/.download.XXXXXX")
trap 'rm -f "$tmp"' EXIT
curl --fail --location --silent --show-error --max-time 120 \
    "https://repo.maven.apache.org/maven2/io/github/webrtc-sdk/android/$version/android-$version.aar" -o "$tmp"
printf '%s  %s\n' "$sha" "$tmp" | sha256sum -c -
mv "$tmp" "$dir/webrtc.aar"
python3 scripts/ci/check-android-native.py --webrtc "$dir/webrtc.aar"
