# M7 delivery and acceptance — 2026-11-30

## Verified baseline (separate exact revisions)

| Work package | Latest recorded passing evidence | Remaining scope |
|---|---|---|
| Desktop theme, file catalog and native renderer | [a27a6b7 desktop development builds](https://github.com/xzcode/ex-remote/actions/runs/46224284130), [X11](https://github.com/xzcode/ex-remote/actions/runs/46224284121) | Physical Windows/macOS/Linux sessions and installer use |
| Transfer task and three independent routed summaries | [17b18c5 desktop checks](https://github.com/xzcode/ex-remote/actions/runs/46330122105), [workspace](https://github.com/xzcode/ex-remote/actions/runs/46330122021), [Linux X11](https://github.com/xzcode/ex-remote/actions/runs/46330122090) | Physical multi-session and transfer task end-to-end UI |
| Responsive mobile, touch modes, keyboard, local zoom, history, eight languages | [2794583 complete Web lab](https://github.com/xzcode/ex-remote/actions/runs/46331884044), [WebKit receiver](https://github.com/xzcode/ex-remote/actions/runs/46331884134) | Physical Android/iOS, actual device input and cross-network |
| Native mobile failure recovery | [f1dfa0f Android build](https://github.com/xzcode/ex-remote/actions/runs/46336513086) | Android runtime lanes did not start; iOS 18.6 install/launch/relaunch passed (launch smoke only) |
| Desktop alpha.3 publication | Prepared notes and expanded gate; **not published** | Explicit owner release request, eight same-commit workflows, six packages plus evidence/checksums |

## Mobile blocker

On f1dfa0f both Android emulator lanes exited 127 before the AVD boot: qemu-system-x86_64 could not load libpulse.so.0. The debug APK and instrumentation APK built. Install libpulse0 in the disposable Ubuntu runtime runner and rerun; the previously observed modern graphics assertion and actual legacy/supported recovery checks remain unverified. The iOS 18.6 iPhone 16 simulator on macOS 15 passed sustained application-service readiness, installation, first launch, terminate and relaunch in the same workflow. This is an offline shell launch smoke, not a physical iPhone or WKWebView remote session test. Do not count an environment failure as an app failure or a compatibility pass.

## Desktop release scope

The draft notes and release-gate preparation do not request a publication. Future desktop previews have eight exact-revision checks, including workspace visuals; no weakened gates and no Android/iOS assets. No public signaling deployment. Source-based M7 product changes have been implemented in batches, but this record does not close physical-device, native mobile runtime, signing, license, or unsupported-platform gates. A development package is not a published release.

## Next work

- Finish exact-candidate desktop package checks; publish only after explicit approval.
- Independently complete Android supported-provider and iOS shell recovery acceptance, then authorized device/media/input sessions.
- M8 candidate: practical connection diagnostics, session and transfer usability and real-device acceptance; define each feature against actual protocol support rather than claiming unrestricted remote access.
