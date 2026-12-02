#!/usr/bin/env python3
"""Read-only local preview-note and explicit desktop gate preflight."""
import json
import re
from pathlib import Path

root = Path(__file__).resolve().parents[2]
notes = root / ".github/release-notes"
marker = json.loads((root / ".github/preview-release.json").read_text(encoding="utf-8"))
tag_pattern = re.compile(r"v[0-9]+\.[0-9]+\.[0-9]+-alpha\.[0-9]+")
assert marker["prerelease"] is True and tag_pattern.fullmatch(marker["tag"])
assert type(marker["attempt"]) is int and marker["attempt"] > 0
files = list(notes.glob("*.md"))
assert files, "No versioned release notes"
for path in files:
    assert not path.is_symlink() and tag_pattern.fullmatch(path.stem), path
    raw = path.read_bytes()
    assert 0 < len(raw) <= 16384 and b"\0" not in raw, path
    text = raw.decode("utf-8")
    assert text.splitlines()[0] == "# EX Remote " + path.stem, path
    assert "Known limits" in text and "desktop-only" in text, path

# alpha.1 and alpha.2 were published before versioned notes existed.
# A new explicit preview must have exact tag-scoped notes in the same tree.
if marker["tag"] not in {"v0.1.0-alpha.1", "v0.1.0-alpha.2"}:
    assert (notes / (marker["tag"] + ".md")).is_file(), "Requested tag has no release notes"
workflows = ("core-ci.yml", "desktop-ci.yml", "input-ci.yml", "media-engine-ci.yml",
             "development-build.yml", "linux-x11-ci.yml", "container-ci.yml", "workspace-ui-ci.yml")
for name in workflows:
    text = (root / ".github/workflows" / name).read_text(encoding="utf-8")
    assert ".github/preview-release.json" in text, name
publisher = (root / ".github/workflows/preview-release.yml").read_text(encoding="utf-8")
assert "for workflow in " + " ".join(workflows) + "; do" in publisher
assert "Product workspace visual acceptance" in publisher
assert "candidate-notes.md" in publisher and "distribution_scope" in publisher
print("PASS explicit preview notes, eight desktop release triggers and desktop-only scope; no publication")
