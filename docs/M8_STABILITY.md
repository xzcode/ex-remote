# M8 stability and practical workflow — first batch (2026-11-30)

## Scope and exit criteria

M8 improves reliability and usable diagnostics without inventing new remote permissions. The desktop alpha.3 release request remains separate. Keep M1–M7 physical/native acceptance open until the corresponding devices are tested.

| Work package | Current batch | Next verification |
|---|---|---|
| M8.1 Connection diagnosis | Structured local endpoint/trust, WSS handshake and server challenge report with closed reason codes and actual timings | Native desktop integration, private CA/TLS/WSS real-service cases |
| M8.2 Transfer reliability | Read-only checkpoint format/length/hash inspection and actual resume/save counters in task card | Cross-device resume and native UI on authorized devices |
| M8.3 Session usability | Clear selected local transfer paths when direction/profile changes; stop phase suppresses stale speed | Further explicit task management and native session controls |
| M8.4 Platform acceptance | Preserve verified and failing mobile runtime evidence separately | Real supported Android provider and physical devices |
| M8.5 Distribution | Existing alpha.3 desktop notes and eight same-commit gates | Explicit publication request and exact-commit packages |

## Connection report

The local WSS preflight uses the same strict handshake/challenge path as registration. Closed outcome codes distinguish invalid local configuration/CA, timeout, transport or TLS failure, WebSocket upgrade refusal, challenge timeout/invalid response and mismatched server ID. DNS/TCP/TLS/upgrade time is measured together, not network RTT; challenge time is measured after WSS opens. Failed/unreached stages are not marked successful. No peer-provided raw diagnostics, endpoint, pin, CA path, private key or credential is included in the returned report. The socket closes after the challenge without registration or device proof. No retry or authorization policy changes.

## Checkpoint workflow

The receiver can explicitly inspect a selected existing checkpoint before connecting. The shared parser enforces the same bounded format, valid scope and file offer, 64 MiB prefix limit, exact length and prefix SHA-256. Streaming inspection discards bytes and returns only name, offset and total size. A valid local checkpoint is advisory, not proof that the future source, sender or receiver matches; normal resume still checks the complete peer scope and offer and final content hash. No path guessing, upload, modification or auto-resume. The desktop task shows native resume/checkpoint counters and distinct stopping state; changing transfer mode/role/sender clears previously selected paths to avoid accidental reuse.

## Evidence

Local development machine: two Rust library suites passed (34 desktop-feature tests and four rendezvous-client tests, 38 total), including real isolated loopback shared challenge parsing/no registration, WSS transport failure, pin mismatch and checkpoint corruption/truncation/extra-byte rejection. Loopback challenge fixture uses internal plaintext test transport only; the public preflight rejects plaintext and still enforces WSS. Vue/TypeScript build, actual Chromium workspace navigation, catalog and transfer-progress projection, all 496 desktop dictionary keys and git diff checks passed. Native desktop binary builds, real WSS success via desktop command, real native transfer UI and physical devices still await corresponding acceptance.

Previous fb64caa [mobile run 46337261309](https://github.com/xzcode/remote-ex/actions/runs/46337261309): APK build, iOS offline install/launch/relaunch and API 36 legacy refusal plus actual native recovery passed. Modern 36.1 reached ADB and Android boot but system_server repeatedly restarted with the same hasReadColorBufferDma guest graphics assertion, before APK installation. Installing libpulse0 fixed the earlier host loader failure; disabling optional Vulkan did not solve modern graphics. No further speculative emulator adjustment in this batch. Supported-provider and physical-device acceptance remain open. [Desktop checks](https://github.com/xzcode/remote-ex/actions/runs/46337261297) and [workspace](https://github.com/xzcode/remote-ex/actions/runs/46337261283) passed; full development packages and X11 were still running at inspection.

No release marker, publication, production server or new grant changed.
