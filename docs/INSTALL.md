# EX Remote — 安装、首次使用及排错 / Install and troubleshoot

Brand migration: alpha.1/alpha.2 retain their original Remote-EX-* asset names and macOS Remote EX.app bundle filename. New previews use EX-Remote-* and EX Remote.app. Keep the original package/checksum filenames; do not rename downloaded historical assets.

## 1. 下载 / Download

[官方发行页](https://github.com/xzcode/ex-remote/releases) 提供已通过验证的三平台安装/便携档案、SHA256SUMS.txt 和 RELEASE_BUILD.json。Android 正式签名 APK 仅在独立发布门禁通过后加入发行附件；调试候选包不是正式发行。只下载当前设备架构对应的档案；保留全部文件，不要只移动主程序。发布页是预发行版，不是已签名或公证的安装器。后续开发包内容以 BUILD_INFO.txt 为准。

校验下载的档案：
- Windows PowerShell: `Get-FileHash -Algorithm SHA256 .\Remote-EX-v0.1.0-alpha.2-Windows-x64.zip`
- macOS: `shasum -a 256 Remote-EX-v0.1.0-alpha.2-macOS-arm64.tar.gz`
- Linux: `sha256sum Remote-EX-v0.1.0-alpha.2-Linux-x64.tar.gz`

Compare the result with the matching SHA256SUMS.txt entry. A checksum detects file corruption; it is not an independent publisher signature.

## 2. 安装运行库 / Runtime prerequisites

| Platform | Install and launch |
| --- | --- |
| Windows x64 | WebView2 Runtime and official GStreamer MSVC x86_64 runtime (1.26.11 was used for alpha.1). Extract the ZIP and run remote-ex-desktop.exe beside its sidecars. Restart the app after installing runtime; for alpha.1 ensure the official runtime bin directory is on PATH. |
| macOS ARM64 | Install the official GStreamer 1.26.11 framework, extract the archive and open EX Remote.app. Ad-hoc signature only, not notarized; obey Gatekeeper and ordinary Screen Recording / Accessibility permissions. Do not disable system security. |
| Linux x64 | Use a compatible distribution with WebKitGTK 4.1, GStreamer 1.22+ with WebRTC/VP8/ICE/Opus plugins, and its native desktop dependencies. Extract the archive and run remote-ex-desktop from the extracted directory. X11 needs a normal local X11 session; Wayland requires the installed ScreenCast/RemoteDesktop portal backend and PipeWire plugin. |

Official runtime: https://gstreamer.freedesktop.org/download/ . For exact Ubuntu build prerequisites consult the Linux CI workflow. Do not use unrelated DLL/plugin downloads. Development-package ABI compatibility is not universal across Linux distributions. The M18 candidate adds an explicit, checksum-pinned Windows/macOS runtime installer action. It opens the interactive OS installer only after the user confirms. Linux still uses its package manager; the application does not silently elevate or install on startup.

## 3. 本机诊断（新开发包） / Local runtime check (new development package)

Open Diagnostics → Installation and media runtime → Check local runtime. This checks fixed neighboring media component filenames and the package's optional sidecars.json manifest, reports installed GStreamer version and known missing elements, and runs a tiny generated 160×90 VP8 encode/decode pipeline. No real display, audio, identity key, network request or permission prompt is used. The runtime report may be copied manually; it contains version, architecture, component names, status and plugin names, not paths, keys, connection addresses, screen contents or logs. It is not an OS permission or two-device test.

- Missing/mismatched component: re-extract the matching archive without mixing versions. With an existing invalid manifest or component mismatch, launch is refused. Old packages/development trees without a manifest are marked unverified, not considered publisher-authenticated.
- Media component cannot start: install the official matching runtime, check architecture and PATH, and restart the app.
- Missing media elements: install the matching distribution/official runtime plugin packages. Some listed optional elements are platform-specific.
- Local runtime check passes, remote connection fails: with the alpha.6 official preset, check the complete device code, current password, host sharing state and ordinary OS permission. With a custom server, also verify peer keys, exact profile, server enrollment and the configured WSS endpoint. Older alpha.5 clients do not include the official preset.

## 4. Local or self-hosted connection

Use two explicitly authorized devices. The alpha.6 candidate can use its built-in official Tokyo profile for native device-code/password connections; see the official-node instructions below. Custom routed view/control requires a trusted WSS rendezvous and matching server ID. For initial LAN testing, use the secure test profile and follow the local key comparison and consent steps in DEV_BUILD.md. See deploy/README.md and docs/M2_NETWORK_ACCEPTANCE.md. Sharing starts only after local approval and ordinary OS permission checks.

Actual screen, input, sound, lock/suspend, Wayland virtual display and power behavior still need authorized physical-device testing. Linux real screen viewing uses the routed native sidecar, not the LAN synthetic diagnostic. Keep the host visible and use Disconnect; do not rely on this alpha for critical remote access.


## 5. Installation packages (next development build)

These candidates are not retroactively included in alpha.1 and are not yet released. Use the matching development artifacts only after the current workflow passes.

| Platform | New package | Scope and removal |
| --- | --- | --- |
| Windows x64 | Setup.exe (NSIS) | Installs into a fixed, version/commit-specific directory under the current user's LocalAppData Programs folder. Start-menu shortcut and current-user uninstall entry. No service, elevation or automatic launch. Disable login startup in EX Remote and disconnect/close before uninstall. The uninstaller removes only its known application files, preserving credentials and user data. |
| macOS ARM64 | DMG | Drag EX Remote.app to Applications; close the app and disable login launch before removal. External GStreamer framework required. Ad-hoc signature, not notarized. |
| Linux x64 | DEB | On a compatible build-distribution system, inspect with `dpkg-deb --info <file.deb>`, then explicitly use your package manager, e.g. `sudo apt install ./<file.deb>`. Files go under /opt/remote-ex with an application menu entry; package manager handles declared dependencies. No service or privileged listener is installed. Actual distro installation and GUI launch remain unverified. |

All formats preserve the prior portable archives. Windows/macOS do not silently download or install GStreamer/WebView2; Diagnostics provides fixed official help links and, in M18 builds, an explicit verified GStreamer installer action when the local check finds a missing runtime. See M18_RUNTIME_RECOVERY.md. Linux uses package metadata to declare linked libraries and GStreamer plugins. The DEB is not guaranteed compatible with other distributions or older glibc. Always close sessions before upgrading or uninstalling.

## 6. Update discovery and locales

Settings → Version and updates shows compiled tag/commit and manually checks the official GitHub release API with a bounded HTTPS request. Stable-only and preview-inclusive filters are available. Development builds without an exact published tag are not falsely marked outdated. Only exact platform asset names are listed; use the official releases button, verify SHA256SUMS and install manually. No automatic download, binary replacement, background update check or credential is used.

English and simplified Chinese remain the complete existing application dictionaries. German, French, Spanish, Portuguese, Japanese and Korean are partial additional dictionaries with explicit message counts and English fallback for untranslated instructions/consent text. Native sidecar/viewer, OS dialogs and other hard-coded messages are not fully localized. System language selection respects browser/OS language preferences; unsupported locales fall back to English.

New packaged builds embed their exact source commit and refuse missing or mismatching sidecar manifests; source builds without an embedded commit may remain unverified. DEPENDENCIES.json records resolved build inputs from Rust and frontend lockfiles, including dev/target-specific entries; it is not a full SBOM or licensing/compliance audit.


## 7. Saved server configurations and exact release metadata

On Server connection or Device ID connection, expand Saved servers, enter the WSS address and independently verified complete server ID, name the configuration and explicitly save. Select a saved server and click Use this configuration to fill the fields. No connection starts. CA paths, credentials, peer keys and authorization are not stored in server profiles. Removing one profile only removes the address book entry, not previously verified device trust; revoke device pins or policies separately. Profiles cannot silently overwrite existing names, URLs or IDs.

The update panel now shows a validated SHA-256 digest if GitHub includes it in official release metadata and can open the exact release page. Check the downloaded file against the published checksum. This remains manual installation, not cryptographic publisher-signature verification or an automatic updater.

For self-hosting, see [deployment instructions](../deploy/README.md): use the new server `--check-config` option before starting it, or build the optional non-root signaling container. These are development candidates; no server is deployed by the app.


## 8. WSS preflight, downloaded-file check and native viewer

Before registering, click Check WSS connection on the server or routed connection page. The exact entered endpoint must pass ordinary TLS certificate/hostname validation and return the independently configured server ID. No device identity is sent and no registration occurs. Routed mode can use a certificate-only private CA file; this is not a TURN, enrollment, media or performance test. Time shown is elapsed handshake time, not network RTT. Do not use a result for an endpoint whose address/ID/CA has changed.

In Version and updates, explicitly check releases first, then choose Verify downloaded file next to an asset with an official SHA-256 digest. Select the exact matching filename in the native file dialog. The application compares bounded file size and hash against recently fetched official metadata without unpacking or running the file. No private file path or content is uploaded. Matching digest does not establish publisher signature. Linux dialog requires a functional XDG file chooser portal; it does not imply Linux content-exchange modes are supported.

New native routed view/control windows wrap local toolbar buttons when narrow, preserving the separate picture/input rectangle. Desktop language is propagated to new viewer processes. European language toolbar labels use compact bitmap-safe ASCII; Chinese/Japanese/Korean use English bitmap labels with localized native window title/legend until CJK text rendering is implemented. Legacy LAN viewer, native errors and OS dialogs remain partially localized.


## 9. Complete UI dictionaries, native fonts and exact CA scope

The eight application dictionaries contain all 423 current keys. A dictionary coverage check runs in desktop CI; translation accuracy, native dialogs, OS errors and legacy LAN viewer still need review. Routed viewer renders its fixed translated toolbar labels with installed fonts in a background worker; a cached bitmap fallback remains available if fonts are missing. Install an appropriate system CJK font through your normal OS package manager if Chinese, Japanese or Korean labels remain in English. No fonts are included or downloaded by EX Remote. Native viewer acceptance is still pending.

Private CA selection is now consistent across server registration, WSS preflight, routed sessions and registration CLI: an explicitly selected certificate-only PEM replaces public trust roots for that connection. Use an absolute local path, no symlink/private key, at most 256 KiB and 32 certificates; hostname and validity checks remain mandatory. No fallback to public roots after a custom CA validation failure. Server profiles do not save CA paths.

Package DEPENDENCIES.json adds declared-license evidence and triage flags; see [third-party review](THIRD_PARTY_REVIEW.md). External GStreamer and WebView2 setup still require the official runtime.


## 10. alpha.2 preview candidate

See the [official Releases page](https://github.com/xzcode/ex-remote/releases) for actual published versions. The next requested alpha.2 is not available until its seven same-commit CI checks and publication complete. For alpha.2, choose the matching Setup.exe/ZIP, DMG/TAR.GZ, or DEB/TAR.GZ. Check SHA256SUMS.txt against your selected exact file; RELEASE_BUILD.json records the revision and build workflow IDs. Review [M5 acceptance](M5_ACCEPTANCE.md) for test coverage and unresolved physical device/signing/license gates. No automatic upgrade or runtime install.


The alpha.2 release is now published; see the verified record in PREVIEW_RELEASE.md. M6 features below are newer source candidates, not present in the existing alpha.2 binaries.

## 11. M7 desktop release readiness and update panel

The updated desktop release panel identifies the local platform/architecture and labels matching installer and portable packages separately. File verification records the result per asset for the current checked release only; changing release channel or refreshing metadata clears results. Canceling the file picker does not count as verification. No background update check, automatic installation or publisher-signature assertion. The panel also opens the existing fixed official installation guide.

The prepared alpha.3 preview is desktop-only (not yet published). The same-commit gate now requires eight workflows, including the built workspace visual acceptance. See PREVIEW_RELEASE.md and the actual official Releases page; do not confuse Actions artifacts or mobile source code with published packages.

## 12. M8 stability and transfer workflow

The explicit WSS check reports local trust setup, WSS upgrade and expected server-ID challenge separately. WSS timing includes DNS/TCP/TLS/upgrade and is not RTT. A local checkpoint check rehashes the saved prefix without sending data or granting access. The new session still requires matching identities, offer and final hash. Save a transfer record explicitly if desired; view/filter and clear records under the matching server's Connection history → Transfer records. Clearing metadata never deletes transferred files. Clear a finished session before starting a new one; the old peer, authorization and local paths are not reused. Edit a saved server name/address with its unchanged ID, or rename a trusted device without replacing the key. Recheck the actual endpoint and confirm new permissions independently.

## 13. M9 configuration portability

Preferences → Server configuration library can export saved names, WSS addresses and server IDs as a new JSON file. Keep it private; it contains connection details but no secret key, device trust, CA file, history or authorization. Open a JSON file to preview; select only new configurations and independently confirm every selected endpoint and unchanged expected ID. Existing/conflicting configurations are skipped in the preview and never overwritten; a conflict at commit rejects the entire selected batch. Import does not connect. This is not a full encrypted backup. History search/order/direction/result filtering is scoped to the selected server; review a past peer only via the current verified device record.

## 14. M9 local support report

Open Session diagnostics from a LAN/routed/file/registration/service or local-diagnostics page, then Collect local snapshot. This reads actual local process/session states and last-reported bounded measurements. It does not start a connection or capture. Show diagnostic report displays selectable JSON; manually copy only if needed, and review before sharing. The report contains no endpoints, IDs, keys, paths, contents, raw errors or grants; it is not automatically saved/sent. Local WSS diagnostics similarly provide the structured report without the endpoint. A missing LAN status suspends new actions and preserves the last-known active disconnect. Clear a finished result after the native worker exits before a fresh preparation.

## 15. M10 first-use and offline release verification

On the home page, Getting started links to explicit platform/runtime diagnostics, self-hosted server review and LAN preparation. Check platform reads capability hints and screen permission status; it does not request permission, start capture or connect. For offline release verification, place the original package plus official RELEASE_BUILD.json and SHA256SUMS.txt in the same folder, then use Preferences → Offline package verification → Choose package. Alpha.2 and the current subsequent desktop preview record schema are supported. Only the chosen package is hashed; the two bounded records are checked for consistency. OS/CPU match is not a runtime compatibility guarantee. Obtain the records independently from the official release page. This does not authenticate the publisher or verify CI jobs online, extract files, execute or install anything. The separate online version checker still verifies downloaded files against official GitHub asset metadata. See M10_DELIVERY.md for developer CLI and exact acceptance evidence.

## 16. M10 installed application self-check

For support or a local package check, run the actual installed main executable with --installation-check followed by one absolute, unused JSON output path. It exits before opening a window, requesting screen permissions or creating a session. The report contains build identity, verified/missing component states and the synthetic media prerequisite result; readiness requires the exact embedded revision and matching component manifest. No existing report is overwritten. Exit 0 means package/runtime prerequisites passed, 1 means not ready or unable to write, 2 means invalid report path/arguments. This is not actual remote control, OS permissions, publisher authentication or physical-device acceptance. See M10_DELIVERY.md for usage.

## 17. M12 download and combined release verification

In Preferences → Version and updates, explicitly check the official GitHub release API. The result shows compatible installer/portable files and the two available release evidence files, with sizes and official SHA-256 digests if supplied. Download in browser opens only an exact advertised asset on the canonical EX Remote release page; the application never downloads, opens or executes an installer itself. Official metadata expires after 15 minutes; refresh before using an expired result. A failed refresh clears the prior native metadata cache.

For a supported alpha release, place the selected installer or portable package, SHA256SUMS.txt and RELEASE_BUILD.json in one directory. Click Verify package + records for that exact package, then select it. The current official metadata must contain hashes for all three files. The verifier checks both record files against those hashes, the strict versioned build/checksum structure, the recorded package name/size/hash against the same metadata and the chosen package bytes. Other five package files do not need to be present. Missing evidence or a digest disables the combined action; individual file verification and the separate local-only offline consistency checker remain available. This is integrity against currently fetched official repository metadata, not publisher-signature verification, a check of every CI job, or proof that an installation is compatible. Results apply only to the selected files at check time; recheck after replacement.

For alpha.1/alpha.2 upgrades, keep the existing exact original filenames. Disconnect all sessions and registration, disable login launch in the old app if enabled, quit, save a configuration-only export if needed, and do not remove the existing data or system credential store. Follow the platform-specific installation instructions. Open the new EX Remote build and inspect its existing device/server records and preferences before initiating a new session. Recheck normal OS permission status and run the installed-application runtime check. Re-enable login launch only by explicit choice. The current public alpha.2 is immutable; new alpha.3 download links do not exist until authorized release publication. Actual OS-level in-place upgrade and physical device acceptance remain pending.

## Official node / 官方节点（alpha.6 candidate）

In the M16 native password-mode client, choose **Official Tokyo node**. No manual WSS address, server ID or private CA file is needed. The built-in profile uses the transitional Tokyo IP endpoint and exact scoped CA; the client still validates TLS, node ID and approved ICE servers. The controller enters the device code/password; the host explicitly enables the locally approved screen/control scope. Opening the app never automatically enables capture or registration. Custom server is available in Advanced server settings. The older alpha.5 desktop release only updated the icon and does not contain this preset. Use the official Releases page to verify the actually published alpha.6 package before installing.

### M17 quick connection / 快速连接

On the Remote control home page, enter the host's 20-character device code. Spaces, grouping hyphens and letter case are normalized; other invalid characters produce an inline error. Choose **View only** or **Remote control**, then continue to the connection form. The code is filled in and the password field receives focus. Enter the current host password and review the requested scope before connecting. The readiness list shows which required fields or approval are still missing. Neither the device code nor password is saved in browser storage by this flow.

The three session tabs support Left/Right arrow keys and Home/End while a tab has focus. Each tab retains its own session status. The session header shows the active state and its own disconnect action; keyboard tab switching does not reconnect or transfer approval to another session. Invitations and custom servers remain available.

首页输入被控端的 20 位设备码，选择查看或远程控制，再填写密码并确认权限。表单显示尚未完成的必填项。会话标签获得焦点后，可用左右方向键及 Home/End 切换；每个会话独立显示状态并可断开。
