#!/usr/bin/env python3
"""Exercise SDK cache and failure recovery without making any network requests."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "build/android-webrtc/webrtc.aar"
PRIMARY = "https://repo.maven.apache.org/maven2/"
SECONDARY = "https://repo1.maven.org/maven2/"

FAKE_CURL = r'''#!/usr/bin/env python3
import os
from pathlib import Path
import shutil
import sys

args = sys.argv[1:]
url, = [x for x in args if x.startswith("https://")]
target = Path(args[args.index("-o") + 1])
with Path(os.environ["REX_TEST_CURL_LOG"]).open("a", encoding="utf-8") as log:
    log.write(url + "\n")
assert args[args.index("--retry") + 1] == "3"
assert args[args.index("--proto") + 1] == "=https"
assert args[args.index("--proto-redir") + 1] == "=https"
mode = os.environ["REX_TEST_CURL_MODE"]
if mode == "fallback" and url.startswith("https://repo1.maven.org/maven2/"):
    shutil.copyfile(os.environ["REX_TEST_AAR"], target)
    raise SystemExit(0)
target.write_bytes(b"interrupted or corrupt response")
raise SystemExit(0 if mode == "corrupt" else 22)
'''


def main():
    # The already downloaded AAR is an immutable test input. Recheck it with
    # the real verifier; the mock transports only these exact bytes or errors.
    subprocess.run(["python3", ROOT / "scripts/ci/check-android-native.py",
                    "--webrtc", SOURCE], check=True, timeout=30)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        scripts = root / "scripts/ci"
        scripts.mkdir(parents=True)
        for name in ("stage-android-webrtc.sh", "check-android-native.py"):
            shutil.copyfile(ROOT / "scripts/ci" / name, scripts / name)
        bin_dir = root / "bin"
        bin_dir.mkdir()
        curl = bin_dir / "curl"
        curl.write_text(FAKE_CURL, encoding="utf-8")
        curl.chmod(0o700)
        log = root / "curl.log"
        target = root / "build/android-webrtc/webrtc.aar"
        target.parent.mkdir(parents=True)

        def run(mode, ok, endpoints):
            log.write_text("", encoding="utf-8")
            env = dict(os.environ, PATH=str(bin_dir) + os.pathsep + os.environ["PATH"],
                       REX_TEST_AAR=str(SOURCE), REX_TEST_CURL_LOG=str(log),
                       REX_TEST_CURL_MODE=mode)
            result = subprocess.run(["bash", scripts / "stage-android-webrtc.sh"],
                                    cwd=root, env=env, capture_output=True, timeout=45)
            if (result.returncode == 0) != ok:
                raise AssertionError(result.stdout.decode() + result.stderr.decode())
            urls = log.read_text(encoding="utf-8").splitlines()
            assert len(urls) == len(endpoints)
            assert all(url.startswith(base) for url, base in zip(urls, endpoints))
            assert not list(target.parent.glob(".download.*")), "Partial SDK leaked"

        # Failed primary (e.g. HTTP 429) then exact verified alternate.
        run("fallback", True, [PRIMARY, SECONDARY])
        assert target.is_file()
        # Cache hit never reaches a download endpoint.
        run("unavailable", True, [])
        # Invalid regular generated cache is discarded and verified again.
        target.write_bytes(b"corrupt cached SDK")
        run("fallback", True, [PRIMARY, SECONDARY])
        target.unlink()
        # Successful HTTP with wrong bytes is a hard integrity failure.
        run("corrupt", False, [PRIMARY])
        assert not target.exists()
        # All endpoints unavailable: do not stage a partial SDK.
        run("unavailable", False, [PRIMARY, SECONDARY])
        assert not target.exists()
        # Never follow or replace a symlink at the staging destination.
        target.symlink_to(SOURCE)
        run("fallback", False, [])
        assert target.is_symlink() and target.resolve() == SOURCE.resolve()
    print("PASS pinned WebRTC fallback, verified cache, corrupt payload and partial cleanup")


if __name__ == "__main__":
    main()
