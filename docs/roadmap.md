# LDK Pocket implementation checklist

A checked slice has Rust, UniFFI and Android code. Test gates below track verification separately. Keep signing external and the upstream server unchanged.

## Implemented

- [x] Single-node manual and QR pairing, separate read-only and payment profiles, TLS certificate replacement and node identity checks for payments.
- [x] Keystore and system lock, configurable background timeout, optional repeat authentication at send, authenticated disconnect, recovery guidance for lost keys and disabled backups.
- [x] Separate balances in ₿ units, payment-profile network indicator, light and dark surfaces.
- [x] BOLT11 send and receive, fee cap, review and explicit confirmation, encrypted activity and private notes.
- [x] Individual BOLT12 requests, reusable personal offer and separate receipts for repeat payments.
- [x] On-chain send and receive, optional Esplora or Electrum, fee priorities and matching outputs to local addresses.
- [x] Unified QR and individual codes. Prefer BOLT12, then BOLT11, then on-chain.
- [x] Paste, camera, image picker, payment links and shared text.
- [x] Embedded Arti transport with no direct fallback for the node or optional chain backend.
- [x] Foreground sync and optional locked checks with a separate read-only credential and generic alerts.
- [x] Nix development shells, host checks, ARM64 debug and unsigned release recipes.
- [x] Run host checks, flake checks and the bindings and APK verification in CI.

## Verification and distribution

- [x] Run the two-node Bitcoin Core regtest against the pinned LDK Server.
- [x] Run the host suite, Nix checks and JVM bindings tests. Run the Compose pairing and gallery tests in the Android 11 emulator.
- [x] Verify ARM64 APK contents. Compare initial unsigned packaging from a fresh project directory.
- [ ] Exercise the [device checklist](testing.md), including invalidated keys and background behavior.
- [x] Exercise TLS Esplora and Electrum with a disposable regtest indexer.
- [x] Reach a public onion service via Arti and inspect outbound socket calls for DNS leakage.
- [x] Test lost send responses, restart and duplicate prevention against a TLS peer.
- [ ] Exercise an onion LDK Server with direct destination egress blocked.
- [x] Compare an isolated clean Cargo and Gradle build with the regular release build.
- [x] Review credential handling, routing and payment failure recovery. See the [security review](security-review.md).
- [x] Prepare [release notes](../distribution/release-notes.md), Zapstore metadata and test signed artifact staging with a temporary key.
- [ ] Obtain independent verification on another machine and physical device acceptance before real funds.
- [ ] Operator [signs and publishes](release.md) through GitHub Releases and Zapstore. No analytics or Google Play Services.

## Implementation notes

Payment access requires explicit pairing. Existing read-only profiles remain read-only. Local attribution uses payment IDs, invoice hashes, offer IDs or verified transaction outputs. A send is reserved durably before submission. A lost response leaves an unresolved attempt and prevents automatic retry. See the [upstream wishlist](upstream-wishlist.md) for the API changes needed to improve recovery and privacy.

## Verification record

- Rust passed 17 host tests with Tor disabled and again with Tor enabled. Both Clippy configurations passed. The fail-closed test uses an unconfigured Tor client and a local listener.
- Two disposable nodes settled one BOLT11 invoice and three BOLT12 payments, including repeat use of a personal offer and selection from a unified URI. A separate on-chain send confirmed. Duplicate confirmations were rejected.
- Three JVM binding tests passed. PairingTest passed in an x86_64 API 30 software emulator. It checked the read-only default, rejected HTTP and verified that Send stayed hidden. Physical ARM64 acceptance remains open.
- The debug signature, 16 KiB ZIP alignment, native bytes and JNA packaging passed inspection. The pre-redesign release APK was byte-identical in a fresh project directory with a new Cargo target directory, Rust compiler caching disabled and a separate Gradle home. Both builds ran on this host with the pinned toolchain and shared dependency sources.
- The Tor Project onion endpoint returned an HTTP response through embedded Arti. A trace of connect, sendto and sendmsg calls contained no onion hostname or connections to ports 53 or 853. The first run timed out. This check covers one public endpoint.
- TLS Esplora and Electrum both retrieved a mined transaction and rejected a missing transaction. The fixture checked local output attribution. Production TLS chain servers use public roots.
- The release staging check accepted a test-signed copy and rejected the wrong certificate fingerprint. No release signing key was used.

## Interface phase

- [x] Adapt Android design, visual review, wallet simulation, motion review and versioning skills for this workspace.
- [x] Define the Pocket [design system](product/DESIGN.md) and machine-readable tokens.
- [x] Replace dashboard, forms, activity, onboarding and settings. Preserve Rust payment decisions.
- [x] Run PairingTest and VisualTest on a fresh API 30 emulator. Inspect [36 gallery captures](product/gallery.md) in both themes. Verify the release excludes the demo manifest entry and bytecode.
- [x] Add session masking and an encrypted preference, payment previews and confirmation tied to a matching transaction.
- [ ] Verify large text, real prompts, camera, system haptics and motion preferences on physical ARM64 hardware.
