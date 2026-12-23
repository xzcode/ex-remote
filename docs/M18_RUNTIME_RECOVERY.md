# M18 — Runtime delivery, connection recovery and media feedback

Baseline: `2feb88c8017162d693b0ef4939e2f03cd61b99d5`. The published alpha.6 tag remains unchanged.

| Package | Implementation / evidence |
| --- | --- |
| M18.1 Android release preparation | Collect same-run native and WASM Cargo dependency inventories, exact APK hash and reviewed WebRTC AAR/NOTICE evidence. The signing job requires this matching record in addition to the existing owner approval and protected persistent key. No automatic legal approval or new publisher identity. |
| M18.2 Desktop prerequisites | Windows x64 and macOS ARM64 can explicitly download the fixed GStreamer 1.26.11 runtime, verify its exact length and pinned SHA-256, and open the ordinary interactive system installer. Cache files are not overwritten; no silent elevation or installation at startup. Linux continues using the distribution package manager. |
| M18.3 Session recovery | Same-device retry preserves the non-secret device hint and matching route/scope, resets the terminal session and requests a fresh password/confirmation. OS online/offline and focus events refresh observed status; never restore input or authorize a session automatically. |
| M18.4 Viewer polish | Prioritize route, RTT and loss in the native footer, distinguish measured congestion from missing statistics, and retain existing local toolbar input boundaries. |
| M18.5 Media resilience | Expire stale transport and decoder metrics after four seconds, clear missing samples, retry transport stats with bounded backoff and at most three abandoned requests. Compatibility bitrate adaptation uses sustained congestion and slow recovery; severe loss/RTT triggers quicker downshift. Manual extended-mode tiers remain authoritative. |
| M18.6 Validation | Targeted unit and frontend tests, exact-source native/mobile CI and separate physical-device checklist. |

## Fixed runtime inputs

The official HTTPS checksum files and package response lengths were checked from the Seoul development host on 2026-12-23. Windows runtime: 88,322,048 bytes, SHA-256 `31cbc21fa0950b5c1e79c80959b2799805cb05a7a35953a13a9f790776137605`. macOS universal runtime: 183,628,026 bytes, SHA-256 `bd6f3ad26126a6db726608f15622efaec383d672daa0a309775785d42c326f9c`. The app accepts only these exact pinned files and compatible architectures. A checksum verifies byte identity, not publisher signature. The normal OS installer and security prompts still apply. An opened installer is not evidence of completed installation. WebView2 remains a prerequisite for running the Windows UI.

## Validation scope

Local source checks: Vue/TypeScript production build, all 633 keys in eight languages, catalog and transfer projections, exact-scope retry draft, offline Android inventory self-test and the existing pinned Chromium built-workspace regression passed. Cross-platform native compilation, actual system installer invocation, generated native viewer previews and full mobile CI are separate gates. No production server deployment or release asset modification is included.

## Physical-device acceptance (pending)

Use authorized test devices only. Record the exact candidate revision, OS and architecture, actual outcome and duration without passwords, keys, IP addresses or screen contents.

- Fresh Windows x64 and Apple Silicon macOS installations: missing runtime check, explicit verified download, normal installer prompts, recheck, rejection of modified package, and successful native view/control. Linux: normal package-manager dependencies, X11 and separately supported Wayland.
- Two authorized networks: direct and TURN sessions, explicit disconnect, network interruption and recovery, fresh password and host authorization, no stuck input, no automatic access restoration.
- Thirty-minute interactive media session: measure actual frame rate, RTT, packet loss, observed rate and tier transitions. Check stale statistics, small-window controls and fullscreen transitions. Record actual data rather than assumed performance.
- Physical Android ARM32/ARM64 and iOS: install/launch with appropriate publisher signing; exercise supported controller profiles and explicit authorization. iOS simulator smoke is not physical remote control.
- Owner review of the exact Android dependency/NOTICE inventory and persistent signing credentials in the protected GitHub environment, with secure backup; never print or commit keys. A signed public APK must match an explicitly published same-source desktop preview and full mobile run. No signing or distribution approval is implied by the candidate report.

Until these gates are evidenced, M18 is an implementation candidate, not an assertion of production-ready or fully signed distribution.

## alpha.7 packaging request — 2026-12-23

At M18 source `65fb23908a9b8a649b9f0dcbf66a5f1f71c13d6c`, seven of eight triggered workflows passed, including all 12 mobile jobs. The [desktop package workflow](https://github.com/xzcode/ex-remote/actions/runs/51243972914) completed Windows successfully, but macOS was cancelled after 15 minutes without an assigned runner or steps. This is not evidence of a compilation failure. Request a fresh alpha.7 preview, use the standard macOS 15 ARM64 runner also used by the mobile workflow, and bump Android to versionCode 7. All eight required desktop gates and the independent mobile/signing gates still apply to the new exact source; no prior release asset is overwritten.

## alpha.7 packaging recovery (attempt 2) — 2026-12-23

Attempt 1 on `33b06b13a02013beab90d60806504460140a4c92` passed Windows packaging and Linux packaging (after the isolated Xvfb retry). The macOS package job reached the loopback WSS integration step, then rustls rejected the generated certificate/private key; the generic server error does not establish the precise underlying parser failure. Android staging received HTTP 429 from Maven Central; the native input macOS and iOS jobs were cancelled before usable logs. A targeted repair keeps the release version and raises the explicit attempt number. Use explicit named P-256 and unencrypted PKCS#8 fixtures, compare public keys, verify the server purpose and localhost hostname, and run the macOS fixture with OpenSSL 3. Keep normal rustls certificate validation and all WSS/media tests. Pin the native input matrix to macOS 15 as well. For Android, add bounded HTTPS retries, the other Maven Central endpoint, partial-file cleanup and an exact-digest cache; every cache/download still passes the original ELF/ABI/alignment checks. No SDK version, hash, license approval or signing gate changes.

Local Seoul validation: OpenSSL 3.0.12 fixture self-test passed (including mismatched-key and hostname rejection); the actual 49,068,339-byte WebRTC AAR downloaded and matched SHA-256 `1872dda4e3bf7d6ea6f7c6e11861332081c57081a1e62fc82fab72415c69c84c`, original ELF/ABI/alignment verifier and cache check. The isolated simulated-download regression passed primary failure/alternate success, invalid-cache recovery, cache hit with no request, corrupt-response rejection, all-endpoint failure, symlink refusal and partial cleanup. Exact-source macOS/Windows/Linux and mobile CI are still required; these local tests are not proof of macOS integration or public APK availability. No production service change.
