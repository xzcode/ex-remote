# M17 — Connection workspace and build recovery

Date: 2026-12-22 (Asia/Kuala_Lumpur). Baseline: `1a5e64dae099bb033786c35595fe1440c228afb2`.

## Scope

This milestone improves the existing native device-code/password workflow and repairs the concrete alpha.6 build failures. It does not change the protocol or introduce a new remote-access capability.

| Work package | Result |
| --- | --- |
| M17.1 Home quick connection | Enter a 20-character device code on the home page, normalize presentation separators/case, choose view or control, and continue to the prefilled password form. Invalid characters stay visible and are rejected. |
| M17.2 Connection readiness | Show missing code/password, host screen/identity, custom-server URL/identity and local approval requirements before connecting. Give ordinary connection states and failures clear labels, and keep a per-session disconnect action at the session header. |
| M17.3 Session navigation | Standard tablist semantics, Left/Right/Home/End navigation and focus movement across three independent sessions. Preserve per-slot state and existing admission/approval behavior. |
| M17.4 Native build repair | Replace the withdrawn font-parser pin with compatible released versions; retry interrupted official GStreamer SDK downloads with a partial file and existing checksum verification. |
| M17.5 Android runtime repair | Use current pinned command-line tools, validate generated AVD target/ABI/image before boot and confirm the actual guest SDK. Retain the modern WebView and framework-stability checks. |

All new desktop messages are provided in the eight existing dictionaries. The new connection flow keeps the code and password in current component memory; no browser-storage persistence or automatic connection is introduced. Existing invitations, custom servers, saved devices and file-transfer workflows remain available.

## Build failure evidence and repairs

### Rust font parser

