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

This is a transitional IP profile, not confirmation of a live service.
`remote.ex-zone.com` currently has no DNS record and the existing production
node is still M14. Prepare M15 separately; before enabling public registration
verify TLS, exact node identity, rate limiting, peer denial and real relay
behavior; confirm operator-approved public relay capacity/abuse policy.
Use the approved hostname and matching certificate in a future manifest update.
Do not expose the admin listener or change trust to accept unverified TLS.

## Android publication
The mobile workflow builds both the existing installable debug test candidate
and a separate non-debuggable unsigned universal release candidate (four ABIs,
minSdk 26). The unsigned artifact is **not installable** and is not a public
release. The new Android publisher appends APK and its own evidence/checksums
to an existing exact-commit desktop preview only when all of these are true:

- The release marker explicitly requests `"android": true`.
- The full same-commit mobile candidate workflow succeeds. Modern emulator
  framework failure remains a real blocker, not silently excluded.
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
