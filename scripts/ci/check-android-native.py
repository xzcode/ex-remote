#!/usr/bin/env python3
"""Inspect exact Android native libraries, ELF architecture and load alignment."""
import argparse
import hashlib
import pathlib
import struct
import zipfile

NAME = "libremote_ex_android.so"
ABIS = {"armeabi-v7a": (1, 40), "arm64-v8a": (2, 183), "x86": (1, 3), "x86_64": (2, 62)}
MAX = 32 * 1024 * 1024
WEBRTC_NAME = "libjingle_peerconnection_so.so"
WEBRTC_SHA256 = "1872dda4e3bf7d6ea6f7c6e11861332081c57081a1e62fc82fab72415c69c84c"

def inspect(data, abi, minimum_alignment=16384):
    klass, machine = ABIS[abi]
    assert 64 <= len(data) <= MAX, (abi, "size")
    assert data[:4] == b"\x7fELF" and data[4:7] == bytes((klass, 1, 1)), (abi, "ELF class/byte order")
    assert struct.unpack_from("<HH", data, 16) == (3, machine), (abi, "ELF type/machine")
    if klass == 2:
        offset = struct.unpack_from("<Q", data, 32)[0]
        entsize, count = struct.unpack_from("<HH", data, 54)
        expected = 56
    else:
        offset = struct.unpack_from("<I", data, 28)[0]
        entsize, count = struct.unpack_from("<HH", data, 42)
        expected = 32
    assert entsize == expected and 0 < count <= 128 and offset + count * entsize <= len(data), (abi, "ELF program headers")
    loads = 0
    for i in range(count):
        at = offset + i * entsize
        if struct.unpack_from("<I", data, at)[0] != 1:
            continue
        loads += 1
        if klass == 2:
            off, addr = struct.unpack_from("<QQ", data, at + 8)
            align = struct.unpack_from("<Q", data, at + 48)[0]
        else:
            off, addr = struct.unpack_from("<II", data, at + 4)
            align = struct.unpack_from("<I", data, at + 28)[0]
        assert align >= minimum_alignment and align & (align - 1) == 0 and off % align == addr % align, (abi, "PT_LOAD alignment")
    assert loads > 0, (abi, "missing PT_LOAD")
    return hashlib.sha256(data).hexdigest()

def directory(root):
    rows = {}
    actual = sorted(p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file() or p.is_symlink())
    assert actual == sorted(f"{abi}/{NAME}" for abi in ABIS), "unexpected native library list"
    for abi in ABIS:
        p = root / abi / NAME
        assert p.is_file() and not p.is_symlink() and 0 < p.stat().st_size <= MAX
        rows[abi] = inspect(p.read_bytes(), abi)
    return rows

def webrtc(path):
    assert path.is_file() and 0 < path.stat().st_size <= 64*1024*1024
    assert hashlib.file_digest(path.open("rb"), "sha256").hexdigest() == WEBRTC_SHA256
    rows = {}
    with zipfile.ZipFile(path) as z:
        assert b'android:minSdkVersion="21"' in z.read("AndroidManifest.xml")
        expected = sorted(f"jni/{abi}/{WEBRTC_NAME}" for abi in ABIS)
        assert sorted(n for n in z.namelist() if n.startswith("jni/") and n.endswith(".so")) == expected
        for abi in ABIS:
            item = z.getinfo(f"jni/{abi}/{WEBRTC_NAME}")
            assert 0 < item.file_size <= MAX
            rows[abi] = inspect(z.read(item), abi, 16384 if ABIS[abi][0] == 2 else 4096)
    return rows

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--directory", type=pathlib.Path)
    p.add_argument("--webrtc", type=pathlib.Path)
    p.add_argument("--apk", type=pathlib.Path)
    args = p.parse_args()
    assert args.directory or args.webrtc
    hashes = directory(args.directory) if args.directory else {}
    rtc = webrtc(args.webrtc) if args.webrtc else {}
    if args.apk:
        assert hashes and rtc, "Both staged native components required for the full APK check"
        with zipfile.ZipFile(args.apk) as z:
            expected = sorted(f"lib/{abi}/{name}" for abi in ABIS for name in (NAME,WEBRTC_NAME))
            assert sorted(n for n in z.namelist() if n.startswith("lib/") and not n.endswith("/")) == expected
            for abi in ABIS:
                for name,expected_hashes,align in ((NAME,hashes,16384),(WEBRTC_NAME,rtc,16384 if ABIS[abi][0] == 2 else 4096)):
                    info = z.getinfo(f"lib/{abi}/{name}")
                    assert 0 < info.file_size <= MAX
                    assert inspect(z.read(info), abi, align) == expected_hashes[abi], (abi, "APK changed staged native library")
    print("PASS reviewed Android ELF set and page alignment" + (", pinned WebRTC SDK" if rtc else "") + (", identical APK bytes" if args.apk else ""))

if __name__ == "__main__":
    main()