The previous [native-media run](https://github.com/xzcode/ex-remote/actions/runs/50281123501) failed during dependency resolution because `owned_ttf_parser =0.25.1` was withdrawn. `ab_glyph 0.2.32` also used a field made private in parser 0.25.3. Upstream ab_glyph 0.2.33 uses the supported accessor and requires parser 0.25.3. Both released versions were checked against the official registry and are now pinned together. See [dependency sources and evidence](THIRD_PARTY_REVIEW.md).

A fresh isolated Rust 1.100.1 fixture directly compiled the production `native_text.rs`, `viewer_ui.rs` and `viewport.rs` modules. With `REMOTE_EX_REQUIRE_CJK_FONT=1`, the existing installed-system-font test passed for Chinese, Japanese and Korean at 1×, 2× and 3×. This verifies real glyph rasterization, not the complete media engine or a physical screen session.

### GStreamer SDK downloads

The previous [desktop package run](https://github.com/xzcode/ex-remote/actions/runs/50281123506) failed before compilation: macOS received curl HTTP/2 `PROTOCOL_ERROR`, while Windows received a prematurely ended HTTP response. The two installers now use HTTP/1.1 and bounded retries including partial reads, write `.partial` first, and only move a completed download into place. The same official version 1.26.11 and SHA-256 checks still precede installation. All four official SDK checksum URLs were successfully retrieved during this milestone.

### Android emulator

The previous [mobile run](https://github.com/xzcode/ex-remote/actions/runs/50281123640) passed APK compilation, four ABI libraries and iOS installation/launch, but the modern Android image crashed in SurfaceFlinger before installing the app. It used command-line tools 16.0 and selected Android 36.1. The [runner-images upstream report](https://github.com/actions/runner-images/issues/14484) reproduces the same `hasReadColorBufferDma` failure with old tools that write `target=android-0` for Major.Minor images. Tools 22.0 correct that metadata in the upstream comparison.

The mobile workflow now pins tools 22.0 (`15859902`). The runtime checks its generated target, image path, tag and ABI, then verifies the actual guest SDK. In the first [M17 modern-device run](https://github.com/xzcode/ex-remote/actions/runs/50992885270/job/157430725449), the generated target was correctly `android-36.1`, boot completed in 43 seconds, the same framework process remained stable for all eight checks, and APK installation and native identity/DTLS/media checks passed. The original SurfaceFlinger failure did not recur.

That run then found a separate compatibility problem: the 36.1 image includes WebView 134.0.6998.135 and rejects the required Ed25519 API with `NotSupportedError`. The supported lane correctly failed at its capability probe. The selector now prefers the official ordinary-page-size Android 37.0 image and excludes 36.1 from supported candidates. A [previous actual 37.0 run](https://github.com/xzcode/ex-remote/actions/runs/46152248203/job/141003128111) recorded WebView 145.0.7632.218 and guest SDK 37; Chromium's [shipping notice](https://groups.google.com/a/chromium.org/g/blink-dev/c/T2kriFdjXsg/m/KTXVrIxpAgAJ) places the required API at WebView 137. The fresh [M17 37.0 runtime](https://github.com/xzcode/ex-remote/actions/runs/50996077498/job/157440965678) passed: correct target, 37-second boot, all eight framework-stability observations, SDK 37/release 17, WebView 145.0.7632.218, all capability checks and complete application instrumentation. All framework, capability and application checks remain mandatory.

The first M17 run also passed the [API 26 routed integration](https://github.com/xzcode/ex-remote/actions/runs/50992885270/job/157430725413): an actual emulator and isolated synthetic media host exchanged the approved screen/control session, touch/keyboard/scroll input, release and close. API 26 native/native32, API 27–30 native and API 36 legacy passed as well. These are emulator and synthetic-host results, not physical-device acceptance.

## Validation and service record

- Fresh dependency compilation and real CJK rasterization: passed, one existing required-font test.
- Shell syntax, SDK image-selection and generated-AVD regression checks: passed.
- Vue/TypeScript production build and eight-language dictionary completeness: passed, 626 keys in each of the eight existing dictionaries.
- Playwright against the actual production UI: passed for device-code normalization and prefill, fresh password and consent, custom-server URL/identity requirements, CA changes resetting consent, no draft persistence, session keyboard navigation, eight-language compact layouts, existing navigation and native-only connection refusal. There were no page errors, external requests or WebSockets. Light/dark/gray and compact screenshots were inspected for clipping and horizontal overflow. These checks do not emulate successful native sessions.
- Native Windows/macOS/Linux packages: all eight required desktop workflows passed on `d4546fd6ce6f9656bc8f4be7635cc2644a88eb54`, and the six alpha.6 installer/archive outputs were published with source and package evidence.
- Complete mobile candidate: all 12 jobs passed on follow-up `eae44ef2fc3746aec192b462323694b9388873d4`, including modern Android 37.0, API 26–30 native compatibility, API 26 32-bit and routed integration, API 36 legacy, and iOS 18.6 simulator install/launch/terminate/relaunch. The iOS result is a launch smoke test, not remote-session acceptance.
- Tokyo service check on 2026-12-22: official signaling and TURN systemd units are active/running and enabled. All four existing EX Remote containers are running. From the authorized Seoul host, the committed public CA and IP certificate validation accepted the official HTTPS endpoint; `/healthz` returned HTTP 200 and `ok`. No production configuration, restart or new deployment was performed.

The service check is availability/TLS evidence, not a physical-device control, audio or end-to-end TURN acceptance result.

## Delivery

[Desktop v0.1.0-alpha.6](https://github.com/xzcode/ex-remote/releases/tag/v0.1.0-alpha.6) was published on 2026-12-22 at 15:10:31 (Asia/Kuala_Lumpur), from exact tag target `d4546fd6ce6f9656bc8f4be7635cc2644a88eb54`. The [publisher](https://github.com/xzcode/ex-remote/actions/runs/50997358821) verified all eight source-matched workflows and the six packages against their native build evidence. Release assets contain Windows x64 Setup/ZIP, macOS arm64 DMG/tar.gz, Linux x64 DEB/tar.gz, `RELEASE_BUILD.json` and `SHA256SUMS.txt`. Both evidence files were also downloaded without authentication, returned HTTP 200, matched the GitHub asset digests and agreed on all six package checksums.

The Android image-selection follow-up changes CI and documentation only; desktop application code remains the published M17 code. Its complete mobile acceptance ran on the isolated M17 branch before integration. The following ledger identifies the tested source commits explicitly; documentation closeout does not stand in for a new native build.

| Verification | Source | Result |
| --- | --- | --- |
| [Core](https://github.com/xzcode/ex-remote/actions/runs/50992885276) | `d4546fd6` | Passed |
| [Windows/macOS desktop checks](https://github.com/xzcode/ex-remote/actions/runs/50992885426) | `d4546fd6` | Passed |
| [Native input](https://github.com/xzcode/ex-remote/actions/runs/50992885213) | `d4546fd6` | Passed |
| [Native media](https://github.com/xzcode/ex-remote/actions/runs/50992885232) | `d4546fd6` | Passed, attempt 2 |
| [Windows/macOS packages](https://github.com/xzcode/ex-remote/actions/runs/50992885272) | `d4546fd6` | Passed |
| [Linux X11 and packages](https://github.com/xzcode/ex-remote/actions/runs/50992885211) | `d4546fd6` | Passed |
| [Service container](https://github.com/xzcode/ex-remote/actions/runs/50992885311) | `d4546fd6` | Passed |
| [Workspace visual/interaction checks](https://github.com/xzcode/ex-remote/actions/runs/50992885374) | `d4546fd6` | Passed |
| [Password flow](https://github.com/xzcode/ex-remote/actions/runs/50992885230) and [Web compatibility](https://github.com/xzcode/ex-remote/actions/runs/50992885300) | `d4546fd6` | Passed |
| [Complete mobile candidate](https://github.com/xzcode/ex-remote/actions/runs/50996077498) | `eae44ef2` | Passed, all 12 jobs |

Native media attempt 1 exhausted its 20-minute budget while downloading Ubuntu packages from the runner's Azure mirror, before Rust compilation. Only that failed job was retried; attempt 2 passed the full existing test set. No code or gate was changed for that infrastructure retry.

Android is a separate deliverable. A debug candidate is a development artifact; the unsigned non-debug candidate cannot be installed. Public APK publication still requires the full same-commit mobile run, reviewed dependency distribution and the protected publisher-owned persistent signing configuration. The observed [publisher gate](https://github.com/xzcode/ex-remote/actions/runs/50993230706) had an empty `REVIEWED_SHA` and skipped signing/publication because distribution was not approved for its source. Signing configuration has therefore not been exercised by this milestone. No signing key or approval is invented, and no historical tag or release asset is replaced.

Physical Windows/macOS/Linux and Android/iOS acceptance, publisher signatures/notarization, the friendly service hostname and full license review remain separately tracked work. M17 implementation and automated acceptance must be reported separately from those product-wide requirements.
