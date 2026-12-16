# LDK Pocket

A single-node Android companion for [LDK Server](https://github.com/lightningdevkit/ldk-server/tree/350a597a68c959fe890ea52191d412198ce538ae). Send and receive BOLT11, BOLT12 and on-chain payments from an existing node. Pocket displays separate node balances and keeps an encrypted, app-only activity list with private notes. The phone holds a revocable payment credential. The node keeps its Bitcoin keys. There are no node administration screens.

This is an experimental ARM64 Android 11+ build. Use disposable regtest funds while [verification](docs/roadmap.md) is ongoing. A payment credential can spend node funds. This app does not create a separate account or enforce a spending budget.

[Preview the wallet in light and dark themes](docs/product/gallery.md). All examples use fictional payments.

## Build on x86-64 Linux

The Nix flake pins the Rust environments, Android compile SDK 37, NDK r28c, JDK 21 and Gradle 9.3.1. The Android shell enables the Android SDK license and unfree SDK packages. Cargo and Gradle need network access on first use. Run from the repository root in Fish.

```fish
nix develop path:. -c just check
nix flake check path:.
nix develop path:.#regtest -c just regtest
nix build path:.#pair --print-out-paths
nix develop path:.#android -c just bindings-test
nix develop path:.#android -c just debug
nix develop path:.#android -c just release
```

The pairing utility is in `result/bin/pair`. The release recipe generates Kotlin from the ARM64 library, packages both into an unsigned APK, prints its digest and copies it to `target/release/ldk-pocket-arm64-unsigned.apk`. Use the recipes before building in Android Studio. Gradle alone cannot regenerate Rust outputs. The release APK needs signing before installation. For local testing, the debug recipe uses the Android debug key and writes `target/debug/ldk-pocket-arm64-debug.apk`. Keep signing material, tokens and QR images outside the workspace and Nix store. Run `nix develop path:.#android -c just check-apks` to verify both APKs and write `target/SHA256SUMS`. See the [release checklist](docs/release.md) for external signing and distribution.

## Pair a device

Use a server compatible with the [pinned authentication API](https://github.com/lightningdevkit/ldk-server/blob/350a597a68c959fe890ea52191d412198ce538ae/docs/api-guide.md). The phone needs a secure screen lock, a route to the API and a clock within 60 seconds of the server. Use an HTTPS address covered by the server certificate. Copy the public TLS certificate through a trusted channel. Never transfer the server private key or admin macaroon.

On the operator machine, use the configured CLI and a private directory outside the project. Choose a unique credential name for each phone. Protect the SVG like a password. Anyone who scans it can use the embedded credential. Remove it after pairing.

```fish
ldk-server-cli create-macaroon pocket-phone --permissions node:read payments:read events:read invoices:create payments:send onchain:receive onchain:send |
    jq -er .token |
    ./result/bin/pair payments https://node.example.com:3536 ~/private/tls.crt ~/private/pocket.svg
```

`events:read` is optional. It lets an unlocked Pocket receive live payment updates while the app is open. Use the updated pairing tool to include this permission. Existing profiles and credentials without event access continue to poll automatically.

For balance-only pairing, use only `node:read` and replace `payments` after `pair` with `balances`. Existing read-only codes still work. To change profiles, disconnect and pair again. Disconnect erases local activity and notes.

Use `https://host:port` for a direct connection or `tor+https://host:port` for embedded Tor. Onion addresses require Tor. Both routes require a matching TLS certificate. Plain HTTP is rejected. Tor mode also routes the optional chain backend through Tor and fails closed.

Scan the SVG, verify the destination and payment access, then authenticate with Android. Manual pairing takes the endpoint, PEM certificate and dedicated device token. Use manual entry when the QR is too large. Revoke lost or retired credentials on the server. Clearing app storage or losing the Keystore key requires pairing again.

## Payments

- Amounts use BIP 177 units. ₿1 means one satoshi. Send accepts a scan, pasted text, QR image, payment link or shared text. Check the selected method, destination, amount and fee before confirming. A unified request prefers BOLT12, then BOLT11, then on-chain.
- Tap the balances to hide or reveal them and activity amounts. Choose **Hide amounts after unlocking** in Settings to start each session masked. Payment entry, confirmation and shareable codes stay visible.
- Receive defaults to a unified BOLT11 and BOLT12 QR. Individual Lightning formats and a reusable personal offer are available. Only On-chain generates a new address. Descriptions can be public. Notes stay on the phone.
- If a send is marked **Unknown**, check the node before any further payment. A lost reply can mean the node already sent funds. Pocket blocks another attempt to that destination while unresolved.
- Incoming on-chain activity requires a trusted Esplora (`https://host/api`) or Electrum (`ssl://host:port`) backend in Settings. It can see transaction IDs for unrelated incoming node payments. Without a backend you can receive to an address and send at the node’s default fee rate.
- The app locks when backgrounded by default. Settings allow a delay and separate authentication for sends. Optional background alerts need a second, independently issued `payments:read` macaroon. Alerts omit amounts.

See the [design](docs/architecture.md), [implementation checklist](docs/roadmap.md), [verification plan](docs/testing.md), [security review](docs/security-review.md) and [upstream wishlist](docs/upstream-wishlist.md).

## License

Copyright © 2026 thesimplekid.

LDK Pocket is available under either the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT License](LICENSE-MIT), at your option.
