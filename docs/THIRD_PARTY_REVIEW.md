# Third-party distribution review (M5)
 
Status: **incomplete**. A public repository, a package checksum, an ad-hoc signed app and CI success do not establish license compliance or a publisher signature. The project owner has not selected a final project license. No project LICENSE is added by this batch.

## Package evidence
Each current native development workflow writes DEPENDENCIES.json from the actual resolved Cargo and npm lockfiles. In addition to names, versions and available hashes, the new inventory records declared license expressions from corresponding local Cargo registry manifests and the npm lockfile/installed manifest. Missing, uncached, conflicting or local-project declarations are explicitly marked. File-only metadata records presence, not the file path or an inferred license. The inventory includes development and non-target packages; it is not a binary composition SBOM or evidence of which code was linked. It does not download license data.

Review flags: declared_review_pending, copyleft_or_reciprocal_review, special_terms_review, missing_or_file_only. These are triage hints only: expressions containing OR/AND, exceptions and license files require human review. The publisher checks evidence consistency but does not claim legal review passed.

## Newly used libraries and fonts
- fontdb 0.23.0: https://docs.rs/fontdb/0.23.0/fontdb/struct.Database.html ; system-installed font discovery.
- ab_glyph 0.2.33: https://docs.rs/crate/ab_glyph/0.2.33 ; rasterization of fixed local UI labels. Upstream declares Apache-2.0: https://github.com/alexheretic/ab-glyph .
- owned_ttf_parser 0.25.3: https://docs.rs/crate/owned_ttf_parser/0.25.3 ; the explicitly pinned font parser used by ab_glyph. Upstream declares Apache-2.0: https://github.com/alexheretic/owned-ttf-parser . Preserve applicable license/notice attribution when distributing these libraries; complete target-specific distribution review remains pending.
- Fonts are read on the user's device only; no fonts are embedded, copied into packages, downloaded by the app, transmitted or redistributed. Linux CI installs distribution Noto CJK fonts in its disposable runner to validate native labels.
- GStreamer official runtime is still external; source code, plugin/linking and codec obligations remain a separate review. Do not bundle official or third-party runtime installers until redistribution rights and notices have been reviewed.
- Other notable libraries include Tauri, Vue, Winit, Softbuffer, Rustls, XCap, Ashpd, Reqwest, Rfd, cap-std, coturn (separate service), and SQLite. Verify actual resolved licenses rather than assuming a top-level repository license covers dependencies.

## Before stable distribution
1. Owner chooses project license and publication terms.
2. Generate target-specific binary SBOM and review actual statically/dynamically linked code, OS/runtime components, fonts and encoder patents.
3. Collect required license texts, notices, attribution and source/offer obligations. Review build tool distributions separately. Record exceptions and legal decisions.
4. Review source/lockfile reproducibility, vulnerability findings, platform signing/notarization, signed update trust and rollback handling. Do not ship secrets or automatic update signing keys.
5. Complete authorized real-device install/session acceptance and deployment review.

An alpha candidate is still experimental, not proof of completed distribution review.

## M17 font dependency compatibility repair (2026-12-22)

