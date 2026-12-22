#!/usr/bin/env python3
"""Select an exact, reviewed SDK image from sdkmanager --list output.

Only reviewed Google APIs phone candidates are accepted. Native-only old OS
lanes also allow x86 where that is the available image. Image existence is
not WebView compatibility; supported mode still requires full runtime proof.
"""
import sys
from pathlib import Path

LEGACY = "system-images;android-36;google_apis;x86_64"
# The 36.1 image ships WebView 134, which fails the required Ed25519 probe.
# Prefer the ordinary-page-size 37.0 image observed with WebView 145 in
# run 46152248203. Its earlier framework failure used old command-line tools;
# runtime now verifies the generated AVD target before boot. Ed25519 shipped
# in WebView 137: https://chromestatus.com/feature/4913922408710144
# Every selected image must still pass the actual WebView capability gate.
PREFERRED = "system-images;android-37.0;google_apis;x86_64"
KNOWN_UNSTABLE = "system-images;android-37.2;google_apis_ps16k;x86_64"
MODERN = tuple(
    f"system-images;android-{version};{variant};x86_64"
    for variant in ("google_apis", "google_apis_ps16k")
    for version in ("37.2", "37.1", "37.0", "37")
)
MODERN = (PREFERRED,) + tuple(p for p in MODERN if p not in (PREFERRED, KNOWN_UNSTABLE)) + (KNOWN_UNSTABLE,)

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

def verify_avd(image, metadata, config):
    """Reject an AVD whose created target/ABI differs from the selected image.

    Command-line tools before 20.0 wrote android-0 for Major.Minor images.
    That metadata affects graphics negotiation even if Android reports booted.
    This check only reads the generated files; it never repairs their contents.
    """
    def properties(text):
        result = {}
        for line in text.splitlines():
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            key, separator, value = line.partition("=")
            key, value = key.strip(), value.strip()
            if not separator or not key or key in result:
                raise ValueError("Invalid or duplicate AVD property")
            result[key] = value
        return result

    parts = image.split(";")
    if len(parts) != 4 or parts[0] != "system-images":
        raise ValueError("Invalid selected system image")
    _, target, tag, abi = parts
    created, hardware = properties(metadata), properties(config)
    if created.get("target") != target:
        raise ValueError(f"AVD target {created.get('target')!r} differs from {target}; recreate with current command-line tools")
    if hardware.get("abi.type") != abi or hardware.get("tag.id") != tag:
        raise ValueError("AVD ABI or image tag differs from the selected system image")
    expected_path = "/".join(parts)
    if hardware.get("image.sysdir.1", "").replace("\\", "/").rstrip("/") != expected_path:
        raise ValueError("AVD image directory differs from the selected system image")
    return f"PASS AVD metadata: target={target} abi={abi} tag={tag}"

def self_test():
    assert select("legacy", LEGACY+" | 7 | image") == LEGACY
    assert select("supported", MODERN[-2]+" | 4 | image\n"+MODERN[0]+" | 1 | image") == MODERN[0]
    assert select("supported", MODERN[-2]+" | 4 | image") == MODERN[-2]
    assert select("supported", MODERN[1]+" | 4 | image\n"+MODERN[0]+" | 4 | image") == MODERN[0]
    assert select("supported", MODERN[1]+" | 4 | image") == MODERN[1]
    old_webview = "system-images;android-36.1;google_apis;x86_64"
    assert select("supported", KNOWN_UNSTABLE+" | 7 | image\n"+PREFERRED+" | 4 | image") == PREFERRED
    assert select("supported", old_webview+" | 1 | image\n"+PREFERRED+" | 1 | image") == PREFERRED
    assert select("supported", KNOWN_UNSTABLE+" | 7 | image") == KNOWN_UNSTABLE
    for bad in (LEGACY+" | 7 | image", old_webview+" | 1 | image",
                old_webview.replace("google_apis;", "google_apis_ps16k;")+" | 1 | image",
                MODERN[0]+"-fake | 1 | image",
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
    # Regression for the observed framework crash: creating the right package
    # must not silently record android-0 (or lose its minor version).
    for image in (PREFERRED, KNOWN_UNSTABLE, LEGACY, old32):
        _, target, tag, abi = image.split(";")
        metadata = f"avd.ini.encoding=UTF-8\ntarget={target}\n"
        config = f"abi.type={abi}\ntag.id={tag}\nimage.sysdir.1={image.replace(';', '/')}/\n"
        assert verify_avd(image, metadata, config).startswith("PASS AVD metadata:")
        for bad_metadata, bad_config in (
            (metadata.replace(target, "android-0"), config),
            (metadata + "target=android-0\n", config),
            (metadata, config.replace(f"abi.type={abi}", "abi.type=arm64-v8a")),
            (metadata, config.replace(f"tag.id={tag}", "tag.id=default")),
            (metadata, config.replace("image.sysdir.1=system-images/", "image.sysdir.1=other/")),
        ):
            try:
                verify_avd(image, bad_metadata, bad_config)
            except ValueError:
                pass
            else:
                raise AssertionError("Mismatched AVD metadata accepted")
    print("PASS SDK catalog selection: exact old OS/ABI lanes and modern candidates; no downgrade")
    print("PASS generated AVD metadata: reject android-0, duplicate targets and mismatched ABI/image")

if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    elif len(sys.argv) == 5 and sys.argv[1] == "--verify-avd":
        try:
            print(verify_avd(sys.argv[2], Path(sys.argv[3]).read_text(), Path(sys.argv[4]).read_text()))
        except (OSError, ValueError) as error:
            sys.exit(str(error))
    elif len(sys.argv) in (2, 3):
        try:
            print(select(sys.argv[1], sys.stdin.read(2_000_001), sys.argv[2] if len(sys.argv) == 3 else None))
        except ValueError as error:
            print(str(error), file=sys.stderr)
            sys.exit(1)
    else:
        sys.exit("Usage: select-android-image.py legacy|supported|native|native32 [26|27|28|29|30] (sdkmanager listing on stdin)")
