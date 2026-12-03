#!/usr/bin/env python3
"""Offline review of the exact upstream Android WebRTC build evidence.

This is a release-review aid, not a downloader, a license decision, or proof
that the generated NOTICE covers every component of the final APK.
"""
import argparse
import hashlib
import io
import json
from pathlib import Path
import tarfile
import zipfile

VERSION = "150.7871.04"
SOURCE = "a545de45259b47dfac5f3635863e47cb601f1bb2"
BUILD = "717ec1dc5a94389d691e09cccaf3d7b3364fb4b7"
PUBLISH = "1d6a68a74162d3f218f9681d49c6b5eef8f02800"
RUN = 39894397638
ARTIFACT = 12477894989
ARTIFACT_SHA = "4890990088d09d7a3f5178763b4a2f0827690d6f5ed46bda68daedacec24f1d2"
UPSTREAM_AAR_SHA = "f15e6bf94c1cbb9d6defaa95f04d1ae16b84e897f584032781091022d8366e30"
MAVEN_AAR_SHA = "1872dda4e3bf7d6ea6f7c6e11861332081c57081a1e62fc82fab72415c69c84c"
ABIS = ("armeabi-v7a", "arm64-v8a", "x86", "x86_64")
LIB = "libjingle_peerconnection_so.so"
MIB = 1024 * 1024
WANTED = {"webrtc/NOTICE": 8 * MIB, "webrtc/VERSIONS": 64 * 1024,
          "webrtc/aar/libwebrtc.aar": 64 * MIB}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def file_sha(path, limit, expected):
    require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= limit,
            "Invalid evidence file type or size")
    with path.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    require(digest == expected, "Evidence SHA-256 differs from pinned record")
    return digest


def exact_member(z, name, limit):
    rows = [x for x in z.infolist() if x.filename == name]
    require(len(rows) == 1 and not rows[0].is_dir() and 0 < rows[0].file_size <= limit,
            "Missing, duplicate or oversized ZIP member: " + name)
    return rows[0]


def extract_review(artifact):
    result = {}
    with zipfile.ZipFile(artifact) as archive:
        require([x.filename for x in archive.infolist()] == ["webrtc.tar.gz"],
                "Unexpected upstream workflow ZIP layout")
        info = exact_member(archive, "webrtc.tar.gz", 384 * MIB)
        with archive.open(info) as packed, tarfile.open(fileobj=packed, mode="r|gz") as tar:
            total = count = 0
            for member in tar:
                count += 1
                total += member.size
                require(count <= 250000 and 0 <= total <= 4 * 1024 * MIB,
                        "Upstream TAR exceeds review bounds")
                name = member.name.removeprefix("./")
                if name not in WANTED:
                    continue
                require(name not in result and member.isfile() and 0 < member.size <= WANTED[name],
                        "Invalid or duplicate review member: " + name)
                f = tar.extractfile(member)
                require(f is not None, "Cannot read selected review member")
                with f:
                    data = f.read(WANTED[name] + 1)
                require(len(data) == member.size, "Truncated review member")
                result[name] = data
    require(set(result) == set(WANTED), "Upstream NOTICE, VERSIONS or original AAR missing")
    return result


def native_hashes(aar):
    with zipfile.ZipFile(aar) as z:
        expected = {f"jni/{abi}/{LIB}" for abi in ABIS}
        native = [x.filename for x in z.infolist() if x.filename.startswith("jni/") and x.filename.endswith(".so")]
        require(len(native) == len(expected) and set(native) == expected, "Unexpected AAR native library set")
        return {abi: sha(z.read(exact_member(z, f"jni/{abi}/{LIB}", 32 * MIB))) for abi in ABIS}


def review(artifact, maven, output):
    file_sha(artifact, 384 * MIB, ARTIFACT_SHA)
    file_sha(maven, 64 * MIB, MAVEN_AAR_SHA)
    rows = extract_review(artifact)
    upstream = rows["webrtc/aar/libwebrtc.aar"]
    require(sha(upstream) == UPSTREAM_AAR_SHA, "Original AAR differs from published release asset")
    versions = rows["webrtc/VERSIONS"].decode("utf-8")
    for key, value in (("WEBRTC_BUILD_VERSION", VERSION), ("WEBRTC_SRC_COMMIT", SOURCE)):
        matches = [x for x in versions.splitlines() if x.startswith(key + "=")]
        require(matches == [f"{key}={value}"], "Upstream version record differs: " + key)
    notice = rows["webrtc/NOTICE"]
    require(notice.decode("utf-8").strip(), "Empty upstream NOTICE")
    upstream_libs = native_hashes(io.BytesIO(upstream))
    maven_libs = native_hashes(maven)
    require(upstream_libs == maven_libs, "Maven native library differs from upstream build; stop distribution review")
    # Never extract archive paths; write only three fixed new review files.
    output.mkdir(parents=False, exist_ok=False)
    (output / "NOTICE").write_bytes(notice)
    (output / "VERSIONS").write_bytes(rows["webrtc/VERSIONS"])
    record = {"schema": 1, "sdk": VERSION, "source_commit": SOURCE, "build_commit": BUILD,
              "publish_commit": PUBLISH, "upstream_run": RUN, "upstream_artifact": ARTIFACT,
              "artifact_sha256": ARTIFACT_SHA, "upstream_aar_sha256": UPSTREAM_AAR_SHA,
              "maven_aar_sha256": MAVEN_AAR_SHA, "matching_native_libraries": maven_libs,
              "notice_sha256": sha(notice), "versions_sha256": sha(rows["webrtc/VERSIONS"]),
              "scope": "exact upstream native-library and notice association",
              "distribution_review": "pending", "publisher_signing": "not assessed"}
    (output / "ANDROID_WEBRTC_REVIEW.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    print("PASS exact upstream artifact, original AAR, version record and four Maven native libraries; distribution review remains pending")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--upstream-artifact", type=Path, required=True)
    p.add_argument("--maven-aar", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True, help="New directory for original NOTICE, VERSIONS and review JSON")
    args = p.parse_args()
    try:
        review(args.upstream_artifact, args.maven_aar, args.output)
    except (ValueError, OSError, tarfile.TarError, zipfile.BadZipFile) as error:
        p.exit(1, f"Review refused: {error}\n")


if __name__ == "__main__":
    main()
