#!/usr/bin/env python3
"""Pick one available, shutdown iPhone on a reviewed installed iOS runtime."""
import json
import re
import sys

# Prefer mature iOS 18.x for the offline UIKit smoke. The separate WebKit
# workflow tests current browser capabilities; this is not a WKWebView media
# compatibility claim. Keep reviewed newer runtimes as explicit alternatives.
RUNTIMES = ("18-6", "18-5", "26-2", "26-1", "26-0", "26-4", "26-5")
PREFIX = "com.apple.CoreSimulator.SimRuntime.iOS-"
UUID = re.compile(r"[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}")

def select(data):
    devices = data.get("devices")
    if not isinstance(devices, dict):
        raise ValueError("Missing simulator device catalog")
    for version in RUNTIMES:
        candidates = devices.get(PREFIX + version, [])
        if not isinstance(candidates, list):
            continue
        eligible = [
            item for item in candidates
            if isinstance(item, dict) and item.get("isAvailable") is True
            and isinstance(item.get("name"), str)
            and item["name"].startswith("iPhone")
            and item.get("state") == "Shutdown"
            and isinstance(item.get("udid"), str) and UUID.fullmatch(item["udid"])
        ]
        if eligible:
            # Prefer standard-size phones, then stable name/ID ordering.
            item = min(eligible, key=lambda v: ("Pro" in v["name"] or "Plus" in v["name"], v["name"], v["udid"]))
            return item["udid"], version, item["name"]
    raise ValueError("No reviewed available shutdown iPhone simulator")

def self_test():
    a = "11111111-1111-1111-1111-111111111111"
    b = "22222222-2222-2222-2222-222222222222"
    def phone(uid, name="iPhone 16", state="Shutdown", available=True):
        return {"udid": uid, "name": name, "state": state, "isAvailable": available}
    assert select({"devices": {PREFIX+"26-2": [phone(b)], PREFIX+"18-6": [phone(a)]}})[0] == a
    assert select({"devices": {PREFIX+"18-6": [phone(b, "iPhone 16 Pro"), phone(a)]}})[0] == a
    assert select({"devices": {PREFIX+"18-6": [phone(a, state="Booted")], PREFIX+"26-2": [phone(b)]}})[0] == b
    for catalog in ({}, {"devices": {PREFIX+"18-6": [phone("invalid"), phone(a, "iPad")]}},
                    {"devices": {PREFIX+"18-6": [phone(a, available=False)]}},
                    {"devices": {PREFIX+"27-0": [phone(a)]}}):
        try:
            select(catalog)
        except ValueError:
            pass
        else:
            raise AssertionError("Accepted unreviewed or invalid device")
    print("PASS iOS simulator selection: reviewed runtime, available shutdown iPhone, valid UUID")

if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    elif len(sys.argv) == 1:
        try:
            raw = sys.stdin.read(2_000_001)
            if len(raw) > 2_000_000:
                raise ValueError("Oversized device catalog")
            device, version, name = select(json.loads(raw))
            print("REMOTE EX IOS DEVICE: iOS " + version.replace("-", ".") + " / " + name[:80], file=sys.stderr)
            print(device)
        except (ValueError, TypeError, AttributeError) as e:
            print(str(e), file=sys.stderr)
            sys.exit(1)
    else:
        sys.exit("Usage: select-ios-device.py [--self-test]")
