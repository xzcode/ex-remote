# M13 — Android legacy OS compatibility / Android 旧系统兼容

## Product requirement

The Android controller must support older Android operating systems, not merely install on them. Keep the current minimum SDK of 26 (Android 8.0) as the initial product acceptance target; do not raise minSdk to solve a browser-provider problem. Android 8/8.1, 9, 10, 11 and later versions are explicit acceptance targets. Android 6/7 are a subsequent feasibility review, not a supported promise. A platform is supported only when its actual authenticated remote-view/control flow passes. Old OS/vendor security patch limitations remain; no TLS, identity or consent bypass.

The current Java/WebView shell already has minSdk 26. API 36 legacy CI proved install/launch, local PNG and recovery, but its WebView 133 lacks Ed25519 and correctly refuses identity creation and connection. Modern emulator API 36.1 repeatedly fails the system graphics/framework before APK installation. Neither result proves usable old Android remote control. Chrome 138 is the last Chrome release for Android 8/9 according to Google's June 2025 announcement: https://support.google.com/chrome/thread/352616098/sunsetting-chrome-support-for-android-8-0-oreo-and-android-9-0-pie?hl=en. A WebView upgrade remains a transitional option where supported, not our product compatibility strategy.

## Architecture decision

Develop a native outgoing Android controller alongside the existing Web/iOS shared implementation. Reuse the Rust security, rendezvous, protocol, session/input and media components. Do not create a second protocol, replace Ed25519, add a generic JavaScript signing bridge, export private keys into a WebView, allow incoming phone control or request background capture/accessibility permissions. Use the existing application ID com.remoteex.mobile and pinned EX Brand artwork. Do not silently replace an existing Web controller identity or transfer its nonextractable key; a separately approved native identity/enrollment may be necessary.

The Android UI owns explicit local review, foreground lifecycle, visible connection status, surface, touch/keyboard and Stop. Native Rust owns exact WSS URL, TLS certificate chain/hostname, server pin, controller-only registration, reviewed peer pin, one-use request and authenticated Noise route, signed SDP/DTLS/ICE and bounded session lifetime. Only activate input after a verified decoded screen, exact approved control scope and local input activation. Background/Stop/error/rotation must release held input and close the old attempt; no implicit reconnection.

Storage candidate: Android Keystore AES-GCM wrapping of native Rust Ed25519 seed (the wrapping key is nonexportable where supported; the signing seed is software material in trusted native process memory, not a hardware-backed Ed25519 claim). Explicit create/delete, authenticated envelope, private app storage, atomic no-overwrite, strict corruption rejection, zeroization where possible. API 23+ KeyGenParameterSpec and AES/GCM are documented by Android: https://developer.android.com/reference/android/security/keystore/KeyGenParameterSpec. Native vault, JNI and actual ABI packaging still require implementation and review. No device secret may appear in logs, WebView or an exported profile.

Media candidate: reuse the existing GStreamer WebRTC pipeline with an Android native surface, rather than shipping an obsolete browser engine. Official GStreamer Android SDK 1.26 supports API 21+ for armv7/arm64/x86/x86_64 per https://gstreamer.freedesktop.org/download/; this is a library target, not proof of EX Remote compatibility. Evaluate current maintained Android builds, software decode on low-end devices, VP8/data channel, native input mapping, lifecycle and third-party distribution before selecting packaging. Keep native runtime separate from desktop package acceptance. Android ABI targets: armeabi-v7a, arm64-v8a, x86_64 for tests; assess x86 if needed. Use build-time min SDK/ABI checks, not device model guessing.

## Milestones and exit gates

| ID | Work | Exit condition |
|---|---|---|
| M13.1 | Native controller route foundation | Reuse native security and WSS; explicit local reviewed pins, exact grant, controller-only registration, mutual Noise authentication and disconnect; native integration test |
| M13.2 | Android NDK/JNI and private identity | Actual native libraries link for Android 26 ARM32/ARM64 and emulator ABI; bounded JNI API, authenticated vault, no secret export, explicit identity setup and deletion, no auto enrollment |
| M13.3 | Native media receive + input UI | Approved host route, exact signed SDP and actual DTLS peer verification, VP8 decoded native Surface, view/control with local input activation, release on Stop/background; no new remote permissions |
| M13.4 | Old OS + 32-bit acceptance | API 26/28/29/30 and current OS tests, actual native install/launch and authorized host view/control; physical ARM32/ARM64 and low-memory/rotation/network interruption checks. Unsupported/emulator failure remains an explicit blocker |
| M13.5 | Migration and delivery | Reviewed identity migration/enrollment, eight languages/themes, Android native distribution/license/runtime review; independently authorized release |

## M13.1 initial implementation

crates/rendezvous-client/src/mobile_controller.rs implements a consumed one-shot ReviewedController and MobileProfile (1/2/22/23), using the existing OutgoingPairing, Connection::register_controller_with_roots and RouteCipher::establish. It accepts only a confirmed canonical pinned WSS endpoint, valid independently verified host public key and exact local identity, generates a fresh nonce and rejects altered identity/target/grant. The overall attempt and review are bounded; drop/cancel does not retry. AuthenticatedControllerRoute is an intermediate Rust-only object with explicit Close or a handoff to the future trusted Rust media owner. It does not establish media, grant input or sign arbitrary JS data. There is no Android JNI, native vault, APK wiring or rendering in this first batch.

Actual local Linux Rust tests: rendezvous-client 5/5; signaling WSS integration 9/9, including a real localhost TLS server, native controller-only registration, explicitly approved exact host grant, both Ed25519 Noise proofs and route closure. These tests exercise the actual native protocol but are not an Android OS/ABI or physical screen/input test. The old WebView path and refusal policy remain unchanged until native runtime is ready. No NDK/SDK available in this local workspace; no claim of Android package support beyond the prior existing evidence.

M12 previously validated update/download work was committed as e7ad8b945d6ecfde87ad745e11769aa38edaa872 after exact staged-tree verification. Desktop preview publication and M12 cross-platform CI remain separate; no change to the alpha.2 release marker.
