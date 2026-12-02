# M11 — EX Remote brand migration and compatibility (2026-12-02)

The repository is now [xzcode/ex-remote](https://github.com/xzcode/ex-remote). Public product name: **EX Remote**. New package and CI artifact prefix: **EX-Remote**. This migration continues M10 delivery rather than introducing new remote permissions.

## Compatibility boundaries

- Keep the established desktop bundle identifier com.xzcode.remoteex, Android/iOS com.remoteex.mobile, executable names, Cargo package names, database schema, existing local preferences, OS credential entries, login-launch identity, environment variables, service paths and recovery directory names. These are compatibility identifiers, not public branding. Do not rename cryptographic domain-separation strings or protocol fixtures.
- Published alpha.1 and alpha.2 assets, checksums, tags and original package names remain immutable. New releases use EX-Remote-*; select the expected prefix from the release tag, never accept another filename as a substitute. Offline release records continue to support the actual alpha.2 schema and new eight-workflow desktop schema.
- New macOS bundles are named EX Remote.app and contain the pinned icon.icns with the unchanged bundle ID. Windows retains the existing version-specific installation root and uninstall registry identity, but changes display name and Start menu shortcut; NSIS uses the pinned installer/uninstaller icon. Linux package and executable paths remain unchanged; its desktop launcher displays EX Remote.
- For an existing installation, disconnect, disable login launch from the old application and quit before installing the new package. Do not delete application data or keychain entries. After reviewing local configuration and identity, enable login launch again only if desired. OS permissions may need re-confirmation. Old and new previews have not been physically upgrade-tested. Since the old updater used a no-redirect policy and old repository URL, manually open the canonical repository Releases page to obtain the renamed build when published. No automatic migration of credentials or authorization.

## Implementation

Display strings, titles, all eight localized desktop/shared controller dictionaries, native viewer, Android/iOS launcher and recovery UI, package and release workflow names, docs and public links are synchronized. Preserve the already approved EX Brand 1.0 source manifest and 15 pinned exports exactly; source product path remote-ex is intentional provenance, not a live repository reference. Android offline asset handling and Web lab/self-hosted HTTPS site now serve only the exact pinned PNG under the existing same-origin policy. Mobile staging validates its SHA-256; the installed native macOS bundle explicitly copies the icon. No arbitrary resource route, network permission, new account or implicit remote connection.

## Acceptance

M10 final c447fc0 passed [workspace](https://github.com/xzcode/ex-remote/actions/runs/46379544462), [Linux X11](https://github.com/xzcode/ex-remote/actions/runs/46379544446), [Windows/macOS installer main-program self-check](https://github.com/xzcode/ex-remote/actions/runs/46379544390), [desktop checks](https://github.com/xzcode/ex-remote/actions/runs/46379544388).

M11.1: canonical repository URLs, branding and new/legacy release names.
M11.2: pinned logo actually delivered through desktop, Web and mobile staging; static asset integrity gate.
M11.3: cross-platform regression and actual user upgrade verification; newest native packages, supported Android runtime, physical devices, signing and license review remain open. No release marker or deployment changed.

Local acceptance: 15/15 pinned asset hashes and canonical link guard; 37/37 desktop-feature library tests including renamed-release selection; 19/19 native Linux desktop tests; 571/571 desktop language keys and eight native mobile dictionaries; independent unchanged protocol vectors; actual built desktop Chromium workspace with decoded logo; actual shared mobile viewer layout 32/32 across eight locales and portrait/landscape sizes. The active viewer hides the decorative logo to preserve fixed live geometry. Isolated HTTPS site test confirms exact PNG bytes and MIME plus unchanged restricted routes; mobile staging config, touch, session-policy, saved connection and transfer/catalog regressions passed. Android/iOS native packaging and real-device upgrade remain CI/physical verification, not a local emulator pass.
