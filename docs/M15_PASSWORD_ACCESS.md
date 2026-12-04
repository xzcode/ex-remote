# M15 — Accountless ID + password / 免账号 ID + 密码连接

## Product requirement (owner direction 2026-12-04)

The default public service must allow ordinary users to connect without an
account, an operator-created device record, an IP whitelist or a manual
exchange of full peer public keys. Both applications still own stable
cryptographic device identities. The controller enters the target device ID
and the password set on the controlled device. A locally enabled password
access policy supplies advance approval for the configured scope; the
controller need not obtain a fresh human click for every such session.
No bypass of OS Screen Recording, Accessibility, desktop portal, lock-screen
or similar platform permission checks. A visible local enabled/connected
state, Stop, password rotation and disabling access are mandatory.

The M14 management account database is for administrators/operators, not
an end-user sign-in requirement. Existing enrolled/pinned mode remains a
private deployment option. A public password service is not an anonymous
open relay and must not trust server-supplied peer identity as authority.

## Implementation design

- M15.1: stable local device identity and user-facing device code. Keep the
  full SHA-256 fingerprint on wire initially; a friendly grouped ID/alias
  must have an explicit collision-safe resolution scheme. Never truncate a
  peer pin silently or claim a short numeric ID is proof of identity.
- M15.2: host-local password record, password-authenticated key exchange
  (OPAQUE), and one-shot route-bound proof. The controlled device is the
  OPAQUE server; the rendezvous/management server never receives the
  plaintext password or local password record. Password creation/rotation
  occurs locally. Use a long random temporary password or a user-defined
  personal password; both are separate from the operator's dashboard
  password. No default/reused password; no automatic password-mode enable.
- M15.3: explicit public accountless signaling mode, real TLS trust, signed
  device proof, source/target rate limits, bounded online presence and abuse
  controls. Preserve the existing enrolled mode, do not remove TLS or
  automatically fall back to it. Host-local attempt budgets must survive
  controller reconnects and changing device IDs. TURN quotas and public
  relay abuse protections are independent of client authentication.
- M15.4: typed native password route negotiation. An authenticated password
  channel is distinct from the old independently pinned/manual mode. Bind
  the selected full host identity, controller signing identity, server ID,
  session/nonces, precise permission scope and actual Noise handshake to
  the PAKE transcript. Both endpoints must complete authentication; consume
  its derived key to authenticate/bind media negotiation. No SDP/ICE grant,
  capture, input activation or TURN allocation before the applicable gates.
  Keep the existing signed SDP/DTLS and input-release checks; fail closed
  on old peer/downgrade, changed binding, wrong password, timeout or local
  cancellation. Initial scope only desktop view/control, not file, clipboard,
  power, incoming phone control, or automatic OS elevation.
- M15.5: desktop host enable/disable and password setup/rotation, ID/password
  connection dialog, visible status, local revoke, OS credential protection,
  same-device ID after restart, no password in URLs, logs, command line,
  histories, process environments or browser storage. Implement platform
  storage on supported OSs before persistent password access is offered.
- M15.6: native cross-platform builds, browser/mobile compatibility as separate
  subsequent gates, two actual independently hosted devices, wrong-password/
  replay/rate-limit/rotation/cancellation and direct/forced TURN acceptance,
  and deployment of an explicitly reviewed public configuration.

## M15 initial offline authentication candidate

New separate Rust workspace crate `remote-ex-password-auth`. Uses pinned
`opaque-ke=4.0.1` with Ristretto255/3DH, SHA-512 and Argon2; see
https://docs.rs/opaque-ke/4.0.1/opaque_ke/ and RFC 9807:
https://www.rfc-editor.org/rfc/rfc9807.html. Upstream documents a historical
2021 independent audit of an earlier version; that is NOT an audit of
4.0.1 or this product composition. The alternative SPAKE2 crate 0.4.0
explicitly warns of timing and audit limitations; do not select it blindly
for a long-lived password service.

