# EX Remote

<img src="assets/ex-brand/icon.png" width="80" height="80" alt="EX Remote logo" />

English | [简体中文](README.zh-CN.md)

EX Remote is an independent cross-platform, self-hostable remote desktop project. It uses Rust, Tauri, Vue, WebRTC and an optional self-hosted signaling service, with explicit peer verification and local session approval.

**Status:** Experimental preview. The latest published desktop release is [v0.1.0-alpha.2](https://github.com/xzcode/ex-remote/releases/tag/v0.1.0-alpha.2). M10 implementation and its final four CI workflows passed. M11 implements the EX brand/repository migration, with local compatibility checks for existing SQLite records and preferences. M12 adds official package/evidence download links and combined integrity verification, tested with the real alpha.2 release. Latest native package CI, physical upgrade/runtime acceptance and the next desktop preview remain pending.

## Features

- Windows, macOS and Linux desktop applications, local and self-hosted routed connection workflows, visible session state and explicit disconnect.
- Device and server configuration management, local connection/transfer history, reviewed file exchange and bounded resume checkpoints.
- Native viewer and shared Web/mobile controller candidates, eight desktop and controller languages, system/light/gray/dark/black appearance.
- Local runtime diagnostics, read-only support reports, package consistency checks and an offline installed-application self-check.

Availability depends on the platform, runtime and approved profile. Mobile is a controller candidate, not a general-purpose remote host. Real-device compatibility, signed distribution and third-party license review remain incomplete. Startup is offline; no public service is enabled by default.

## Download and use

[Releases](https://github.com/xzcode/ex-remote/releases) · [Installation and troubleshooting](docs/INSTALL.md) · [Development builds](docs/DEV_BUILD.md)

Published alpha.1/alpha.2 keep their original Remote-EX-* filenames. New previews use EX-Remote-* package names. Verify downloads against independently obtained official records. Checksums are not publisher signatures. GStreamer runtime dependencies are documented separately.

## Development

[Architecture](docs/ARCHITECTURE.md) · [Protocol and security](docs/PROTOCOL_SECURITY.md) · [Roadmap](docs/ROADMAP.md) · [Self-host deployment](deploy/README.md)

[M8 stability](docs/M8_STABILITY.md) · [M9 operations](docs/M9_OPERATIONS.md) · [M10 delivery](docs/M10_DELIVERY.md) · [M11 brand migration](docs/M11_BRAND.md) · [M12 release delivery](docs/M12_RELEASE.md) · [M13 Android compatibility](docs/M13_ANDROID_COMPAT.md)

Project license selection and dependency distribution review remain pending; a public source repository does not itself grant a software license. Use only devices you are authorized to manage.
