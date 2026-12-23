#!/usr/bin/env bash
# Pinned upstream SDK candidate, full software codecs and all four ABIs.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=150.7871.04
sha=1872dda4e3bf7d6ea6f7c6e11861332081c57081a1e62fc82fab72415c69c84c
dir=build/android-webrtc
target="$dir/webrtc.aar"
mkdir -p "$dir"
# A restored Actions cache is only a download optimization, not a trust root.
# Reject symlinks and directories rather than following or overwriting them.
if [[ -e "$target" || -L "$target" ]]; then
    [[ -f "$target" && ! -L "$target" ]] || { echo 'Invalid staged WebRTC path' >&2; exit 1; }
    if printf '%s  %s\n' "$sha" "$target" | sha256sum -c - &&
       python3 scripts/ci/check-android-native.py --webrtc "$target"; then
        echo 'Using exact verified WebRTC SDK from cache'
        exit 0
    fi
    echo 'Discarding invalid generated WebRTC cache; fetching exact reviewed SDK' >&2
    rm -f -- "$target"
fi
tmp=$(mktemp "$dir/.download.XXXXXX")
trap 'rm -f -- "$tmp"' EXIT
relative="io/github/webrtc-sdk/android/$version/android-$version.aar"
# Both URLs are Maven Central distribution endpoints. Retries handle 429,
# interrupted responses and transient 5xx; no version or digest fallback.
downloaded=false
for base in https://repo.maven.apache.org/maven2 https://repo1.maven.org/maven2; do
    : > "$tmp"
    if curl --fail --location --silent --show-error --http1.1 \
        --proto '=https' --proto-redir '=https' --max-redirs 3 \
        --retry 3 --retry-all-errors --retry-max-time 180 --connect-timeout 20 \
        --max-time 120 --max-filesize 67108864 \
        "$base/$relative" -o "$tmp"; then
        downloaded=true
        break
    fi
    echo "WebRTC download failed at $base; trying the next reviewed endpoint" >&2
done
[[ "$downloaded" == true ]] || { echo 'All reviewed WebRTC download endpoints failed' >&2; exit 1; }
# A successful HTTP response with different bytes is an integrity failure,
# not a reason to silently accept an alternate version or unreviewed mirror.
printf '%s  %s\n' "$sha" "$tmp" | sha256sum -c -
python3 scripts/ci/check-android-native.py --webrtc "$tmp"
mv -f -- "$tmp" "$target"
echo 'Staged exact reviewed WebRTC SDK'
