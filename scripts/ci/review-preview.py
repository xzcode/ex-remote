#!/usr/bin/env python3
"""Read-only public GitHub review of the exact desktop preview candidate.

No token, shell, artifact download, tag/release creation or deployment.
This is an operator report, never a replacement for the publisher gate.
"""
import argparse
import base64
import json
import re
import urllib.error
import urllib.parse
import urllib.request

ROOT = "https://api.github.com/repos/xzcode/remote-ex"
WORKFLOWS = (
    "core-ci.yml", "desktop-ci.yml", "input-ci.yml", "media-engine-ci.yml",
    "development-build.yml", "linux-x11-ci.yml", "container-ci.yml", "workspace-ui-ci.yml",
)
TAG = re.compile(r"v[0-9]+\.[0-9]+\.[0-9]+-alpha\.[0-9]+")
SHA = re.compile(r"[0-9a-f]{40}")
MAX_BODY = 4 * 1024 * 1024

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None

def get(path, missing=False):
    # All paths are built below from fixed repo strings and validated SHA/tag.
    req = urllib.request.Request(ROOT + path, headers={
        "Accept": "application/vnd.github+json",
        "User-Agent": "Remote-EX-read-only-candidate-review",
        "X-GitHub-Api-Version": "2022-11-28",
    })
    try:
        with urllib.request.build_opener(NoRedirect()).open(req, timeout=10) as response:
            raw = response.read(MAX_BODY + 1)
    except urllib.error.HTTPError as e:
        if missing and e.code == 404:
            return None
        raise RuntimeError(f"GitHub review unavailable (HTTP {e.code})") from None
    if len(raw) > MAX_BODY:
        raise RuntimeError("GitHub response exceeds review limit")
    return json.loads(raw)

def content(path, sha, missing=False):
    row = get("/contents/" + path + "?ref=" + sha, missing=missing)
    if row is None:
        return None
    if row.get("type") != "file" or row.get("encoding") != "base64" or not 0 < row.get("size", 0) <= 16384:
        raise ValueError("Invalid candidate source document")
    raw = base64.b64decode(row["content"], validate=False)
    if len(raw) != row["size"]:
        raise ValueError("Candidate source document size mismatch")
    return raw.decode("utf-8")

def exact_run(rows, sha):
    matching = [
        r for r in rows
        if r.get("head_sha") == sha and r.get("head_branch") == "master"
        and r.get("event") == "push" and type(r.get("id")) is int and r["id"] > 0
    ]
    if not matching:
        return {"status": "missing", "run_id": None}
    row = max(matching, key=lambda r: r["id"])
    status = row.get("status")
    if status == "completed":
        status = "passed" if row.get("conclusion") == "success" else "not_passed"
    elif status not in {"queued", "in_progress", "pending", "waiting", "requested"}:
        status = "unknown"
    return {"status": status, "run_id": row["id"]}

def review(sha, tag):
    master = get("/git/ref/heads/master")["object"]["sha"]
    commit = get("/commits/" + sha)
    if commit["sha"] != sha:
        raise ValueError("Commit identity mismatch")
    marker_text = content(".github/preview-release.json", sha, missing=True)
    marker = json.loads(marker_text) if marker_text else {}
    changed = any(f.get("filename") == ".github/preview-release.json" for f in commit.get("files", []))
    intent = (
        marker.get("tag") == tag and marker.get("prerelease") is True
        and type(marker.get("attempt")) is int and marker["attempt"] > 0 and changed
    )
    notes = content(".github/release-notes/" + tag + ".md", sha, missing=True)
    notes_ok = bool(notes and notes.splitlines()[0] == "# Remote EX " + tag
                    and "desktop-only" in notes and "Known limits" in notes)
    release = get("/releases/tags/" + tag, missing=True)
    runs = {}
    query = urllib.parse.urlencode({"head_sha": sha, "branch": "master", "event": "push", "per_page": 10})
    for workflow in WORKFLOWS:
        rows = get("/actions/workflows/" + workflow + "/runs?" + query)["workflow_runs"]
        runs[workflow] = exact_run(rows, sha)
    return {
        "schema": 1, "commit": sha, "tag": tag, "current_master": master == sha,
        "explicit_marker_on_commit": intent, "notes_present": notes_ok,
        "release_already_exists": release is not None, "workflow_runs": runs,
        "metadata_gate_ready": master == sha and intent and notes_ok and release is None
            and all(r["status"] == "passed" for r in runs.values()),
        "artifact_verification": "not_performed", "physical_device_acceptance": "not_assessed",
        "publisher_signing": "not_assessed", "license_review": "not_assessed",
        "publication_performed": False,
    }

def self_test():
    sha = "a" * 40
    base = {"head_sha": sha, "head_branch": "master", "event": "push",
            "id": 10, "status": "completed", "conclusion": "success"}
    assert exact_run([], sha)["status"] == "missing"
    assert exact_run([base], sha) == {"status": "passed", "run_id": 10}
    assert exact_run([base, {**base, "id": 11, "conclusion": "failure"}], sha)["status"] == "not_passed"
    assert exact_run([base, {**base, "id": 11, "status": "in_progress"}], sha)["status"] == "in_progress"
    assert exact_run([{**base, "head_sha": "b"*40}, {**base, "event": "pull_request"}], sha)["status"] == "missing"
    print("PASS exact-commit candidate run selection (not a live CI or publication check)")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit")
    parser.add_argument("--tag")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return
    if not args.commit or not SHA.fullmatch(args.commit) or not args.tag or not TAG.fullmatch(args.tag):
        parser.error("Use an exact 40-character commit and alpha preview tag")
    try:
        report = review(args.commit, args.tag)
    except (ValueError, RuntimeError, OSError, KeyError, TypeError) as e:
        parser.exit(2, f"Candidate review incomplete: {e}\n")
    print(json.dumps(report, indent=2))
    # A report is a successful inspection even when publication is blocked.

if __name__ == "__main__":
    main()
