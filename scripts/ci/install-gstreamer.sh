#!/usr/bin/env bash
set -euo pipefail
version="${GST_VERSION:?missing GST_VERSION}"
[[ "$version" == "1.26.11" ]] || exit 2
base="https://gstreamer.freedesktop.org/data/pkg/macos/$version"
cd "${RUNNER_TEMP:?}"
# The SDK mirror can terminate a long response midway. HTTP/1.1 avoids the
# observed HTTP/2 PROTOCOL_ERROR; retry partial reads as well as HTTP errors.
# curl truncates its --output file before retrying. Never install a partial file.
download() {
  local url="$1" file="$2" rc
  if curl --fail --location --silent --show-error --http1.1 \
      --proto '=https' --proto-redir '=https' \
      --retry 4 --retry-all-errors --retry-delay 3 --retry-max-time 600 \
      --connect-timeout 30 --max-time 600 --output "$file.partial" "$url"; then
    mv -f "$file.partial" "$file"
  else
    rc=$?
    rm -f "$file.partial"
    return "$rc"
  fi
}
for file in "gstreamer-1.0-$version-universal.pkg" "gstreamer-1.0-devel-$version-universal.pkg"; do
  download "$base/$file" "$file"
  download "$base/$file.sha256sum" "$file.sha256sum"
  shasum -a 256 -c "$file.sha256sum"
  sudo installer -pkg "$file" -target /
done
root=/Library/Frameworks/GStreamer.framework/Versions/1.0
test -x "$root/bin/pkg-config"
echo "$root/bin" >> "$GITHUB_PATH"
echo "PKG_CONFIG=$root/bin/pkg-config" >> "$GITHUB_ENV"
echo "PKG_CONFIG_PATH=$root/lib/pkgconfig" >> "$GITHUB_ENV"
