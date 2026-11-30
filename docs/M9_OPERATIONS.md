# M9 local operations and portability — implementation closeout (2026-11-30)

## Scope

M9 is the operator-workflow and delivery refinement after M8. The M9 batches implement portable server configuration, device/history workflows and local support diagnostics; it is not a new remote access protocol or a claim of all physical acceptance.

| Work package | State |
|---|---|
| M9.1 Server configuration library and reviewed portability | Implemented; Linux native tests and actual frontend build passed |
| M9.2 Device and history workspace usability | Implemented: search, sort, filters, matching trusted-peer review |
| M9.3 Session/diagnostic usability | Implemented: read-only local support snapshots, preflight JSON view, LAN stale-state protection and safe terminal cleanup |
| M9.4 Cross-platform integration and delivery | Local native/production frontend regression and delivery notes complete; latest cross-platform CI, physical acceptance and release authorization separate |

## Configuration library

Preferences → Server configuration library lists saved server names, complete WSS URLs and complete server IDs, with search and refresh. Export opens a native save dialog for a new JSON file; existing files cannot be replaced. Import opens a native file chooser, validates a bounded regular file and displays every configuration as new, already saved or conflicting. New rows start unselected. Select specific rows or all new rows, independently compare the server IDs and addresses, then explicitly save the chosen batch. Existing names (SQLite ASCII case-insensitive), URLs and server IDs never silently change. The write transaction rechecks current rows, total capacity and every conflict; if any conflict arose after preview, no selected configuration is inserted. No automatic connection or session preparation.

The versioned schema is {"schema":1,"profiles":[{"label":"Example server","url":"wss://example.invalid/v1/ws","server_id":"<64 hexadecimal characters>"}]}. Bounded to 256 KiB and 64 profiles, rejects unknown fields, duplicate entries, insecure URLs, credentials/query/fragment, malformed or zero server IDs, links and special file types. Exports are configuration-only JSON: no private key, public peer-key trust book, host policy, CA file, session grant, history or password. It is not an encrypted whole-application backup. Endpoint details can be sensitive; keep the file private. Native file chooser is required; browser preview cannot import/export. Native commands require the local main window, explicit user action and no active session or registration. No new dependency or permission.

## Device and history workspaces

Device list has favorite-first/name/group ordering, reset and visible result counts. Connection and transfer history support search by full device ID/current name, localized mode and outcome, outcome filter, newest/oldest ordering; transfer history additionally filters direction and integrity. Clear buttons explicitly identify the record type. A historical row can open fresh local connection review only when its current server profile and current verified device pin exist. The history record itself cannot restore trust, grant access or reconnect. Scope changes reset filters. No persisted additional personal history fields.

## Evidence

M8 final source e45cf15 passed all eight workflows:
- [Core](https://github.com/xzcode/remote-ex/actions/runs/46341892643)
- [Desktop](https://github.com/xzcode/remote-ex/actions/runs/46341892640)
- [Development builds](https://github.com/xzcode/remote-ex/actions/runs/46341892617)
- [Linux X11](https://github.com/xzcode/remote-ex/actions/runs/46341892607)
- [Native media](https://github.com/xzcode/remote-ex/actions/runs/46341892668)
- [Web lab](https://github.com/xzcode/remote-ex/actions/runs/46341892645)
- [Workspace](https://github.com/xzcode/remote-ex/actions/runs/46341892615)
- [Signaling container](https://github.com/xzcode/remote-ex/actions/runs/46341892621)

M9 first batch: actual Linux native cargo check and 17/17 desktop tests passed, including real JSON file roundtrip, nonregular-file/overwrite refusal, strict schema, independent confirmation, duplicate/conflict preview, transactional rollback and capacity. Actual Vue/TypeScript production build and Chromium workspace passed, including visible library and disabled native-only controls in the nonnative browser. All 543 desktop keys in eight languages, transfer/catalog regression and preview-note gate passed. The actual platform-native file picker interaction and latest Windows/macOS package builds remain CI/device acceptance; this is not a successful native file dialog test. New M9 CI pending. No release marker or production service changed.

Mobile remains separate: prior iOS offline smoke and Android legacy refusal/recovery passed, modern Android emulator failed before app installation; supported physical mobile and desktop input/media remain open. Alpha.3 desktop release notes updated, no authorization marker changed. Do not infer a published release from a successful development build.

## Local session support and safe LAN recovery

The explicit Session diagnostics panel is available in the LAN, routed/file, server-registration, service and local-diagnostics workspaces. A request reads the actual native LAN manager, three routed slots and presence manager, without launching any process, taking a screenshot, accessing file content, registering a device or sending a network request. The report is a fixed native allowlist, not the raw session snapshot: schema/build/platform, stage/profile, active and worker-running flags, observed input-release marker, limited state flags, bounded last-reported route/media/network counters while connected, transfer progress/integrity and checkpoint sizes, and registration counters. It excludes peer/local public or private keys, device/server IDs, endpoints, paths, filenames, catalog, raw errors, review tokens, credentials and content. Invalid values are discarded. Inactive sessions do not present their previous route/RTT/bitrate as current. The UI labels the result as a captured snapshot, supports clearing it and viewing selectable JSON for manual copying. Nothing is automatically persisted or uploaded. It remains a read-only local action during a session, without blocking Disconnect. A structured WSS preflight can also expose only its existing fixed reason code and measured timing values as selectable JSON; editing the endpoint/CA invalidates that report.

LAN now follows the existing routed/presence polling safety model: until a native observation arrives, or if a poll fails or remains unanswered for three seconds, the UI suspends new session/approval actions and retains the disconnect entry for a last-known active session. A later successful native poll clears the unavailable flag. Finished LAN results must be explicitly cleared before another preparation; the native manager refuses to dismiss an active or still-running worker. No automatic reconnection or reuse of old consent. The server profile selector now retries its initial read after the parent becomes available, addressing the earlier initial-status lock preventing automatic list loading.

## Final M9 implementation evidence and pending acceptance

First M9 revision 22689e9 passed [Windows/macOS desktop checks](https://github.com/xzcode/remote-ex/actions/runs/46362863045), [workspace](https://github.com/xzcode/remote-ex/actions/runs/46362863054) and [Linux X11](https://github.com/xzcode/remote-ex/actions/runs/46362863044); full [Windows/macOS development builds](https://github.com/xzcode/remote-ex/actions/runs/46362863038) were still running at this inspection.

Final M9 batch: actual Ubuntu native Rust check and 18/18 desktop tests passed, including support projection redaction with sentinel strings, invalid metrics, terminal network-field omission and all three native slots. Prior real WSS, transfer, SQLite and configuration backup tests remain applicable; the native suite includes the configuration backup and transfer-history regression. Vue/TypeScript production build and actual Chromium workspace (report entry, refusal without native IPC, configuration library, navigation/layout) passed. The browser fixture does not simulate live sessions or native file dialogs. All eight desktop dictionaries contain 550 keys; catalog/transfer projection, release-note preflight and git diff checks passed. Native snapshot report is not a performance or OS permission check. Latest same-commit native packages and cross-platform integration remain pending. M9 planned implementation complete; physical device/modern Android runtime, signing, license review and explicit alpha.3 publication gates remain open. No release marker or production service changed.

## M9 final cross-platform CI — 2026-11-30

The final source 1a00782 passed workspace 46364597542, Linux X11 46364597515, Desktop checks 46364597492 and both Windows/macOS full development builds 46364597489. The planned M9 implementation and final automated regression are complete. Physical-device acceptance and preview publication remain open. See M10_DELIVERY.md.
