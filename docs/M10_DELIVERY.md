# M10 product delivery and first-use readiness — first integrated batch (2026-11-30)

## Scope

| Work package | Current state |
|---|---|
| M10.1 First-use and local readiness | Implemented: home guidance, explicit platform capability/permission inspection and existing runtime diagnostics |
| M10.2 Offline release verification | Implemented: native read-only file selection, strict local build/checksum record validation, file hash and OS/architecture comparison; developer CLI |
| M10.3 Frontend packaging and documentation | Implemented: separated framework, application and locale bundles; updated install, release notes and roadmap |
| M10.4 Exact-candidate delivery review | Latest cross-platform CI pending; further release evidence review, signing/license and physical device acceptance remain separate |

M10 is preparation for an explicitly approved desktop preview, not production sign-off, a new remote permission or an instruction to deploy. The existing alpha.2 marker remains untouched.

## First-use workflow

The home workspace offers direct navigation to Local diagnostics (platform and media prerequisites), self-hosted server registration/identity review, and LAN connection preparation. Navigation does not start capture, permission prompts, registration or a session. The user explicitly runs Check platform to read native platform capabilities and ordinary screen permission status. Desktop-session type, sidecar presence, candidate view/input support, screen permission and (on Wayland) portal support are shown separately. A missing response is not a success; platform candidate does not mean real media/input or installed component integrity passed. The existing separate runtime check verifies component manifests and synthetic media prerequisites. Permission requests and capture still require their existing explicit actions.

## Offline package consistency check

In Preferences → Offline package verification, select an exact downloaded release package. Keep RELEASE_BUILD.json and SHA256SUMS.txt from the same official release in that package's folder. The native verifier reads only the selected regular package and those two fixed sibling records. It validates the bounded schema, exact version/commit syntax, exact six allowed desktop package names, per-platform native run reference, required seven (legacy alpha.2) or eight workflow references and exact checksum entries. It compares the build record hash to the checksum list, all six recorded package hashes to that list, then the selected file's size and SHA-256. The other five archives need not be present. A mismatch, unknown record, invalid bounds or filename, missing record, wrong scope, duplicate checksum, or link is rejected or explicitly reported. All file reads are bounded; no archive extraction, executable launch, installer, network request, remote state change, new permission or automatic update.

The result reports the recorded revision and workflow count, selected-file consistency and whether the file OS/CPU matches the running application. This is **local record consistency only**, not publisher identity, verification that referenced CI jobs really passed, proof that the other five files match, or installed-runtime compatibility. Independently obtain both records from the official release. The existing manual online verification against GitHub's asset metadata remains separate. A supported native file picker is required in the app; the developer CLI runs the same verifier before installation if a Rust source checkout is available:

    cargo run -p remote-ex-desktop-features --example verify-release -- /absolute/path/Remote-EX-v0.1.0-alpha.2-Linux-x64.deb

The command emits a bounded JSON report with no local path or credentials and exits nonzero for mismatch/invalid records. It can check another supported platform's file but does not claim that file is usable locally.

## Evidence

Final M9 source 1a00782 passed [workspace](https://github.com/xzcode/remote-ex/actions/runs/46364597542), [Linux X11](https://github.com/xzcode/remote-ex/actions/runs/46364597515), [desktop](https://github.com/xzcode/remote-ex/actions/runs/46364597492) and [Windows/macOS native packages](https://github.com/xzcode/remote-ex/actions/runs/46364597489).

M10 local: 36/36 desktop-features library tests and 18/18 actual Linux desktop tests passed, including the new offline record roundtrip, schema/size/conflict/tamper and platform-mismatch tests. Real published alpha.2 assets were independently downloaded to a disposable directory: RELEASE_BUILD.json (2035 bytes), SHA256SUMS.txt (735 bytes), Linux DEB (25,822,306 bytes). Their actual SHA-256 values matched the official GitHub release metadata. The new Rust example verified the real DEB against the two actual records, reporting seven workflow references, matching local OS/architecture and publisher_authenticated=false. No package was installed or executed; the temporary downloads were removed. Existing release assets unchanged.

Actual Vue/TypeScript production build and Chromium workspace regression passed, including first-use navigation, visible readiness/verification sections and disabled native-only controls in the ordinary browser. Eight language dictionaries contain all 571 current keys. Catalog/transfer projection and release-note preflight passed. Frontend Vite output is split into application (~149 kB), framework (~88 kB) and locales (~273 kB), minified; the previous monolithic ~510 kB warning is gone. These are build sizes, not a measured startup speed or reduction in total assets. No external CDN or new dependency.

Latest M10 cross-platform native/desktop/core/packaging runs remain pending. Platform native file picker UI, physical capture/input and mobile supported-runtime acceptance remain open. The current publisher's eight same-commit gates and explicit marker authorization still apply; neither signing nor third-party review is established.
