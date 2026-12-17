# Android release checklist

The intended channels are GitHub Releases and Zapstore. Publishing, release signing and device installation are operator actions. No release has been published from this workspace.

## Continuous integration

[CI](../.github/workflows/ci.yml) runs on every pull request and push to `main` on the self-hosted `rith-nix` runner, which provides Nix and the Attic substituters. Forgejo on `git.cashu.dev` executes the same workflow. It verifies changes, builds nothing for distribution and publishes nothing:

- `Rust checks` — `just check` (format, clippy and the host suite with the `pair` feature).
- `Flake checks` — `nix flake check`, covering the `pair` package and rustfmt.
- `Android checks` — the JVM bindings tests, then `just check-apks` to build the ARM64 debug and unsigned release APKs and verify signatures, alignment, payload, permissions, demo activity and architecture.

Pushes to `main` also push the development shells and flake checks to the Attic cache when the `ATTIC_TOKEN` repository secret is set; without it the push steps skip. CI never signs, and it never produces the staged, signed APK that Zapstore and GitHub Releases require.

## Candidate

1. Complete the [verification gates](roadmap.md). Record the source revision, Android version code, version name and supported LDK Server revision. Increment the Android version code for updates.
2. Build from a clean source tree on two independent machines with the pinned lockfiles. Keep credentials, release keys, pairing images and local build products outside the source supplied to Nix. Compare the unsigned release digests. Investigate differences before signing.
3. Run the APK checks and review the merged permissions. Verify ARM64 Android 11+ compatibility on hardware. A debug key is for test devices only.

```fish
nix flake check path:.
nix develop path:.#android -c just check-apks
sha256sum target/release/ldk-pocket-arm64-unsigned.apk
```

## Operator handoff

- Sign the verified unsigned APK outside the build environment using the protected Android release key. Keep the signing identity stable across versions and distribution channels. Verify the signed APK and certificate fingerprint and record a new SHA-256 for the signed bytes.
- Run a fresh install and an update test with disposable credentials. Confirm existing encrypted activity and unlock still work after an update.
- Publish the same signed APK via GitHub Releases and Zapstore. Include source revision, signed digest, signer fingerprint, network and architecture requirements, current limitations and pairing instructions. Verify downloads from both channels against the signed digest.
- Keep the unsigned artifact, build logs and test results for comparison. Never attach device macaroons, pairing SVGs, Android keys, app data or private certificates.

## Verify and stage the signed package

[Release notes](../distribution/release-notes.md) and the [Zapstore listing](../distribution/zapstore.yaml) are drafts for the current candidate. Review the version and listing before signing. Sign the unsigned APK externally using v2/v3 signing without v1. Keep the signed APK outside the source tree. Obtain the expected signer SHA-256 from an independent trusted record.

In Fish, set `signed_apk` to that file and `signer_sha256` to the 64 hexadecimal digits without separators.

```fish
nix develop path:.#android -c bash scripts/stage-release.sh "$signed_apk" "$signer_sha256"
cd target/distribution
sha256sum -c SHA256SUMS
```

Staging checks the certificate, signature schemes, alignment and every uncompressed APK entry against the local unsigned release. It writes the signed APK, digest, release notes and listing to the ignored staging directory. Only use the output after a successful run. The staging script never publishes.

For GitHub Releases, use the reviewed release notes and attach the staged APK and SHA256SUMS. The Zapstore configuration selects the exact local signed file and needs no assumed repository URL. Follow [Zapstore’s publishing guide](https://zapstore.dev/help/publish) to establish the certificate claim with the intended publisher key. Review the active claim with `zsp check` from the staging directory. Publishing is a separate operator action. Keep key material out of the staging directory.
