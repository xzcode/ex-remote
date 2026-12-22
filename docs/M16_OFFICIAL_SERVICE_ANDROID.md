# Official default service and Android distribution candidate

## Official native node
The product profile in `crates/rendezvous-client/official-service.json` is the
single public configuration for desktop and Android. It uses the operator's
existing Tokyo public IPv4, independently verified server ID, approved
STUN/TURN URLs and a bundled **public CA certificate**, never its private key.
Only the exact WSS URL + application ID selects that root; explicit custom
roots replace it, and no custom endpoint inherits the official root. TLS IP
validation is still mandatory. The official connection uses the already
authenticated native password mode. No registration/capture begins merely
on launching the app. The user must explicitly enable the host scope.
Custom servers, manual pinned modes, and unsupported profiles stay separate.

This is a transitional IP profile. The official native-password instance was
deployed on December 4 as recorded below, separately from the private M14
instance. The published alpha.5 clients predate this default preset; the
published alpha.6 desktop packages include it. Use an approved hostname and matching certificate
in a future manifest update. The private admin listener remains separate,
and TLS certificate/IP validation is mandatory. Full cross-site physical
screen/control acceptance is still pending.

## Android publication
The mobile workflow builds both the existing installable debug test candidate
and a separate non-debuggable unsigned universal release candidate (four ABIs,
minSdk 26). The unsigned artifact is **not installable** and is not a public
release. The new Android publisher appends APK and its own evidence/checksums
to an existing exact-commit desktop preview only when all of these are true:

- The release marker explicitly requests `"android": true`.
- The full same-commit mobile candidate workflow succeeds, including the
  actual modern WebView capability and emulator runtime checks. M17 records
  the repaired toolchain/image selection and its complete mobile acceptance.
- The operator has completed exact WebRTC SDK/NOTICE and all APK dependency
  distribution review (use `scripts/review-android-webrtc.py`), included
  applicable notices in the distributable source/assets, and sets the repo
  variable `EX_REMOTE_ANDROID_DISTRIBUTION_APPROVED_SHA` to that exact commit.
- A protected GitHub environment `android-release` supplies the persistent
  signing keystore and four secrets `EX_REMOTE_ANDROID_KEYSTORE_BASE64`,
  `EX_REMOTE_ANDROID_STORE_PASSWORD`, `EX_REMOTE_ANDROID_KEY_PASSWORD`,
  `EX_REMOTE_ANDROID_KEY_ALIAS`; its variable
  `EX_REMOTE_ANDROID_CERT_SHA256` is the independently verified lowercase
  64-hex signing certificate fingerprint. Configure secrets directly in
  GitHub, never in source, chat, artifacts, or workflow logs.

The signer verifies package identity, API bounds, INTERNET-only permissions,
four ABI libraries, unsigned byte hash, the unchanged signed APK payload,
alignment and expected signer. The isolated publisher has only the required
write permission and rejects existing APK/evidence assets. It cannot overwrite
desktop files or tag pointers. Current Android alpha.4 debug artifacts remain
development candidates; no public APK has been added to that historical release.

This workflow is intentionally not activated for an existing release.
The next reviewed alpha preview may request Android distribution once these
gates, the official service rollout, and new runtime acceptance are ready.

First official Android connection creates the device identity only after the existing explicit review dialog is approved; subsequent sessions reuse it. Unreadable or partially created credentials are never silently replaced. Merely opening the official setup form does not create an identity or register a device.

## Tokyo operator deployment record — 2026-12-04

The official IPv4 WSS service now runs as a distinct native-password instance
of alpha.4 server source `8a6814b30fc39b575a39740f82850a14f9db95c5`.
The prior private M14 loopback signaling and operator HTTP management remain
unchanged. The official service is enabled in systemd as
`ex-remote-official.service`, with the dedicated `compose.official.yml`,
`config/signaling.official.env`, and private `official-metrics` directory
under `/opt/ex-remote`. The private admin port is not public.
The official public leaf uses the already validated IP SAN and pinned CA.
The friendly DNS name is not yet configured; the IP preset is transitional.

The existing coturn instance now has an additional persistent, narrowly
scoped UID/source-port firewall chain `EX_REMOTE_TURN_OFFICIAL`. Outbound
relay UDP may go only to the same node's public/private address and relay
ports 49160–49259; direct P2P still uses the client's normal ICE path.
Both participants can use allocations on this node. This deliberately
does not support arbitrary public UDP forwarding or mixed third-party
TURN relay destinations. The existing IPv6/private/metadata guard and
allocation/bandwidth quotas remain. Two real allocations using the
public advertised addresses exchanged data before and after the new
rule; the arbitrary external-destination test incremented the reject
counter. The service drop-in reapplies the restriction on restart.

