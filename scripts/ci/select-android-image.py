#!/usr/bin/env python3
"""Select an exact, reviewed SDK image from sdkmanager --list output.

Only reviewed Google APIs phone candidates are accepted. Native-only old OS
lanes also allow x86 where that is the available image. Image existence is
not WebView compatibility; supported mode still requires full runtime proof.
"""
import sys

LEGACY = "system-images;android-36;google_apis;x86_64"
# Prefer the mature 36.1 ordinary-page-size image for the supported lane.
# Both 37.0 normal and 37.2 16 KB have shown framework failures; keep
# them behind other reviewed candidates. The WebView capability gate
# determines actual support, not the Android API label.
KNOWN_UNSTABLE = "system-images;android-37.2;google_apis_ps16k;x86_64"
MODERN = tuple(
    f"system-images;android-{version};{variant};x86_64"
    for variant in ("google_apis", "google_apis_ps16k")
    for version in ("37.2", "37.1", "37.0", "37", "36.1")
)
PREFERRED = "system-images;android-36.1;google_apis;x86_64"
UNSTABLE_37 = "system-images;android-37.0;google_apis;x86_64"
MODERN = (PREFERRED,) + tuple(p for p in MODERN if p not in (PREFERRED, UNSTABLE_37, KNOWN_UNSTABLE)) + (UNSTABLE_37, KNOWN_UNSTABLE)

OLD_APIS = ("26", "27", "28", "29", "30")

def select(mode, listing, api=None):
    if mode not in ("legacy", "supported", "native", "native32") or len(listing) > 2_000_000:
        raise ValueError("Invalid image selection input")
    if (mode == "native" and api not in OLD_APIS) or (mode == "native32" and api != "26") or (mode not in ("native", "native32") and api is not None):
        raise ValueError("Invalid native OS lane")
    # SDK Manager prints fixed package identifiers before a pipe. Do not
    # execute or install values from arbitrary catalog descriptions.
    paths = {line.split("|", 1)[0].strip() for line in listing.splitlines() if "|" in line}
    if mode in ("native", "native32"):
        candidates = tuple(f"system-images;android-{api};google_apis;{arch}" for arch in (("x86",) if mode == "native32" else ("x86_64", "x86")))
    else:
        candidates = (LEGACY,) if mode == "legacy" else MODERN
    for path in candidates:
        if path in paths:
            return path
    raise ValueError("No reviewed "+mode+" Google APIs x86_64 system image is present in the SDK catalog")

def self_test():
    assert select("legacy", LEGACY+" | 7 | image") == LEGACY
    assert select("supported", MODERN[-2]+" | 4 | image\n"+MODERN[0]+" | 1 | image") == MODERN[0]
    assert select("supported", MODERN[-2]+" | 4 | image") == MODERN[-2]
    assert select("supported", MODERN[1]+" | 4 | image\n"+MODERN[0]+" | 4 | image") == MODERN[0]
    assert select("supported", MODERN[1]+" | 4 | image") == MODERN[1]
    normal = "system-images;android-36.1;google_apis;x86_64"
    assert select("supported", KNOWN_UNSTABLE+" | 7 | image\n"+normal+" | 4 | image") == normal
    assert select("supported", UNSTABLE_37+" | 1 | image\n"+normal+" | 1 | image") == PREFERRED
    assert select("supported", KNOWN_UNSTABLE+" | 7 | image") == KNOWN_UNSTABLE
    for bad in (LEGACY+" | 7 | image", MODERN[0]+"-fake | 1 | image",
                "system-images;android-37.2;google_apis;arm64-v8a | 1 | image",
                "description | "+MODERN[0], ""):
        try:
            select("supported", bad)
        except ValueError:
            pass
        else:
            raise AssertionError("Unexpected image selected")
    for api in OLD_APIS:
        x86 = f"system-images;android-{api};google_apis;x86"
        x64 = x86 + "_64"
        assert select("native", x86+" | 1 | image", api) == x86
        assert select("native", x86+" | 1 | image\n"+x64+" | 1 | image", api) == x64
        for bad in (LEGACY+" | 1 | image", x64+"-fake | 1 | image"):
            try:
                select("native", bad, api)
            except ValueError:
                pass
            else:
                raise AssertionError("Wrong OS/ABI selected")
    old32 = "system-images;android-26;google_apis;x86"
    assert select("native32", old32+" | 1 | image", "26") == old32
    try:
        select("native32", old32+"_64 | 1 | image", "26")
    except ValueError:
        pass
    else:
        raise AssertionError("64-bit image accepted for 32-bit lane")
    print("PASS SDK catalog selection: exact old OS/ABI lanes and modern candidates; no downgrade")

if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    elif len(sys.argv) in (2, 3):
        try:
            print(select(sys.argv[1], sys.stdin.read(2_000_001), sys.argv[2] if len(sys.argv) == 3 else None))
        except ValueError as error:
            print(str(error), file=sys.stderr)
            sys.exit(1)
    else:
        sys.exit("Usage: select-android-image.py legacy|supported|native|native32 [26|27|28|29|30] (sdkmanager listing on stdin)")
