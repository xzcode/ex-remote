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
WEBRTC_NOTICE = "f851751c645ded1b53ac12ff643557c5a10f8c8db45637c0ba525e62739d68f3"
WEBRTC_LIBRARIES = {
    "armeabi-v7a":"5415e7a02ce83e983329575e7c2e46b8ced6c75baea3c41aa52b5699ccb54eda",
    "arm64-v8a":"2b561520298d9fec3e216baf58a53fbddf4a46dfd247880cbc3821875ed20200",
    "x86":"9a532ef72dcda8b4b9874d4f578dbd3a5eb18bce01f9f91bee883bc0962dce3c",
    "x86_64":"b87bbb6d6c81c50f04538cd809575de633a789cc3555af2c5eb6ec414b148908",
}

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
    package = re.search(r"^package: name='com\.remoteex\.mobile' versionCode='([0-9]+)' versionName='([^']+)'", badging, re.M)
    assert package and int(package[1]) > 0 and re.fullmatch(r"0\.1\.0-alpha\.[1-9][0-9]*-mobile",package[2])
    version_code, version_name = int(package[1]), package[2]
    assert version_name == f"0.1.0-alpha.{version_code}-mobile"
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
        assert hashlib.sha256(z.read("assets/licenses/webrtc/NOTICE")).hexdigest()==WEBRTC_NOTICE
        versions=z.read("assets/licenses/webrtc/VERSIONS").decode("utf-8").splitlines()
        assert "WEBRTC_BUILD_VERSION=150.7871.04" in versions
        assert "WEBRTC_SRC_COMMIT=a545de45259b47dfac5f3635863e47cb601f1bb2" in versions
        assert {abi:row["libjingle_peerconnection_so.so"] for abi,row in libraries.items()}==WEBRTC_LIBRARIES
        assert not any("fixture" in n for n in names if n.startswith("assets/"))
        # Signing may add META-INF records but must not alter packaged code,
        # native libraries, manifest or other release contents.
        payload={n:hashlib.sha256(z.read(n)).hexdigest() for n in names if not n.startswith("META-INF/") and not n.endswith("/")}
    row={"schema":1,"product":"EX Remote","commit":args.commit,"run_id":args.run,
         "package":apk.name,"size":apk.stat().st_size,"sha256":digest(apk),
         "min_sdk":26,"target_sdk":35,"version_code":version_code,"version_name":version_name,"abis":list(ABIS),"libraries":libraries,
         "payload":payload,"webrtc_notice_sha256":WEBRTC_NOTICE,"publisher_signing":"unsigned_candidate","distribution_review":"pending"}
    if args.expected:
        before=json.loads(args.expected.read_text())
        for key in ("schema","product","commit","run_id","min_sdk","target_sdk","version_code","version_name","abis","libraries","payload","webrtc_notice_sha256"):
            assert row[key]==before[key],key
        print("PASS signed APK payload matches reviewed unsigned candidate")
    else:
        assert apk.name=="app-release-unsigned.apk"
        (apk.parent/"ANDROID_RELEASE_CANDIDATE.json").write_text(json.dumps(row,indent=2)+"\n")
        print("PASS unsigned release APK; not installable or authorized for public distribution")
if __name__=="__main__":
    main()
