#!/usr/bin/env python3
"""Record an exact debug candidate. No release signing or physical acceptance."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import zipfile

ABIS = ("armeabi-v7a", "arm64-v8a", "x86", "x86_64")

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--apk", type=Path, required=True)
    p.add_argument("--aapt", type=Path, required=True)
    p.add_argument("--commit", required=True)
    args = p.parse_args()
    assert re.fullmatch(r"[0-9a-f]{40}", args.commit)
    assert args.apk.name == "app-debug.apk" and args.apk.is_file() and not args.apk.is_symlink()
    badging = subprocess.check_output([str(args.aapt), "dump", "badging", str(args.apk)], text=True, timeout=20)
    perms = subprocess.check_output([str(args.aapt), "dump", "permissions", str(args.apk)], text=True, timeout=20)
    assert "sdkVersion:'26'" in badging.splitlines()
    assert "targetSdkVersion:'35'" in badging.splitlines()
    assert "package: name='com.remoteex.mobile'" in badging
    permissions = set(re.findall(r"uses-permission(?:-sdk-\d+)?: name='([^']+)'", perms))
    assert permissions == {"android.permission.INTERNET"}, permissions
    libraries = {}
    with zipfile.ZipFile(args.apk) as z:
        for abi in ABIS:
            libraries[abi] = {
                name: hashlib.sha256(z.read(f"lib/{abi}/{name}")).hexdigest()
                for name in ("libremote_ex_android.so", "libjingle_peerconnection_so.so")
            }
    digest = hashlib.file_digest(args.apk.open("rb"), "sha256").hexdigest()
    record = {
        "schema": 1, "product": "EX Remote", "commit": args.commit,
        "scope": "android-native-development-candidate",
        "package": args.apk.name, "size": args.apk.stat().st_size, "sha256": digest,
        "min_sdk": 26, "target_sdk": 35, "abis": list(ABIS), "libraries": libraries,
        "webrtc_sdk": "io.github.webrtc-sdk:android:150.7871.04",
        "publisher_signing": "debug_only", "physical_device_acceptance": "pending",
        "distribution_review": "incomplete", "runtime_acceptance": "separate_same_run_jobs",
    }
    dest = args.apk.parent
    path = dest / "ANDROID_BUILD.json"
    path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    (dest / "SHA256SUMS.txt").write_text(
        f"{digest}  {args.apk.name}\n{hashlib.file_digest(path.open('rb'), 'sha256').hexdigest()}  ANDROID_BUILD.json\n",
        encoding="utf-8")
    print("PASS exact APK identity, SDK, INTERNET-only permissions and candidate evidence")

if __name__ == "__main__":
    main()
