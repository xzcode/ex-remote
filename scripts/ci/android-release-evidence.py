#!/usr/bin/env python3
"""Verify release APK package/ABI/permission/asset identity without signing."""
import argparse
import hashlib
import json
import re
import subprocess
import zipfile
from pathlib import Path

ABIS = ("armeabi-v7a", "arm64-v8a", "x86", "x86_64")

def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--apk",type=Path,required=True)
    p.add_argument("--aapt",type=Path,required=True)
    p.add_argument("--commit",required=True)
    p.add_argument("--run",required=True)
    p.add_argument("--expected",type=Path)
    args=p.parse_args()
    assert re.fullmatch(r"[0-9a-f]{40}",args.commit)
    assert re.fullmatch(r"[1-9][0-9]*",args.run)
    apk=args.apk
    assert apk.is_file() and not apk.is_symlink() and 0<apk.stat().st_size<=256*1024*1024
    badging=subprocess.check_output([str(args.aapt),"dump","badging",str(apk)],text=True,timeout=30)
    permissions=subprocess.check_output([str(args.aapt),"dump","permissions",str(apk)],text=True,timeout=30)
    assert "package: name='com.remoteex.mobile'" in badging
    assert "sdkVersion:'26'" in badging.splitlines() and "targetSdkVersion:'35'" in badging.splitlines()
    assert "application-debuggable" not in badging
    assert set(re.findall(r"uses-permission(?:-sdk-\d+)?: name='([^']+)'",permissions))=={"android.permission.INTERNET"}
    with zipfile.ZipFile(apk) as z:
        names=z.namelist()
        assert len(names)==len(set(names))
        libraries={abi:{n:hashlib.sha256(z.read(f"lib/{abi}/{n}")).hexdigest() for n in ("libremote_ex_android.so","libjingle_peerconnection_so.so")} for abi in ABIS}
        expected={f"lib/{abi}/{n}" for abi in ABIS for n in libraries[abi]}
        assert {n for n in names if n.startswith("lib/") and n.endswith(".so")}==expected
        assert json.loads(z.read("assets/view-config.json"))=={"schema":1,"mode":"disabled"}
        assert not any("fixture" in n for n in names if n.startswith("assets/"))
        # Signing may add META-INF records but must not alter packaged code,
        # native libraries, manifest or other release contents.
        payload={n:hashlib.sha256(z.read(n)).hexdigest() for n in names if not n.startswith("META-INF/") and not n.endswith("/")}
    row={"schema":1,"product":"EX Remote","commit":args.commit,"run_id":args.run,
         "package":apk.name,"size":apk.stat().st_size,"sha256":digest(apk),
         "min_sdk":26,"target_sdk":35,"abis":list(ABIS),"libraries":libraries,
         "payload":payload,"publisher_signing":"unsigned_candidate","distribution_review":"pending"}
    if args.expected:
        before=json.loads(args.expected.read_text())
        for key in ("schema","product","commit","run_id","min_sdk","target_sdk","abis","libraries","payload"):
            assert row[key]==before[key],key
        print("PASS signed APK payload matches reviewed unsigned candidate")
    else:
        assert apk.name=="app-release-unsigned.apk"
        (apk.parent/"ANDROID_RELEASE_CANDIDATE.json").write_text(json.dumps(row,indent=2)+"\n")
        print("PASS unsigned release APK; not installable or authorized for public distribution")
if __name__=="__main__":
    main()
