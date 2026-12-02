# M8 stability and practical workflow — implementation closeout (2026-11-30)

## Scope and exit criteria

M8 improves reliability and usable diagnostics without inventing new remote permissions. The desktop alpha.3 release request remains separate. Keep M1–M7 physical/native acceptance open until the corresponding devices are tested.

| Work package | Current batch | Next verification |
|---|---|---|
| M8.1 Connection diagnosis | Structured diagnostics; actual WSS trusted CA, hostname mismatch, server ID mismatch and challenge-only tests passed | Physical/network-specific acceptance |
| M8.2 Transfer reliability | Checkpoint inspection, task counters, opt-in server-scoped transfer receipts with integrity/outcome filtering and clear | Physical cross-device transfer and native UI |
| M8.3 Session usability | Stale status blocks new actions; explicit terminal-result reset after worker exit, fresh local approvals and transfer paths | Real OS sessions and interruption acceptance |
| M8.4 Device management and platform acceptance | Compare-and-update server configuration, exact-key device rename, visible scoped endpoint; platform evidence retained | Supported Android provider and physical devices |
| M8.5 Distribution | Updated bilingual alpha.3 notes, eight-gate preflight, native compile and regression complete locally | Exact-commit cross-platform builds, explicit publication authorization |

## Connection report

The local WSS preflight uses the same strict handshake/challenge path as registration. Closed outcome codes distinguish invalid local configuration/CA, timeout, transport or TLS failure, WebSocket upgrade refusal, challenge timeout/invalid response and mismatched server ID. DNS/TCP/TLS/upgrade time is measured together, not network RTT; challenge time is measured after WSS opens. Failed/unreached stages are not marked successful. No peer-provided raw diagnostics, endpoint, pin, CA path, private key or credential is included in the returned report. The socket closes after the challenge without registration or device proof. No retry or authorization policy changes.

## Checkpoint workflow

The receiver can explicitly inspect a selected existing checkpoint before connecting. The shared parser enforces the same bounded format, valid scope and file offer, 64 MiB prefix limit, exact length and prefix SHA-256. Streaming inspection discards bytes and returns only name, offset and total size. A valid local checkpoint is advisory, not proof that the future source, sender or receiver matches; normal resume still checks the complete peer scope and offer and final content hash. No path guessing, upload, modification or auto-resume. The desktop task shows native resume/checkpoint counters and distinct stopping state; changing transfer mode/role/sender clears previously selected paths to avoid accidental reuse.

## Evidence

Local development machine: two Rust library suites passed (34 desktop-feature tests and four rendezvous-client tests, 38 total), including real isolated loopback shared challenge parsing/no registration, WSS transport failure, pin mismatch and checkpoint corruption/truncation/extra-byte rejection. Loopback challenge fixture uses internal plaintext test transport only; the public preflight rejects plaintext and still enforces WSS. Vue/TypeScript build, actual Chromium workspace navigation, catalog and transfer-progress projection, all 496 desktop dictionary keys and git diff checks passed. Native desktop binary builds, real WSS success via desktop command, real native transfer UI and physical devices still await corresponding acceptance.

Previous fb64caa [mobile run 46337261309](https://github.com/xzcode/ex-remote/actions/runs/46337261309): APK build, iOS offline install/launch/relaunch and API 36 legacy refusal plus actual native recovery passed. Modern 36.1 reached ADB and Android boot but system_server repeatedly restarted with the same hasReadColorBufferDma guest graphics assertion, before APK installation. Installing libpulse0 fixed the earlier host loader failure; disabling optional Vulkan did not solve modern graphics. No further speculative emulator adjustment in this batch. Supported-provider and physical-device acceptance remain open. [Desktop checks](https://github.com/xzcode/ex-remote/actions/runs/46337261297) and [workspace](https://github.com/xzcode/ex-remote/actions/runs/46337261283) passed; full development packages and X11 were still running at inspection.

No release marker, publication, production server or new grant changed.

## M8 remaining development packages implemented

Native desktop fixes the E0599 trait-import failure from ee4f64f (Manager for WebviewWindow.state). On the final batch, Ubuntu 24.04 native cargo check and all 15 native desktop Rust tests pass, including real SQLite in-memory receipts, scoped exact-key device rename, compare-and-update profile edits and refusal to clear an active native session. Added explicit GBM development dependency to the Linux build job after local linker diagnosis; the existing native test/link settings remain unchanged. The isolated development machine received ordinary PipeWire, SPA, clang, XCB/XKB and GBM development packages; no production host was changed.

- Transfer history: user must opt in on each file/directory/catalog session. The supervisor records only actual transfer evidence when the worker reaches a terminal state and a peer ID exists. Maximum 200 most recent receipts globally; read/clear restricted to the selected server. The receipt stores public device ID, mode, direction, duration, byte counters, verified flag, outcome and checkpoint size; no path, filename, contents, grant, private key or raw error. Integrity and session outcome remain distinct. No automatic replay, queue, new transfer limit or remote permissions.
- Session recovery: routed and presence status errors/deadlines now mark observations unavailable; new operations pause, disconnect remains available for the last known active session, and stale network metrics are hidden. Finished routed sessions must be explicitly cleared before preparing a fresh session. The native manager refuses clearing while its worker is running and releases only finished registry entries. The UI clears peer, consent, path, selection and sensitive mode options; endpoint/mode remain a draft only. A changed URL, server ID or CA clears peer selections and approvals. Existing presence-only retry remains separate and never restores remote input or media.
- Device/configuration management: explicit server name/WSS URL edit compares the exact old record and preserves the server ID; conflicts and stale updates fail. Device rename compares the existing verified public key and old name within the exact server scope; metadata/trust/policies are untouched. No automatic connection. Existing host policy URL binding remains unchanged.
- Distribution: updated alpha.3 version-scoped notes with M8 features and desktop-only limitation. The eight existing exact-commit desktop publication gates remain mandatory. The previous alpha.2 release marker is unchanged.

## Final local acceptance and open external gates

- Rust native desktop: 15/15 passed after building and linking the actual Linux desktop crate.
- Core desktop features and rendezvous client: 34+4 tests passed in the first M8 batch.
- Real loopback TLS WSS signaling integration: 8/8 passed on the final batch, including structured proof, wrong expected ID, wrong hostname, empty roots and socket closure without registration.
- Vue/TypeScript production build; pinned Chromium workspace; transfer/catalog projection; eight language dictionaries (514 keys each); preview gate preflight; diff checks passed. Workspace test is a non-native browser, not a real transfer.
- ee4f64f core, native media, Web and workspace workflows passed. Linux and both Windows/macOS check/build jobs failed at desktop Rust E0599; fixed locally, latest same-revision native CI required before counting those platforms passed.
- Mobile fb64caa APK and legacy runtime/recovery, iOS offline launch passed; modern 36.1 still failed graphics before install. Real supported Android and iOS device input/media, physical desktop, signing and license acceptance remain open.

M8 planned feature implementation is complete; integration/physical exit gates are not all satisfied. Do not mark the entire milestone physically accepted or call alpha.3 published. No public deployment or new grant. No release marker change.

## M8 cross-platform CI closure — 2026-11-30

The final e45cf15 revision passed all eight triggered workflows: Core 46341892643, Desktop 46341892640, Windows/macOS development builds 46341892617, Linux X11 46341892607, Native media 46341892668, Web lab 46341892645, Workspace 46341892615, Signaling container 46341892621. This closes the final M8 automated cross-platform regression, not physical-device or release authorization gates. See M9_OPERATIONS.md for links and new work.
