#!/usr/bin/env python3
"""Collect same-build Android dependency evidence; never grant distribution approval."""
import argparse
import hashlib
import json
import re
import tempfile
from pathlib import Path
from dependency_inventory import cargo

MAX_JSON = 8 * 1024 * 1024
AAR_SHA = "1872dda4e3bf7d6ea6f7c6e11861332081c57081a1e62fc82fab72415c69c84c"
NOTICE_SHA = "f851751c645ded1b53ac12ff643557c5a10f8c8db45637c0ba525e62739d68f3"

def require(ok, reason):
    if not ok:
        raise ValueError(reason)

def sha(path, maximum):
    require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= maximum, "Invalid evidence file")
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()

def load(path):
    sha(path, MAX_JSON)
    return json.loads(path.read_text(encoding="utf-8"))

def save(path, record):
    data = (json.dumps(record, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    require(len(data) <= MAX_JSON, "Dependency inventory exceeds limit")
    with path.open("xb") as stream:
        stream.write(data)

def identity(commit, run):
    require(re.fullmatch(r"[a-f0-9]{40}", commit) and re.fullmatch(r"[1-9][0-9]*", run), "Invalid build identity")

def lock_record(lock, scope):
    checksum = sha(lock, MAX_JSON)
    rows = cargo(lock, scope)
    require(0 < len(rows) <= 10000, "Unexpected lockfile inventory size")
    return {"lock_sha256": checksum, "packages": rows}

def native_record(lock, commit, run):
    identity(commit, run)
    return {"schema": 1, "commit": commit, "run_id": run, "native": lock_record(lock, "android-native")}

def review_record(native, wasm, evidence, apk, aar, commit, run):
    identity(commit, run)
    require(native.get("schema") == 1 and native.get("commit") == commit and native.get("run_id") == run, "Native dependency evidence belongs to another build")
    record = native.get("native", {})
    packages = record.get("packages", [])
    require(isinstance(packages,list) and 0 < len(packages) <= 10000 and all(p.get("scope") == "android-native" for p in packages), "Invalid native inventory")
    require(re.fullmatch(r"[a-f0-9]{64}",record.get("lock_sha256","")), "Missing native lockfile digest")
    require(evidence.get("commit") == commit and evidence.get("run_id") == run and evidence.get("publisher_signing") == "unsigned_candidate", "Unsigned APK evidence belongs to another build")
    require(evidence.get("package") == "app-release-unsigned.apk" and apk.name == evidence.get("package"), "Unexpected APK candidate")
    apk_sha = sha(apk,256*1024*1024)
    require(apk_sha == evidence.get("sha256") and apk.stat().st_size == evidence.get("size"), "APK differs from release evidence")
    require(evidence.get("webrtc_notice_sha256") == NOTICE_SHA and sha(aar,64*1024*1024) == AAR_SHA, "WebRTC source/notice evidence differs")
    return {"schema":1,"commit":commit,"run_id":run,"apk_sha256":apk_sha,
            "native":record,"wasm":lock_record(wasm,"android-wasm"),
            "webrtc":{"aar_sha256":AAR_SHA,"notice_sha256":NOTICE_SHA,"version":"150.7871.04"},
            "scope":"resolved lockfile inputs and exact APK/WebRTC evidence, not binary inclusion or complete license review",
            "review_required":["Rust and WASM dependencies and applicable notices","Java/Android and native WebRTC dependencies including codec terms","Project license and distribution rights","Owner-controlled publisher signing and approval"],
            "distribution_review":"pending"}

def self_test():
    commit="a"*40;run="123"
    with tempfile.TemporaryDirectory() as temp:
        root=Path(temp);lock=root/"Cargo.lock"
        lock.write_text('version = 3\n[[package]]\nname = "fixture"\nversion = "1.0.0"\n',encoding="utf-8")
        native=native_record(lock,commit,run)
        assert native["native"]["packages"][0]["license_evidence"]=="local_project_license_pending"
        path=root/"native.json";save(path,native);assert load(path)==native
        try:save(path,native)
        except FileExistsError:pass
        else:raise AssertionError("overwrote review evidence")
        for bad in ({**native,"commit":"b"*40},{**native,"run_id":"124"}):
            try:review_record(bad,lock,{},root/"app-release-unsigned.apk",root/"webrtc.aar",commit,run)
            except ValueError as e:assert "another build" in str(e)
            else:raise AssertionError("accepted mismatched source")
    print("PASS offline Android inventory identity, local-license uncertainty and non-overwrite")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--self-test",action="store_true")
    sub=p.add_subparsers(dest="mode")
    for mode in ("native","final"):
        q=sub.add_parser(mode);q.add_argument("--commit",required=True);q.add_argument("--run",required=True)
        q.add_argument("--lock",type=Path,required=True);q.add_argument("--out",type=Path,required=True)
        if mode=="final":
            for name in ("native","evidence","apk","aar"):q.add_argument("--"+name,type=Path,required=True)
    a=p.parse_args()
    if a.self_test:self_test();return
    if a.mode=="native":record=native_record(a.lock,a.commit,a.run)
    elif a.mode=="final":record=review_record(load(a.native),a.lock,load(a.evidence),a.apk,a.aar,a.commit,a.run)
    else:p.error("choose native or final")
    save(a.out,record)
    print("PASS dependency evidence collected; distribution approval remains pending")
if __name__=="__main__":
    main()
