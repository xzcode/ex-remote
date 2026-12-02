#!/usr/bin/env bash
# Only the disposable GitHub runner. Provision the actual GStreamer runtime
# and the one WebRTC development interface used by the Rust fixture, without
# pulling in the unrelated OpenCV/VTK development dependency closure.
set -euo pipefail
test "$RUNNER_ENVIRONMENT" = github-hosted
test "$(uname -s)" = Linux
test "$(dpkg --print-architecture)" = amd64
test -d "$RUNNER_TEMP"
test -f "$GITHUB_ENV"
export DEBIAN_FRONTEND=noninteractive
sudo env DEBIAN_FRONTEND=noninteractive apt-get -o Acquire::Retries=2 -o Acquire::http::Timeout=45 \
    -o Acquire::https::Timeout=45 install -y --no-install-recommends \
    pkg-config openssl libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
    libgstreamer-plugins-bad1.0-0 gstreamer1.0-tools gstreamer1.0-plugins-base \
    gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-nice

# The Ubuntu bad-plugins dev metapackage also depends on libopencv-dev.
# Fetch the exact matching archive through apt's authenticated package
# indexes; do not install that unrelated dependency graph. Only the actual
# WebRTC interface is staged and used, without replacing system libraries.
version="$(dpkg-query -W -f='${Version}' libgstreamer-plugins-bad1.0-0)"
[[ "$version" =~ ^[0-9][0-9A-Za-z.+:~-]+$ ]]
stage="$(mktemp -d "$RUNNER_TEMP/rex-webrtc-dev.XXXXXX")"
(
    cd "$stage"
    apt-get -o Acquire::Retries=2 -o Acquire::http::Timeout=45 \
        -o Acquire::https::Timeout=45 download "libgstreamer-plugins-bad1.0-dev=$version"
    shopt -s nullglob
    files=(libgstreamer-plugins-bad1.0-dev_*.deb)
    test "${#files[@]}" = 1
    test "$(dpkg-deb -f "${files[0]}" Package)" = libgstreamer-plugins-bad1.0-dev
    test "$(dpkg-deb -f "${files[0]}" Version)" = "$version"
    test "$(dpkg-deb -f "${files[0]}" Architecture)" = amd64
    dpkg-deb -x "${files[0]}" extracted
    rm -- "${files[0]}"
)
python3 - "$stage" <<'PY'
from pathlib import Path
import subprocess
import sys
root = Path(sys.argv[1]).resolve()
lib = Path("/usr/lib/x86_64-linux-gnu")
# Verify the versioned runtime is supplied by the installed distribution
# package. Link only the normal WebRTC SONAME, not a replacement library.
runtime = lib / "libgstwebrtc-1.0.so.0"
assert runtime.is_file()
owners = subprocess.check_output(["dpkg-query", "-L", "libgstreamer-plugins-bad1.0-0"], text=True).splitlines()
assert str(runtime) in owners
pc = root / "extracted/usr/lib/x86_64-linux-gnu/pkgconfig/gstreamer-webrtc-1.0.pc"
assert pc.is_file() and not pc.is_symlink()
text = pc.read_text(encoding="utf-8")
assert text.count("libdir=${prefix}/lib/x86_64-linux-gnu\n") == 1
assert text.count("includedir=${prefix}/include\n") == 1
assert "Libs: -L${libdir} -lgstwebrtc-1.0" in text
assert "Name: gstreamer-webrtc-1.0" in text
pcdir = root / "pkgconfig"
linkdir = root / "link"
pcdir.mkdir()
linkdir.mkdir()
(linkdir / "libgstwebrtc-1.0.so").symlink_to(runtime)
text = text.replace("libdir=${prefix}/lib/x86_64-linux-gnu\n", f"libdir={linkdir}\n", 1)
text = text.replace("includedir=${prefix}/include\n", f"includedir={root / 'extracted/usr/include'}\n", 1)
(pcdir / pc.name).write_text(text, encoding="utf-8")
PY
export PKG_CONFIG_PATH="$stage/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
pkg-config --atleast-version=1.22 gstreamer-webrtc-1.0
pkg-config --atleast-version=1.20 gstreamer-app-1.0
pkg-config --atleast-version=1.20 gstreamer-sdp-1.0
pkg-config --libs gstreamer-webrtc-1.0
for element in webrtcbin nicesrc vp8enc vp8dec rtpvp8pay rtpvp8depay appsrc appsink videoconvert videoscale videorate; do
    timeout 20s gst-inspect-1.0 "$element" >/dev/null
done
printf 'PKG_CONFIG_PATH=%s\n' "$PKG_CONFIG_PATH" >>"$GITHUB_ENV"
printf 'PASS actual GStreamer runtime, plugins and exact matching WebRTC development interface (%s)\n' "$version"
