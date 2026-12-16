# Potential LDK Server improvements

These are proposals. Pocket uses the existing API without a fork.

- Accept a custom client transport for embedded Arti and explicit DNS handling.
- Scope device credentials to payment operations and expose minimal balance and network metadata. Support per-device spending budgets enforced by the server.
- Filter queries and event streams by client identity. Support lookup by invoice hash and offer ID, including multiple receipts.
- Include transaction outputs and stable payment identifiers to reconcile on-chain receipts without a separate chain backend.
- Provide an idempotent submission identifier and status lookup for ambiguous sends.
- Support compact, revocable mobile pairing in the upstream CLI.
- Return a preflight on-chain fee quote with a maximum total fee enforceable at submission. Pocket currently reviews a rate or the node default.
- Separate payment authorization from operations such as splice-out. A compact device token restricted to a method set would reduce QR exposure.
- Offer a read-only receipt stream scoped to registered requests for locked background checks.
