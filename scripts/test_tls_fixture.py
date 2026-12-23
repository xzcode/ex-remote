#!/usr/bin/env python3
"""Generate and validate ephemeral loopback TLS fixtures; never use production keys."""
import os
from pathlib import Path
import subprocess
import tempfile


def openssl(*args):
    # CI can explicitly select its trusted OpenSSL 3 installation (macOS).
    # This script is a local test tool, never called with peer-supplied data.
    tool = os.environ.get("REMOTE_EX_TEST_OPENSSL", "openssl")
    return subprocess.run(
        [tool, *map(str, args)], check=True, stdout=subprocess.PIPE,
        stderr=subprocess.PIPE, timeout=30,
    ).stdout


def verify_fixture(cert, key):
    cert = Path(cert)
    key = Path(key)
    if not key.read_bytes().startswith(b"-----BEGIN PRIVATE KEY-----"):
        raise ValueError("Loopback fixture key must be unencrypted PKCS#8 PEM")
    public_cert = openssl("x509", "-in", cert, "-pubkey", "-noout").strip()
    public_key = openssl("pkey", "-in", key, "-pubout").strip()
    if not public_cert or public_cert != public_key:
        raise ValueError("Loopback fixture certificate and key do not match")
    openssl("verify", "-CAfile", cert, "-purpose", "sslserver",
            "-verify_hostname", "localhost", cert)


def make_fixture(directory):
    root = Path(directory)
    raw = root / "generated-key.pem"
    cert = root / "cert.pem"
    key = root / "key.pem"
    if any(p.exists() or p.is_symlink() for p in (raw, key, cert)):
        raise ValueError("Use a new private temporary fixture directory")
    try:
        # Explicit P-256, named parameters, and PKCS#8. Do not depend on
        # req -newkey's implementation-specific private key serialization.
        openssl("genpkey", "-algorithm", "EC", "-pkeyopt",
                "ec_paramgen_curve:prime256v1", "-pkeyopt",
                "ec_param_enc:named_curve", "-out", raw)
        openssl("pkcs8", "-topk8", "-nocrypt", "-in", raw, "-out", key)
        if os.name != "nt":
            key.chmod(0o600)
        openssl("req", "-new", "-x509", "-key", key, "-sha256",
                "-days", "1", "-subj", "/CN=localhost",
                "-addext", "subjectAltName=DNS:localhost",
                "-addext", "basicConstraints=critical,CA:FALSE",
                "-addext", "extendedKeyUsage=serverAuth",
                "-addext", "keyUsage=critical,digitalSignature",
                "-out", cert)
        verify_fixture(cert, key)
        return str(cert), str(key)
    finally:
        raw.unlink(missing_ok=True)


def self_test():
    with tempfile.TemporaryDirectory() as first, tempfile.TemporaryDirectory() as second:
        cert, key = make_fixture(first)
        other_cert, other_key = make_fixture(second)
        assert not (Path(first) / "generated-key.pem").exists()
        verify_fixture(cert, key)
        verify_fixture(other_cert, other_key)
        try:
            verify_fixture(cert, other_key)
        except ValueError as error:
            assert "do not match" in str(error)
        else:
            raise AssertionError("Accepted a different private key")
        try:
            openssl("verify", "-CAfile", cert, "-purpose", "sslserver",
                    "-verify_hostname", "wrong.invalid", cert)
        except subprocess.CalledProcessError:
            pass
        else:
            raise AssertionError("Accepted a different TLS hostname")
        try:
            make_fixture(first)
        except ValueError:
            pass
        else:
            raise AssertionError("Overwrote existing fixture")
    print("PASS P-256/PKCS#8 loopback TLS fixture, key matching, hostname and non-overwrite")


if __name__ == "__main__":
    self_test()
