# M12 — EX Remote release delivery and user acceptance (2026-12-02)

## Scope

| Work package | Status |
|---|---|
| M12.1 Official asset discovery and download UX | Implemented: fixed repository links for compatible packages and two evidence files, explicit browser action |
| M12.2 Official three-file integrity verification | Implemented: official metadata, versioned records and selected package bound together |
| M12.3 Upgrade guidance and cache safety | Implemented: 15-minute metadata lifetime, serialized release actions, failure clears old metadata, idle recheck after file chooser, manual upgrade instructions |
| M12.4 Release candidate acceptance | Latest cross-platform CI and authorized exact-marker publication remain open; physical upgrades, signatures, licenses and supported mobile runtime separate |

M12 first integrated batch is desktop delivery readiness, not a new permission or an automatic update service. No release marker, existing tag or asset changed.

## User workflow and boundaries

Preferences → Version and updates explicitly queries the canonical official release API. It lists only exact uploaded compatible packages and the fixed bounded SHA256SUMS.txt/RELEASE_BUILD.json records when present. Legacy alpha.1/alpha.2 package prefixes and new EX-Remote prefix rules remain unchanged. Duplicate asset names, including duplicates in other upload states, are refused; unknown URLs, filenames, sizes and evidence are not exposed. Download in browser constructs an exact canonical GitHub URL after validating the requested tag/name against a fresh cached candidate. It never passes remote-supplied download URLs to an opener. No background polling, executable download in the app, extraction or execution.

A native release-operation guard serializes refresh/download/verification and refuses active local/routed sessions or registration. Refresh clears previous metadata before making a request, even on failure; the cached candidate expires at 15 minutes. Selected file and session state are rechecked after the native chooser. Individual checks can cover official evidence files too.

Three-file verification is available for a supported alpha candidate when the selected package and both record files have official digests. The Rust verifier checks both local record hashes/sizes against the official API candidate, validates the strict release schema and checksum set, matches the chosen file's recorded tag/name/size/hash to that candidate, then hashes the selected package. No other archive is read. A forged but internally consistent local record pair does not pass official three-file verification. The offline-only checker remains explicitly local consistency (official_records_matched=false). A successful three-file result means the chosen files matched the fetched repository metadata, never publisher authentication, successful CI, verification of all six actual packages, or platform installation acceptance. Results are transient and scoped to the selected files.

## M11 observed evidence

- Final M11 b8147ac: [workspace](https://github.com/xzcode/ex-remote/actions/runs/46844491077), [desktop checks](https://github.com/xzcode/ex-remote/actions/runs/46844490905) (Windows/macOS), [controller site preflight](https://github.com/xzcode/ex-remote/actions/runs/46844490902) passed. Linux X11/full package runs remained pending/in progress at inspection.
- [Mobile](https://github.com/xzcode/ex-remote/actions/runs/46844490848): Android build, iOS actual simulator install/launch/relaunch, Android API 36 legacy refusal/recovery passed. Job 143334424391 logged brand_asset_verified at the initial landing and recovery, proving actual EX Remote label and PNG decode in WebView 133.0.6943.137; Ed25519 unsupported and connection remained refused. Modern job 143334424404 still failed at framework-ready before APK installation with hasReadColorBufferDma graphics assertion. Do not claim modern Android or physical-device remote control.
- Earlier M11 83d1f57 [WebKit](https://github.com/xzcode/ex-remote/actions/runs/46842737188) timed out in Install WebKit system dependencies, before controller tests. Treat as runner/environment blocker, not pass or an identified application regression. No relaxed runtime/security gate.

## M12 actual local evidence

The desktop-features suite covers exact official links, evidence allowlist/duplicate/size rejection and three-file tampering (including an internally consistent altered local record pair). The native suite covers tag-scoped cached metadata lifetime and the preceding upgrade regressions. Actual canonical GitHub releases API data and all three real alpha.2 Linux files (DEB 25,822,306 bytes, SHA256SUMS.txt, RELEASE_BUILD.json) were downloaded into a disposable folder. The new Rust logic independently matched all three official digests and successfully performed combined verification: tag v0.1.0-alpha.2, commit 6a42d6e1fb85d6ecee90a2486e01ac165ead14cf, package_matches=true, official_records_matched=true, publisher_authenticated=false. No package was installed or executed. Temporary files and temporary integration harness removed.

Local test/build evidence: 39/39 desktop-feature library tests, 21/21 Linux native desktop tests; actual compiled Vue workspace and eight-language dictionaries. The browser fixture is nonnative, not proof of file picker interaction or OS browser download. No new dependency or OS permission.

## Remaining release checklist

1. Inspect latest native Windows/macOS/Linux package jobs and retain evidence for the actual new EX Remote labels/artifact names.
2. Check supported WebKit/Android runtime on a usable runner or authorized physical device; do not substitute a legacy refusal for supported runtime.
3. Follow the installation and upgrade acceptance steps in INSTALL.md on authorized physical devices (saved records, credentials, real capture/input, disconnect, permissions, no implicit session).
4. Explicitly authorize alpha.3 publication; marker commit requires the existing eight same-commit workflow gates, six verified native packages and two records. M12 does not change that gate or request publication.
5. Keep signing/notarization, third-party review and physical-device limits clearly disclosed.