The candidate creates an OPAQUE setup and password record entirely inside
the local controlled-device process, then exercises serialized bounded
request/response/finalization and explicit host-finished confirmation. The
route context includes selected host fingerprint, both signing keys,
server ID, route session/nonces, scope/profile, relay mode and actual Noise
handshake hash. A separate HKDF-derived key is returned only after the
appropriate side finishes. No plain password comparison on the rendezvous
server. A local sliding-window attempt-budget helper is also provided.
The new crate is currently an offline candidate: it has no network listener,
desktop bridge, persistent verifier storage, password-mode signaling owner,
or media control path. It is not yet wired to RouteCipher or a public
admission setting. CI must execute correct/wrong password, context mismatch,
replay/rotation, missing confirmation and rate-limiting tests.

Do not switch the deployed Tokyo node to unrestricted public registration
or remove its enrollment requirement until the native password flow and
abuse controls pass. The presently deployed version remains M14 d61904a,
with public TURN already validated and the public WSS profile staged.
This source branch starts from the tested M14 branch; merge the newer brand
changes deliberately, not by replacing master or existing release tags.

## M15 native accountless transport candidate

Source introduces explicit `REMOTE_EX_ADMISSION=accountless-password` (native WSS only, mutually exclusive with enrollment; legacy registration refused). New domain-separated signed password registration, actual socket-source admission budget (16 concurrent/30 starts per minute, bounded 4096 entries), exact online 80-bit fingerprint-prefix resolution with ambiguity refusal, and target budget (5 attempts per minute across controller reconnects). Both clients run OPAQUE within the existing signed Noise route, derive a fresh password-bound HMAC key for every subsequent encrypted signaling record, and confirm both endpoints before the server's ICE/lease gate. The server cannot attest PAKE correctness itself; two colluding clients could request relay credentials, so this is not yet a safe unmetered public relay service. No production opt-in before abuse/capacity review. Core password host/controller helpers use the ordinary signed SDP pairing owner only after password authentication. The new real localhost TLS fixture verifies success, wrong-password failure, legacy refusal, bound records, ICE and closure. This is not physical desktop capture or a public deployment.

## Desktop integration candidate

A separate supervised desktop password entry point accepts the exact locally reviewed view/control scope and a 12–256-byte password, never through process arguments or environment. The native child registers with the password admission domain, authenticates the peer through the PAKE-bound route, and only then enters the existing media owner. The desktop UI offers the grouped 20-character code, custom/random password, show/hide, and explicit local scope activation. Host activation is currently one visible attempt with a five-minute wait, not persistent unattended service. Windows/macOS stable host code uses the existing explicitly approved OS identity vault; Linux remains temporary. Password/verifier storage across restarts, mobile native UI wiring, cross-platform runtime and public deployment remain open. New CI results required.

## Android native controller candidate

The existing native Android controller may now select ID/password instead of a full peer key. The explicitly reviewed target code and password are passed only into the existing bounded native JNI review request; the Java byte buffer is cleared after dispatch/cancellation and the Rust password is zeroizing. Java/VM temporary immutable string copies cannot be guaranteed erased. The existing independent WSS trust, ICE review, signed media, foreground/DTLS/input activation and disconnect gates remain unchanged. No password mode on the old shared Web/iOS WebView path. Android native ABI/runtime CI remains pending.

## M15.6 native acceptance candidate

Added an isolated Xvfb actual-screen view fixture using the product Linux native sidecar, accountless TLS signaling, random local-only password and the host's derived device code. It exercises direct ICE and forced local TURN. Both peers receive setup through local stdin; there is no independently exchanged peer key or operator-created device record. Existing legacy fixtures remain. The new acceptance tests are required CI gates, not evidence of a pass until completed. Android password labels are corrected for each locale.

## Local credential lifecycle candidate

