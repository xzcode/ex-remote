# M9 local operations and portability — first integrated batch (2026-11-30)

## Scope

M9 is the operator-workflow and delivery refinement after M8. This batch implements portable server configuration and improved device/history workflows; it is not a new remote access protocol or a claim of all physical acceptance.

| Work package | State |
|---|---|
| M9.1 Server configuration library and reviewed portability | Implemented; Linux native tests and actual frontend build passed |
| M9.2 Device and history workspace usability | Implemented: search, sort, filters, matching trusted-peer review |
| M9.3 Session/diagnostic usability | Next batch; preserve existing explicit grants and closed diagnostic codes |
| M9.4 Cross-platform integration and delivery | Current batch CI pending; physical acceptance and release authorization separate |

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
