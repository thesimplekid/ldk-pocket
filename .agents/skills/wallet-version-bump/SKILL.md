---
name: wallet-version-bump
description: Coordinate an explicitly requested Pocket release version.
---

# Wallet Version Bump

Read docs/release.md. Inspect android/app/build.gradle.kts, crates/pocket/Cargo.toml, Cargo.lock, flake.nix and distribution/release-notes.md. Align the app version and package versions for a coordinated release. Increase versionCode and report if prior published codes are unknown. Refresh only the affected lock entry. Run just check, nix flake check and just check-apks in the documented shells. Inspect APK metadata and compare checksums. Signing and publication remain separate operator steps.

Workflow adapted for Pocket from [Cashu Wallet](https://github.com/cashubtc/wallet/tree/5aff2c0a0793328b1b5a9f83487a022c4cd2c994/.agents/skills/wallet-version-bump).