The desktop host uses the primary stable identity. Windows/macOS use the existing OS vault, Linux a dedicated owned 0700 directory with 0600 atomic files, no symlinks/hard links and file locking. Linux files are not encrypted at rest. The password record is OPAQUE setup plus registration record, versioned and bound to the exact full host fingerprint and configured server ID; it is sensitive even though no plaintext password is stored. Temporary/custom, save-or-replace, reuse, and delete are explicit local actions. A local child receives the versioned verifier through a bounded private pipe, validates identity/server again, and retains exact display geometry/name scope. Saving is not enabling remote access; reuse requires a new visible authorization. Temporary CLI X11 fixtures remain available only with explicit supervisor setup. No release or server rollout yet.

## Repeated visible host access candidate

The local password host may explicitly enable repeated waiting while the desktop application remains running. The supervisor retains only the scoped encoded OPAQUE record in zeroizing memory; the same stable identity, server, display and view/control scope are reused. It re-arms after a successful authenticated route with observed input release, or after a clean pre-auth refusal/idle expiry and bounded cooldown. Pre-auth failures wait at least 12 seconds; idle renewal is after 900 seconds with a brief reconnect. Any local stop, child error after password authentication, unconfirmed release, or lifecycle/permission guard failure terminates the service; no hidden login/boot activation is introduced. The existing media session leases (30 seconds default, up to 300 seconds with the extended profile) are not extended by this waiting option. Unit tests exercise the supervisor's rearm predicate, and the real TLS fixture restores the local record before authenticating. New CI gates remain necessary; do not describe this candidate as physical cross-platform acceptance.

## Remove the development screen-session duration cap (owner request)

Routed native screen view/control no longer terminates after 30/300 seconds; the desktop supervisor keeps bounded setup and operation deadlines but not a connected screen deadline. Android native live view/control likewise retains per-step setup deadlines, foreground cancellation and live watchdogs without an absolute duration cap. The signed profiles still distinguish adaptive-quality behavior, not a product time limit. The signaling server keeps a bounded negotiation window and enters renewable liveness only after both exact encrypted route members obtain ICE and send fresh application heartbeats; password mode also requires both password-ready markers. An established route expires when either peer is silent for 35 seconds, cannot be renewed by a third connection, and closes on disconnect. Initial TURN REST credentials remain short-lived; established coturn allocations are refreshed by the ICE stack, not replaced with permanent credentials. A lost allocation requires a new explicitly authenticated connection. Real X11 CI adds a 435-second forced-relay acceptance and explicitly closes the controller instead of depending on the old timer. This is a candidate until CI passes. Existing bounded diagnostics, file/power actions and separately approved expiring host policies retain their own scopes.

Web/iOS foreground controller now uses elapsed time rather than a countdown. Long-session history is no longer truncated to the previous cap. The macOS routed A/V helper retains its startup watchdog and parent consent pipe but no fixed live-audio timeout. Adaptive-quality options no longer advertise a duration extension. Standalone audio/clipboard/LAN diagnostic scopes are unchanged. The public node must not be upgraded until the new renewable-liveness and relay acceptance gates are verified.

## Legacy private LAN duration parity

Real manually approved LAN view/control now also drops the encrypted socket's 110-second negotiation deadline only after signed SDP, actual DTLS and reciprocal readiness. Every encrypted record retains its five-second I/O budget, no plaintext path gains unlimited setup, synthetic diagnostics retain bounded rounds, and the live local supervisor no longer expires a connected screen session. View-only LAN handles explicit peer Finished and acknowledges the closed capture gate; control retains STOP/ACK and input release. The real host also uses the native console/suspend watcher, display geometry and ordinary OS permission checks. An isolated Xvfb LAN fixture now holds the real screen for 125 seconds before explicit disconnect. All eight desktop dictionaries describe actual live duration instead of old countdown wording. CI acceptance remains required.

## Desktop preview preparation

Preserve the independently approved EX Brand v2.4 assets from master, with pinned source commit and SHA-256 validation. The desktop preview does not enable or deploy an open public service. Existing publisher checks and exact-commit package evidence are mandatory. Android and iOS packages remain outside this distribution; browser/iOS password admission, physical-device and long-duration acceptance across all clients, and public-service abuse controls still need completion.