The official registry marks owned_ttf_parser 0.25.1 as withdrawn, so the previous exact pin prevents fresh media-workspace dependency resolution even when font features are disabled. Use the non-withdrawn pair ab_glyph 0.2.33 and owned_ttf_parser 0.25.3. The [ab_glyph changelog](https://github.com/alexheretic/ab-glyph/blob/main/glyph/CHANGELOG.md) raises the parser minimum to 0.25.3. The [parser changelog](https://github.com/alexheretic/owned-ttf-parser/blob/main/CHANGELOG.md) records the removal of unsafe public field access and the new `face()` accessor. Both dependencies remain optional and share the existing native-viewer feature gates. No font files are added. The existing required-system-CJK fixture remains the runtime acceptance check; registry availability and a dependency declaration change alone do not establish native rendering success.

Local validation on Linux with Rust 1.100.1: a disposable, isolated Cargo test crate resolved the three exact font dependencies from crates.io and compiled the unchanged production `native_text.rs`, `viewer_ui.rs` and `viewport.rs` modules by path. With `REMOTE_EX_REQUIRE_CJK_FONT=1`, the existing `installed_cjk_font_fixture` passed (1 test, 0 failures), using installed Noto CJK fonts for Chinese, Japanese and Korean at scales 1, 2 and 3 and requiring nonempty raster output. This confirms font parsing/rasterization with the upgraded pair; full GStreamer/platform builds and real remote sessions remain separate CI/device acceptance items.


## M6 browser lab candidate

The isolated apps/web/crypto crate selects Snow 0.10.0's existing NN primitive features (https://docs.rs/crate/snow/0.10.0/features), wasm-bindgen 0.2.106 (https://crates.io/crates/wasm-bindgen), and JS entropy features for getrandom 0.2 and 0.3 (https://docs.rs/getrandom/0.3.4/getrandom/#webassembly-support). Browser WebCrypto generates non-extractable ephemeral fixture signing keys. Playwright 1.56.1/Chromium are CI tooling only; neither browser nor native fixture executable is bundled. Review resolved package graph, notices and WASM distribution obligations before public product release. No audited browser cryptography claim.

## M13 Android native libwebrtc candidate

The native candidate stages io.github.webrtc-sdk:android:150.7871.04 from Maven Central with exact SHA-256 `1872dda4e3bf7d6ea6f7c6e11861332081c57081a1e62fc82fab72415c69c84c`. The actual inspected AAR declares Android API 21 and includes classes.jar and libjingle_peerconnection_so.so for armeabi-v7a, arm64-v8a, x86 and x86_64. The AAR did not contain LICENSE/third-party notice entries. The published POM declares BSD-3-Clause, while the wrapper repository's current LICENSE is MIT (Copyright 2023 WebRTC SDKs). These are separate provenance observations, not a complete binary license determination. Sources: https://repo.maven.apache.org/maven2/io/github/webrtc-sdk/android/150.7871.04/android-150.7871.04.pom and https://github.com/webrtc-sdk/android . Record the exact upstream source revision, WebRTC and bundled codec/crypto third-party notices, applicable patent/license terms and binary composition before a distributable release. Current use is the development candidate and device-validation workflow only; distribution review remains incomplete. No project license is selected here.


### M13 exact Android SDK build provenance (2026-12-03)

The pinned Maven artifact remains 150.7871.04; no SDK update is selected in this review. Upstream public release and job evidence, checked by exact tag/commit and workflow run:

| Component | Verified upstream record |
|---|---|
| Android publish repository | [v150.7871.04](https://github.com/webrtc-sdk/android/releases/tag/v150.7871.04), commit `1d6a68a74162d3f218f9681d49c6b5eef8f02800`, published 2026-10-23 06:46:55 UTC |
| Original unprefixed AAR | `libwebrtc.aar`, SHA-256 `f15e6bf94c1cbb9d6defaa95f04d1ae16b84e897f584032781091022d8366e30` |
| Actual Android release fetch | [run 39913434661, job 120281448260](https://github.com/webrtc-sdk/android/actions/runs/39913434661/job/120281448260) explicitly fetched `webrtc.android.tar.gz` from build run 39894397638 |
| Build repository | [m150.7871.04](https://github.com/webrtc-sdk/webrtc-build/tree/717ec1dc5a94389d691e09cccaf3d7b3364fb4b7), commit `717ec1dc5a94389d691e09cccaf3d7b3364fb4b7` |
| Actual Android builder | [run 39894397638, job 120282077021](https://github.com/webrtc-sdk/webrtc-build/actions/runs/39894397638/job/120282077021) checked out `a545de45259b47dfac5f3635863e47cb601f1bb2`, consistent with its `build/VERSION`. Original repository now redirects to [livekit/libwebrtc](https://github.com/livekit/libwebrtc/commit/a545de45259b47dfac5f3635863e47cb601f1bb2) |
| Exact upstream build artifact | [artifact 12477894989](https://github.com/webrtc-sdk/webrtc-build/actions/runs/39894397638/artifacts/12477894989), ZIP 230458302 bytes, digest `4890990088d09d7a3f5178763b4a2f0827690d6f5ed46bda68daedacec24f1d2`, reported unexpired at review |
| Notice generation | Actual build log invoked `generate_licenses.py` over the Android native API, AAR/JNI, libc++ and all four ABI output trees; the pinned packaging script renames the result to `webrtc/NOTICE` and includes `webrtc/VERSIONS` and `webrtc/aar/libwebrtc.aar` |
| Maven packaging | [downloadAar.sh at publish commit](https://github.com/webrtc-sdk/android/blob/1d6a68a74162d3f218f9681d49c6b5eef8f02800/downloadAar.sh) downloads the release AAR and runs a Java class-version adjustment to target Java 17; the release AAR and Maven AAR have different whole-archive hashes, so equivalence must be checked at the native-library level |

The Maven POM says BSD-3-Clause; the publish repository's pinned LICENSE is MIT. Neither alone covers all bundled libraries. The upstream build applies patches and the notice generator covers multiple build targets, not a final EX Remote binary SBOM. These provenance observations are **not** a finding of legal compliance. Newer upstream versions exist; keep the currently validated pin until a deliberate upgrade and renewed compatibility review.

#### Offline retrieval and review

Download the exact upstream Actions artifact ZIP from the link above (GitHub authentication may be required; artifact retention applies) and the exact Maven AAR from the repository's pinned Maven URL. Keep the original Actions ZIP, not a repacked copy. With Python 3.11 or later, run from the repository root:

```sh
python3 scripts/review-android-webrtc.py \
  --upstream-artifact /path/to/webrtc.android.tar.gz.zip \
  --maven-aar /path/to/android-150.7871.04.aar \
  --output ./android-webrtc-review
```

The output directory must not already exist. The script requires the original workflow artifact and Maven AAR hashes, validates the nested original AAR against the release digest and the exact version/source records, compares all four native libraries byte-for-byte by SHA-256, then writes only fixed original NOTICE, VERSIONS and a JSON review record. It never executes archive content, changes the build, publishes a release, or declares license clearance. Missing, expired, repacked or mismatched evidence must stop the review; do not substitute a newer build's notice.

Local validation exercised the exact new Python implementation on disposable synthetic archives: successful association and refusal of duplicate selected members, altered source records, different native libraries and wrong file digests. Python compilation passed. Actual upstream 230 MB ZIP contents were not obtained in this session, so extraction and native-library equality on the genuine artifacts remain **unverified**. Review the genuine notices, Java source/packaging changes, complete final APK composition, patent/special terms and platform signing separately before distribution.


### Genuine upstream Android NOTICE association — 2026-12-04

Retrieved the exact upstream Actions ZIP (artifact 12477894989, 230458302 bytes; SHA-256 4890990088d09d7a3f5178763b4a2f0827690d6f5ed46bda68daedacec24f1d2). Bounded streaming inspection verified the original AAR SHA-256 f15e6bf94c1cbb9d6defaa95f04d1ae16b84e897f584032781091022d8366e30, original VERSIONS and source revision. The original generated NOTICE is 202324 bytes, SHA-256 f851751c645ded1b53ac12ff643557c5a10f8c8db45637c0ba525e62739d68f3. Compared the actual unsigned release candidate from run 47321307669 (commit 8bc13790b4266a3de7164952e7ebb3cbbfb453a6, exact artifact 15834053138) to that original AAR, including the candidate evidence and archive hash. All four APK libjingle_peerconnection_so.so hashes exactly matched the corresponding original AAR libraries. The build already verifies the pinned Maven AAR and exact native library equality before packaging. This associates the genuine upstream notice with the packaged native bytes, not a claim of complete Java/Rust/WASM or patent review. Preserve original NOTICE and VERSIONS verbatim inside the Android APK. New build and unsigned/signed APK evidence verify their hash and source record plus all four original library hashes. Final operator distribution approval and persistent signing remain pending.
