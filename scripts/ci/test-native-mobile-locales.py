#!/usr/bin/env python3
"""Validate fixed native string coverage and Xcode resource registration."""
import json
import re
import xml.etree.ElementTree as ET
from pathlib import Path

root = Path(__file__).resolve().parents[2]
android = root / "apps/mobile/android/app/src/main"
ios = root / "apps/mobile/ios"
langs = ("en", "zh-Hans", "de", "fr", "es", "pt", "ja", "ko")
java = "\n".join((android / "java/com/remoteex/mobile" / name).read_text(encoding="utf-8") for name in ("MainActivity.java", "NativeIdentityActivity.java", "NativeControllerActivity.java"))
android_keys = set(re.findall(r"(?<!android\.)R\.string\.(\w+)", java))
assert android_keys == {"configuration_unavailable", "renderer_stopped", "retry_controller", "webview_unavailable", "load_failed",
    "native_identity_entry", "native_identity_title", "native_identity_notice", "native_identity_checking", "native_identity_empty",
    "native_identity_ready", "native_identity_unavailable", "native_identity_error", "native_identity_create", "native_identity_delete",
    "native_identity_create_confirm", "native_identity_delete_confirm", "native_identity_refresh", "native_identity_back",
    "native_identity_device_id", "native_identity_public_key",
    "native_controller_entry", "native_controller_notice", "native_controller_endpoint", "native_controller_server", "native_controller_host", "native_controller_stun", "native_controller_turn", "native_controller_relay", "native_controller_control", "native_controller_view", "native_controller_connect", "native_controller_review", "native_controller_idle", "native_controller_invalid", "native_controller_connecting", "native_controller_failed", "native_controller_disconnected", "native_controller_confirmed", "native_controller_connected", "native_controller_readonly", "native_controller_stop", "native_controller_enable", "native_controller_disable", "native_controller_next", "native_controller_keyboard", "native_controller_right", "native_controller_up", "native_controller_down", "native_key_tab", "native_key_space", "native_key_backspace", "native_key_enter", "native_key_escape", "native_web_entry", "native_controller_wait_video", "native_controller_ca", "native_controller_public_ca", "native_controller_private_ca", "native_password_mode", "native_password_code", "native_password_secret", "native_password_review", "native_custom_server", "native_official_trust"}
swift = (ios / "RemoteEX.swift").read_text(encoding="utf-8")
ios_keys = set(re.findall(r'NSLocalizedString\("(\w+)"', swift))
assert len(ios_keys) == 11
project = (ios / "RemoteEX.xcodeproj/project.pbxproj").read_text(encoding="utf-8")
ids = re.findall(r"^\s*([A-F0-9]{24}) = \{", project, re.M)
assert len(ids) == len(set(ids))
assert "PBXVariantGroup" in project and "name = Localizable.strings" in project
for lang in langs:
    qualifier = "values" if lang == "en" else "values-b+zh+Hans" if lang == "zh-Hans" else "values-" + lang
    strings = ET.parse(android / "res" / qualifier / "strings.xml").getroot()
    assert len(strings) == len(android_keys) and {x.attrib["name"] for x in strings} == android_keys
    assert all(x.text and x.text.strip() for x in strings)
    path = f"{lang}.lproj/Localizable.strings"
    lines = (ios / path).read_text(encoding="utf-8").splitlines()
    pairs = [re.fullmatch(r'("[^"\n]+") = ("(?:[^"\\]|\\.)*");', line) for line in lines]
    assert all(pairs), path
    values = {json.loads(p[1]): json.loads(p[2]) for p in pairs}
    assert len(lines) == len(ios_keys) and set(values) == ios_keys, path
    assert all(values.values()) and values["reviewed_controller"].count("%@") == 1, path
    assert all("%" not in v for k, v in values.items() if k != "reviewed_controller"), path
    assert path in project, path
print("PASS native locales: 8 Android / 8 iOS; keys, placeholders, Xcode resource links")
