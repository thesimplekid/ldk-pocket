# Verification

Use the pinned Nix shells on x86-64 Linux. Run from the project root in Fish. Keep all credentials and pairing images outside the project.

```fish
nix develop path:. -c just check
nix develop path:. -c cargo test --locked --features tor --lib
nix develop path:. -c cargo clippy --all-targets --features tor --locked -- -D warnings
nix flake check path:.
nix develop path:.#regtest -c just regtest
nix develop path:.#android -c just bindings-test
nix develop path:.#android -c just device-test-apk
nix develop path:.#android -c just check-apks
```

## Automated coverage

The Rust suite covers redb restart and encryption, certificate rotation, payment attribution, repeated offer receipts, duplicate reservations, watch polling and isolation, amount and URI parsing, chain output matching, endpoint validation and Tor failure without a direct dial. A loopback TLS HTTP/2 fixture checks GetBalances, macaroon caveats and request binding.

The separate regtest recipe builds the pinned upstream daemon and runs the ignored integration test. It starts a disposable Bitcoin Core and two LDK Server processes on loopback. The harness uses temporary operator credentials to fund the nodes, create device macaroons and open a channel. Wallet traffic uses the regular TLS and payment pairing code paths. The test subscribes on both nodes and requires a stream update on each side for every Lightning payment before checking the ledger. It verifies BOLT11 settlement, two receipts on the same personal offer, BOLT12 preference for unified payment, duplicate confirmation rejection and an on-chain send. It checks that unrelated funding does not create a local activity row. On-chain receipt attribution is covered by a Rust transaction fixture. A fresh regtest chain can emit warnings about missing fee estimates.

The JVM suite exercises the generated UniFFI bindings with the host Rust library. It cancels a subscription during a loopback TLS handshake and checks that the native socket closes. Building the Compose test APK checks compilation. Executing PairingTest requires a clean Android test profile. It checks the read-only default and rejection of an insecure endpoint. The check-apks recipe verifies the debug signature, ZIP alignment, packaged native library bytes and JNA presence. It checks the exact Android permission set and ARM64-only architecture, and checks that only debug contains the gallery activity and bytecode and writes SHA-256 digests for both builds.

## Device acceptance checklist

Use a dedicated ARM64 test device with disposable regtest credentials. Do not use real funds.

1. Scan both pairing formats. Confirm the displayed host, route and spending access. Cancel authentication, restart and check no connection was saved. Deny camera permission and use manual input.
2. Compare balances against the server, including reserved funds. Verify payment network labels. Revoke the credential and check that refresh fails without displaying secrets.
3. Test PIN, password and strong biometric unlock. Exercise all background delays, screen lock, process death and prompt cancellation. Verify send confirmation remains mandatory with repeat authentication disabled.
4. Try a mismatched certificate, trusted replacement and changed node identity. Test disconnect and invalidated keys. Verify notes and credentials are absent from plaintext storage, backups, logs and screenshots.
5. Scan, paste, import an image, open payment links and share text. Check malformed, conflicting, expired and wrong-network requests. Test cancellation and double taps. Interrupt the connection during submission and check Unknown is retained across restart with no replay.
6. Pay individual and unified requests, including multiple payments to a personal offer. Make unrelated payments from a second client. Check only the device’s own activity appears after refresh and restart.
7. Test both TLS chain backends, multiple matching outputs, a wrong transaction ID, a backend outage and a reorg. Verify no chain backend is contacted by default.
8. Run Tor with a controlled onion endpoint and direct egress to destinations blocked. Monitor DNS, test bootstrap failure and confirm the chain backend uses the same route.
9. Enable notifications with a separately issued read credential. Verify locked alerts omit amounts, repeat polling suppresses duplicates and disabling alerts stops jobs. Check reboot, denied notification permission and token revocation.
10. Check APK signing, 16 KiB alignment and ARM64 Rust and JNA libraries. Compare SHA-256 from independent clean builds before distribution.

## Extended checks

```fish
nix develop path:.#regtest -c just chain-test
nix develop path:. -c just tor-test
nix develop path:.#emulator -c just emulator-test
```

The chain check creates a disposable Bitcoin Core chain and indexes it with Blockstream electrs. An ephemeral certificate covers the two local TLS frontends. The extra trust root exists only in the Rust test binary and only for loopback. Both protocols must retrieve a mined transaction by ID, exclude an unrelated output, credit a registered address and reject an unknown transaction. The regtest shell makes the C++ runtime available for the electrs subprocess. Preloading that runtime keeps RocksDB’s C++ allocations compatible with glibc’s malloc_usable_size. The pinned package otherwise crashes during compaction with prefixed jemalloc.

The Tor check contacts the public onion service advertised by the Tor Project using embedded Arti. It sends a generic HTTP request inside the onion circuit with no credentials. It needs normal filesystem ownership and a working Tor route. This is a transport check. The app still requires pinned TLS to the node. A separate negative test confirms the direct listener receives no connection when Tor cannot initialize.

The emulator recipe builds an x86_64 debug app and instrumentation APK, boots a new API 30 AVD, runs the Android tests including simulated payment stream reconnection and cancellation, copies the gallery to `target/visual/` and discards the device. It uses dedicated local ports 5097, 5584 and 5585. Software emulation can take several minutes. The production APK remains ARM64. Emulator APKs use a dedicated Gradle output directory under `android/app/build/emulator`.

The interrupted-send test reads the full protobuf request at a loopback TLS peer and closes the connection before replying. The test restores the profile, checks the durable Unknown row and requires a fresh review of the same destination to fail before a second submission.


## Visual review

Use the emulator recipe above for changes to Compose, Rust display strings or UniFFI records. MotionTest covers cancellation and completion of Back, copy feedback, retaining notes through expansion and one-time payment feedback. VisualTest visits 19 scenes in light and dark modes and checks that the masked home has no ₿ text in the semantics tree. It captures only the debug gallery. The test verifies the displayed scene and theme, leaving layout review to a person. Compare each capture with the [reviewed examples](product/gallery.md) at the same resolution. Inspect visual changes before replacing examples. Never use a live wallet as a source of screenshots.

To explore the fixtures manually on a disposable emulator with the debug APK installed, substitute its serial below.

```fish
adb -s emulator-5584 shell am start -n dev.ldkpocket/.GalleryActivity
```

Use the header arrows to move between scenes. Tap the scene name to change themes. The gallery has no wallet, credentials or payment transport. Its QR encodes demo text. The real app still sets FLAG_SECURE. Review the real system sheet, keyboard, notification and authentication prompts separately on a device.

Check amount masking before and after relocking, including TalkBack. Try very large text, both orientations, reduced motion and system haptics disabled. Verify that fixed requests skip keypad entry. A pending or unknown send must never play a success cue. Reopen a paid personal offer and check that a fresh receipt triggers exactly one success screen. Older stored requests without matching identifiers can still be shared. Check Activity for their status.
