#!/usr/bin/env python3
"""Verify the pinned brand assets and canonical public product identity."""
import hashlib
import json
import pathlib
import plistlib
import subprocess
import xml.etree.ElementTree as ET

root = pathlib.Path(__file__).resolve().parents[2]
def read(name):
    return (root / name).read_text(encoding="utf-8")
source = json.loads(read("assets/ex-brand/source.json"))
assert source["repository"] == "xzcode/ex-brand" and source["brand_version"] == "2.0" and source["revision"] == "2.6"
assert source["commit"] == "d952fdee947a3188ac4432f0fe52615eff665700"
assert source["current_asset_id"] == "ex-remote" and source["native_sha256"] == "4094cd1c2f912c622916068f338bd141655950ea052a59114573b856d606ca30"
assert len(source["files"]) >= 15
for name, record in source["files"].items():
    path = root / name
    assert path.is_file() and not path.is_symlink(), name
    assert hashlib.sha256(path.read_bytes()).hexdigest() == record["sha256"], name
for name in ["apps/desktop/public/ex-brand.png", "apps/web/public/ex-brand.png"]:
    assert source["files"][name]["sha256"] == source["native_sha256"], name
desktop = json.loads(read("apps/desktop/src-tauri/tauri.conf.json"))
assert desktop["productName"] == "EX Remote"
assert desktop["identifier"] == "com.xzcode.remoteex"  # existing user data
assert desktop["app"]["windows"][0]["title"] == "EX Remote"
# Explicit upgrade contract: stable local app, vault and login-launch identity.
assert '.app_name("Remote EX")' in read("apps/desktop/src-tauri/src/main.rs")
assert 'dir.join("trusted-devices.sqlite3")' in read("apps/desktop/src-tauri/src/trust.rs")
assert "app_local_data_dir()" in read("apps/desktop/src-tauri/src/trust.rs")
vault = read("crates/security/src/identity_store.rs")
assert 'join("Remote EX")' in vault and 'keyring::Entry::new("com.xzcode.remoteex", name)' in vault
assert 'with_vault(credential_name(slot)?' in vault and 'with_vault(password_credential_name(slot)?' in vault
assert '"device-signing-v1"' in vault and '"host-password-record-v1"' in vault
for key in ("remote-ex.language", "remote-ex.theme"):
    assert read("apps/desktop/src/App.vue").count('"' + key + '"') == 2
assert "applicationId 'com.remoteex.mobile'" in read("apps/mobile/android/app/build.gradle")
assert "PRODUCT_BUNDLE_IDENTIFIER = com.remoteex.mobile" in read("apps/mobile/ios/RemoteEX.xcodeproj/project.pbxproj")

manifest = ET.parse(root / "apps/mobile/android/app/src/main/AndroidManifest.xml").getroot()
assert manifest.find("application").attrib["{http://schemas.android.com/apk/res/android}label"] == "EX Remote"
android_ns = "{http://schemas.android.com/apk/res/android}"
assert {v.attrib[android_ns+"name"] for v in manifest.findall("uses-permission")} == {"android.permission.INTERNET"}
assert any(v.attrib.get(android_ns+"name")==".NativeIdentityActivity" and v.attrib.get(android_ns+"exported")=="false"
           for v in manifest.findall("application/activity"))
assert "minSdk 26" in read("apps/mobile/android/app/build.gradle")
assert any(v.attrib.get(android_ns+"name")==".NativeControllerActivity" and v.attrib.get(android_ns+"exported")=="false"
           for v in manifest.findall("application/activity"))

for name in ["apps/mobile/ios/Info.plist", "scripts/ci/macos-development-info.plist"]:
    with (root / name).open("rb") as stream:
        assert plistlib.load(stream)["CFBundleDisplayName"] == "EX Remote"
for name in ["apps/desktop/index.html", "apps/web/index.html", "apps/web/mobile.html", "apps/web/view.html", "apps/web/identity.html"]:
    html = read(name)
    assert "EX Remote" in html and "/ex-brand.png" in html, name
# The old repo slug must not remain in tracked text. Historical package
# names and stable protocol/storage identifiers are intentionally allowed.
old_slug = "xzcode/" + "remote-ex"
for name in subprocess.check_output(["git", "ls-files", "-z"], cwd=root).decode().split("\0"):
    if not name:
        continue
    try:
        assert old_slug not in read(name), name
    except UnicodeDecodeError:
        pass
assert 'EX-Remote-$TAG' in read(".github/workflows/preview-release.yml")
assert 'EX-Remote-dev-' in read("scripts/ci/package_evidence.py")
print(f"PASS EX Remote: {len(source['files'])} pinned brand exports, public names, repository links and stable desktop identity")