Verified: isolated WSS registration, exact short-code resolution, host
refusal, pre-auth ICE refusal, legacy-registration rejection and
source-slot limiting; public IPv4 TLS and signed accountless registration
from independently authorized Seoul and Shanghai hosts. The first
combined external request test did not finish before the test host
timed out; do not report a full cross-site session acceptance. No
physical-device control/audio test was completed. Live official health
and private health both passed after activation. The desktop and Android
preset remains on the M16 branch, not in the published alpha.4 clients.
Android release artifacts, distribution approval and persistent publisher
signing are still separate gates; no Android release asset was uploaded.

## Android upstream NOTICE evidence

The original WebRTC 150.7871.04 Actions archive and unsigned APK were downloaded and verified. All four packaged WebRTC native libraries match the original AAR byte-for-byte by SHA-256. The exact upstream NOTICE and VERSIONS are now included as Android assets and validated during build and release evidence. Full dependency and distribution approval still requires the remaining Rust/WASM, Java, codec and applicable terms review; no signing key or public APK has been issued by this change.

The Android build additionally exercises the exact release signing/verification path with a fresh disposable CI-only key, checking signer fingerprint, alignment and unchanged APK payload. That key and signed smoke APK are deleted at the end of the step, never uploaded. This tests the mechanism without treating the test key as a publisher credential. The protected release environment still needs the owner's persistent signing configuration and distribution approval.

## Integration with the current desktop release — 2026-12-18

The separately published alpha.5 commit `99af6a2fe5e37e6bb8ea30a08397329772f0861e` contains the approved EX Brand V2.6 icon but not the M16 default service changes. Preserve all its exact image blobs, brand-check script and historical release notes. The next candidate is alpha.6, with Android versionCode 6. Update the mobile staging logo hash to the same V2.6 asset. The previous full mobile run 47350461309 passed all four ABI libraries, APK builds including exact upstream NOTICE and the non-debug disposable-key signing smoke, iOS offline simulator, API 26/27/28/29/30/36 legacy and API 26 routed integration; the one modern WebView job failed in surfaceflinger before APK installation. Do not treat that failure as an application regression or a passed test. The next candidate tries the official lavapipe graphics backend without suppressing the existing framework or WebView gates. No private signing key or distribution approval is committed. Official M15 Tokyo health was independently rechecked on December 18; the existing IP/TLS preset remains transitional until DNS is configured.

## alpha.6 release request

Keep the eight existing exact-source desktop release gates. The release marker requests Android as a separate, gated addition, not as an already available package. The mobile workflow is also triggered by a marker-only retry. The Android APK evidence records the manifest versionCode and versionName; the publisher verifies they correspond to the requested tag before signing. Desktop downloads remain independently verifiable. The previous disposable-key smoke signed the non-debug candidate and verified unchanged payload, alignment and signer fingerprint, so no permanent test key is needed. A real publisher-owned signing credential and exact-commit distribution approval still must be configured in the protected GitHub environment; do not send keys or passwords in chat. All native Android/iOS and modern WebView acceptance requirements remain unchanged.

## alpha.6 attempt 2 build repair — 2026-12-18

The first master release candidate (95c1ac9) did not publish. Windows native capture/control, Linux X11 and real X11 Web tests resolved owned_ttf_parser 0.25.3, whose private PreParsedSubtables::face broke ab_glyph 0.2.32 with E0616. The earlier successful M16 X11 run 47289222490 used owned_ttf_parser 0.25.1. Pin that exact pair for both native feature sets. The approved V2.6 PNG is 263962 bytes, 1818 bytes over the old 256 KiB guard. Use the exact approved size and existing SHA-256, and test changed, truncated and oversized PNGs. No global asset bound, content policy, symlink or hash validation is weakened. The iOS candidate built and installed successfully, but simctl first launch exceeded its 60-second limit on the runner; increase only that launch deadline to 150 seconds and adjust the bounded simulator step/job budget. Actual PID liveness, terminate and relaunch checks remain required. The modern Android lavapipe lane still needs runtime evidence because the earlier build stopped at the asset validation stage. Preserve all eight desktop publication gates, exact-commit mobile checks and independent persistent publisher-signing/distribution approval. Retry the unpublished tag with marker attempt 2; do not modify an existing release.
