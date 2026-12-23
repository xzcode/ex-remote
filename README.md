# EX Remote

<img src="assets/ex-brand/icon.png" width="80" height="80" alt="EX Remote logo" />

English | [简体中文](README.zh-CN.md)

EX Remote is an independent cross-platform, self-hostable remote desktop project. It uses Rust, Tauri, Vue, WebRTC and an optional self-hosted signaling service, with explicit peer verification and local session approval.

**Status:** Experimental preview. [v0.1.0-alpha.6](https://github.com/xzcode/ex-remote/releases/tag/v0.1.0-alpha.6) is published for Windows x64, macOS Apple Silicon and Linux x64. It includes the M15 device-code/password flow, M16 official Tokyo service preset, and M17 quick-connect and session-workspace improvements. All eight desktop release workflows passed, and the Android runtime follow-up passed all 12 mobile jobs. The official signal and TURN services are deployed; connecting or sharing requires an explicit user action. See the [M17 implementation and acceptance record](docs/M17_CONNECTION_WORKSPACE.md) for exact commits and evidence. Android publisher signing/distribution and physical-device acceptance remain open.

## Features

- Windows, macOS and Linux desktop applications, local and self-hosted routed connection workflows, visible session state and explicit disconnect.
- Device and server configuration management, local connection/transfer history, reviewed file exchange and bounded resume checkpoints.
- Home-screen device-code entry, explicit view/control selection, connection readiness hints and keyboard-accessible session tabs.
- Native viewer and shared Web/mobile controller candidates, eight desktop and controller languages, system/light/gray/dark/black appearance.
- Local runtime diagnostics, read-only support reports, package consistency checks and an offline installed-application self-check.
- Self-host server platform: local administrator/viewer accounts, device enrollment staging, independent signaling shards, node health and live connection/route counts.

Availability depends on the platform, runtime and approved profile. Mobile is a controller candidate, not a general-purpose remote host. Real-device compatibility, signed distribution and third-party license review remain incomplete. The official Tokyo preset is available; startup stays offline until the user chooses a connection or sharing action.

## Download and use

[Releases](https://github.com/xzcode/ex-remote/releases) · [Installation and troubleshooting](docs/INSTALL.md) · [Development builds](docs/DEV_BUILD.md)

Published alpha.1/alpha.2 keep their original Remote-EX-* filenames. New previews use EX-Remote-* package names. Verify downloads against independently obtained official records. Checksums are not publisher signatures. GStreamer runtime dependencies are documented separately.

## Development

[Architecture](docs/ARCHITECTURE.md) · [Protocol and security](docs/PROTOCOL_SECURITY.md) · [Roadmap](docs/ROADMAP.md) · [Self-host deployment](deploy/README.md)

[M8 stability](docs/M8_STABILITY.md) · [M9 operations](docs/M9_OPERATIONS.md) · [M10 delivery](docs/M10_DELIVERY.md) · [M11 brand migration](docs/M11_BRAND.md) · [M12 release delivery](docs/M12_RELEASE.md) · [M13 Android compatibility](docs/M13_ANDROID_COMPAT.md) · [M14 server platform](docs/M14_SERVER_PLATFORM.md) · [M15 password access](docs/M15_PASSWORD_ACCESS.md) · [M16 official service and Android](docs/M16_OFFICIAL_SERVICE_ANDROID.md) · [M17 connection workspace](docs/M17_CONNECTION_WORKSPACE.md) · [M18 runtime and recovery](docs/M18_RUNTIME_RECOVERY.md)

Project license selection and dependency distribution review remain pending; a public source repository does not itself grant a software license. Use only devices you are authorized to manage.
