#!/usr/bin/env python3
"""Stamp and verify fixed local component names, and smoke-test the runtime.
No download, install, capture, input, network or device registration.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import subprocess
import tempfile

NAMES = {
    "windows": ["lan_view.exe", "lan_diagnostic.exe", "lan_control.exe", "routed_diagnostic.exe", "routed_control.exe"],
    "macos": ["lan_view", "lan_diagnostic", "lan_control", "routed_diagnostic", "routed_control", "remote-ex-mac-audio"],
    "linux": ["lan_view", "lan_diagnostic", "routed_x11_view", "routed_diagnostic"],
}
PROBE = {"windows": "routed_control.exe", "macos": "routed_control", "linux": "routed_x11_view"}
ARCH = {"X64": "x86_64", "ARM64": "aarch64", "x86_64": "x86_64", "aarch64": "aarch64"}

def entry(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Expected regular component: {path.name}")
    size = path.stat().st_size
    if not 0 < size <= 512 * 1024 * 1024:
        raise ValueError(f"Invalid component size: {path.name}")
    with path.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"name": path.name, "size": size, "sha256": digest}

def manifest(directory, platform, arch, commit):
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Invalid source commit")
    return {"schema": 1, "platform": platform, "arch": ARCH[arch], "commit": commit,
            "files": [entry(directory / n) for n in NAMES[platform]]}

def probe(directory, platform):
    exe = directory / PROBE[platform]
    result = subprocess.run([str(exe.resolve()), "--runtime-check"],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL, timeout=15, check=True)
    if len(result.stdout) > 8192:
        raise ValueError("Oversized local probe response")
    p = json.loads(result.stdout)
    validate_probe(p, platform)

def validate_probe(p, platform):
    if p["schema"] != 1 or not p["initialized"] or not p["synthetic_video"]:
        raise ValueError("Synthetic codec probe failed")
    if p["version"][0] != 1 or p["version"][1] < 22:
        raise ValueError("Unsupported GStreamer version")
    optional = {"autovideosink", "pipewiresrc", "wasapi2src"}
    if platform == "linux":
        optional.remove("pipewiresrc")
    missing = set(p["missing"]) - optional
    if missing:
        raise ValueError(f"Missing required runtime elements: {sorted(missing)}")
    print("PASS local synthetic VP8 and media plugin discovery", p["version"][:3])

def desktop_probe(directory, platform, arch, commit, tag):
    """Run the actual installed main executable in explicit headless mode."""
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Invalid expected build revision")
    if tag and not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+-alpha\.[0-9]+", tag):
        raise ValueError("Invalid expected release tag")
    name = "remote-ex-desktop.exe" if platform == "windows" else "remote-ex-desktop"
    exe = directory / name
    if exe.is_symlink() or not exe.is_file():
        raise ValueError("Missing exact installed desktop executable")
    # Output outside the read-only DMG/extracted package. A new report is
    # required, even on Windows where the GUI binary has no attached console.
    with tempfile.TemporaryDirectory(prefix="remote-ex-installation-") as temp:
        path = pathlib.Path(temp).resolve() / "installation.json"
        result = subprocess.run([str(exe.resolve()), "--installation-check", str(path)],
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, timeout=60)
        if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= 8192:
            raise ValueError("Main executable did not produce a bounded installation report")
        data = json.loads(path.read_text(encoding="utf-8"))
        if result.returncode != 0:
            runtime = data.get("runtime", {})
            raise ValueError(f"Main executable installation check failed: exit={result.returncode}, manifest={runtime.get('manifest')}, probe={runtime.get('probe_status')}")
        validate_desktop_report(data, platform, arch, commit, tag)
    print(f"PASS actual main executable installation check: {platform}, {commit}")

def validate_desktop_report(data, platform, arch, commit, tag):
    if data["schema"] != 1 or data["build_commit"] != commit or data["build_tag"] != (tag or None) or data["ready"] is not True:
        raise ValueError("Installed executable build identity or readiness mismatch")
    r = data["runtime"]
    if r["schema"] != 1 or r["platform"] != platform or r["arch"] != ARCH[arch] or r["bundle_commit"] != commit:
        raise ValueError("Installed runtime revision or architecture mismatch")
    if r["manifest"] != "verified" or r["probe_status"] != "complete" or r["core_ready"] is not True:
        raise ValueError("Installed runtime prerequisites are incomplete")
    rows = r["components"]
    if len(rows) != len(NAMES[platform]) or {c["name"] for c in rows} != set(NAMES[platform]) or any(c["present"] is not True or c["integrity"] != "verified" for c in rows):
        raise ValueError("Installed main executable did not verify every sidecar")
    # Retain the original probe requirements (including Linux PipeWire).
    validate_probe(r["probe"], platform)
    if platform != "linux" and r["audio_ready"] is not True:
        raise ValueError("Installed audio prerequisites are incomplete")
    if platform == "linux" and r["portal_ready"] is not True:
        raise ValueError("Installed PipeWire prerequisites are incomplete")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["stamp", "verify", "probe", "desktop-probe"])
    parser.add_argument("--dir", type=pathlib.Path, required=True)
    parser.add_argument("--platform", choices=NAMES, required=True)
    parser.add_argument("--arch", choices=ARCH, default=os.environ.get("RUNNER_ARCH", "X64"))
    parser.add_argument("--commit", default=os.environ.get("GITHUB_SHA", ""))
    args = parser.parse_args()
    directory = args.dir.resolve()
    if args.mode == "probe":
        probe(directory, args.platform)
        return
    if args.mode == "desktop-probe":
        desktop_probe(directory, args.platform, args.arch, args.commit, os.environ.get("REMOTE_EX_BUILD_TAG", ""))
        return
    path = directory / "sidecars.json"
    if args.platform == "macos" and directory.name == "MacOS" and directory.parent.name == "Contents":
        path = directory.parent / "Resources" / "sidecars.json"
    expected = manifest(directory, args.platform, args.arch, args.commit)
    if args.mode == "stamp":
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("x", encoding="utf-8") as f:
            json.dump(expected, f, indent=2)
            f.write("\n")
    else:
        if path.is_symlink() or not path.is_file() or path.stat().st_size > 16384:
            raise ValueError("Missing or invalid sidecar manifest")
        if json.loads(path.read_text(encoding="utf-8")) != expected:
            raise ValueError("Packaged component manifest differs from staged files")
    print(f"PASS {args.mode}: {args.platform} {expected['arch']} {len(expected['files'])} components")

if __name__ == "__main__":
    main()
