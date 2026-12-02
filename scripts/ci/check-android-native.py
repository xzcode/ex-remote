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

def inspect(data, abi):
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
        assert align >= 16384 and align & (align - 1) == 0 and off % align == addr % align, (abi, "PT_LOAD alignment")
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

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--directory", required=True, type=pathlib.Path)
    p.add_argument("--apk", type=pathlib.Path)
    args = p.parse_args()
    hashes = directory(args.directory)
    if args.apk:
        with zipfile.ZipFile(args.apk) as z:
            expected = sorted(f"lib/{abi}/{NAME}" for abi in ABIS)
            assert sorted(n for n in z.namelist() if n.startswith("lib/") and not n.endswith("/")) == expected
            for abi in ABIS:
                info = z.getinfo(f"lib/{abi}/{NAME}")
                assert 0 < info.file_size <= MAX
                assert inspect(z.read(info), abi) == hashes[abi], (abi, "APK changed staged native library")
    print("PASS four exact Android ELF libraries, 16 KiB load alignment" + (", identical APK bytes" if args.apk else ""))

if __name__ == "__main__":
    main()
