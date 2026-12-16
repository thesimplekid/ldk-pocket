---
name: wallet-simulation-testing
description: Exercise payment journeys with disposable Bitcoin Core, LDK Server and Android.
---

# Wallet Simulation Testing

Read docs/testing.md. Run the pinned regtest and chain-test recipes. Trace each BOLT11 hash, BOLT12 offer and payment ID, or on-chain outpoint. Compare both sides, check repeated receipts and exclude unrelated payments. Drop a response, restart and ensure Unknown stays blocked. Run emulator-test for Android. Distinguish fixture screenshots, actual node payments and device coverage. Use temporary credentials and never direct tests to a live wallet.

Workflow adapted for Pocket from [Cashu Wallet](https://github.com/cashubtc/wallet/tree/5aff2c0a0793328b1b5a9f83487a022c4cd2c994/.agents/skills/wallet-simulation-testing).
