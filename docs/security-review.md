# Payment client review

Scope covers local Android lifecycle, credentials, payment submission, storage and network routing. This is a source review and targeted test record. Independent review and physical device acceptance remain open.

## Findings and decisions

- **High, fixed in MainActivity.prompt and onStop.** The system credential screen can stop the activity. The previous exemption for an active prompt could retain an earlier unlocked session if authentication was cancelled after backgrounding. Pocket now records that transition and locks the existing wallet on a failed or cancelled prompt. Verify PIN cancellation, biometric cancellation and app switching on a physical device.
- **High, operator exposure at pairing.** The QR and manual credential can spend node funds. Upstream permissions allow more operations than the app exposes. Protect the original, use one revocable device credential per phone and revoke it on loss. Unit tests inspect the narrower stored method caveats. See the [authorization model](architecture.md).
- **Medium, unresolved sends.** A lost response can leave the node’s result unknown. A loopback test verifies the client retains the reservation across restart and prevents replay to the same reference. Other clients and cleared or re-paired devices do not share these reservations. Operator reconciliation is necessary until the server supports idempotent lookup.
- **Medium, privacy.** ListPayments and SubscribePaymentEvents return node-wide data. Pocket discards stream payloads after decoding and uses them only to trigger reconciliation. The optional chain backend can see unrelated inbound transaction IDs. Configure only a trusted backend. Filtering before persistence does not enforce server-side isolation. Background checks expose a separately encrypted read capability while locked and default to off.

## Residual verification

Test keystore invalidation, lock timing, notification privacy and the camera on hardware. Verify end-to-end gRPC through a controlled onion node with direct destination egress denied. A successful socket trace for one public onion request does not establish a network-wide guarantee. Release keys and live credentials were outside the review.
