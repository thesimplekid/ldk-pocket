# Design and scope

LDK Pocket is a payment client for one existing node. The node retains the Bitcoin keys. The phone holds revocable API credentials. Peer management, channels, node configuration and admin tokens are outside the product.

## Connection and credentials

Rust owns pairing, authorization, transport, payment parsing, review, submission, synchronization, amounts and redb. UniFFI exposes opaque Wallet and Review handles and display records. Kotlin handles Compose, intents, QR capture and display, lifecycle, Keystore, Android authentication and scheduled jobs. Blocking wallet calls run off the UI thread.

Pocket defines two QR formats. The read-only prefix `ldkpocket:1:` precedes a JSON connection object. The payment prefix `ldkpocket:pay:1:` precedes a JSON array containing the endpoint, certificate and macaroon. Trust the QR source because it provides the trust anchor. The CLI creates a new private SVG and refuses to overwrite files. The payment QR authorizes multiple operations. Protect it even after import. The pinned [authorization table](https://github.com/lightningdevkit/ldk-server/blob/350a597a68c959fe890ea52191d412198ce538ae/ldk-server/src/macaroons/authorization.rs) also allows splice-out under payments:send.

A balance profile retains a GetBalances credential. Payment profiles also derive separate permission and method caveats for GetNodeInfo, ListPayments, SubscribePaymentEvents and send and receive calls for BOLT11, BOLT12 and on-chain payments. The original broad token is excluded from the saved profile. The client binds macaroons to requests and checks node identity and network for payments. Balance-only profiles cannot identify the network. Never use an admin credential.

Both direct and Arti streams use Rust TLS, server name validation and the supplied certificate as the node trust root. The client uses upstream protobufs and gRPC framing over HTTP/2. Payment calls have no automatic replay. Tor destinations are passed as hostnames to Arti. Tor mode covers configured blockchain servers too. These use public TLS roots. Arti keeps its own protocol state and network cache under Android private no-backup storage.

## Foreground updates

While the activity is resumed, the unlocked payment profile opens one [SubscribePaymentEvents stream](https://github.com/lightningdevkit/ldk-server/blob/350a597a68c959fe890ea52191d412198ce538ae/docs/api-guide.md#event-streaming) over the same pinned transport. Navigation leaves the subscription intact. Lock, profile replacement and leaving the foreground close it. Events are node-wide and best effort. Rust passes only a change signal to Android. The normal refresh checks node identity, updates balances and matches local activity before showing a receipt. Events never submit or retry payments.

Pocket refreshes on connection and payment events. It also checks Lightning requests and pending sends every 30 seconds and Home every two minutes to recover missed updates. During outages, with older profiles or without event permission, checks run every five seconds on payment screens and every 30 seconds on Home. On-chain requests and sends keep five-second checks. Transient stream failures retry with backoff up to one minute. Scheduled background checks retain their separate read credential.

## Payments and attribution

Lightning balances represent total claimable funds. Routing can limit spending. On-chain balances exclude unavailable funds and reserves. See the [response schema](https://github.com/lightningdevkit/ldk-server/blob/350a597a68c959fe890ea52191d412198ce538ae/ldk-server-grpc/src/proto/api.proto). Display uses [BIP 177](https://bips.dev/177/) units such as ₿10,000. Wire units remain unchanged.

- BOLT11 requests last one hour. Individual offers use a 24-hour expiry. The reusable personal offer is amountless. Unified requests combine BOLT12 and BOLT11 without an address. Only On-chain requests an address from the node.
- Review is bound to the profile and expires within five minutes. The default Lightning fee cap is ₿10. Optional chain estimates target 24, 6 or 1 blocks. The node chooses the final transaction and fee.
- Confirmation reserves a local row before submitting. A positive reply supplies a payment ID or transaction ID. Ambiguous sends stay Unknown and block another attempt with the same reference. The operator must check the node. Without a returned identifier Pocket cannot safely resolve such attempts.
- ListPayments can expose unrelated node activity to the client. Rust filters paginated replies in memory. Outgoing rows require a send response. Incoming Lightning rows require a local invoice hash or offer ID. Each payment ID on a reusable offer is distinct. This is local attribution, with no server-enforced account boundary.
- With a configured backend and a local address, Pocket may request raw transactions for all incoming node transaction IDs. Use a trusted backend. Rust verifies each transaction ID and credits only outputs matching local addresses. Confirmation status comes from the node. Without a backend, incoming on-chain history is unavailable.

## Storage and lock

Android Keystore protects the profile using authentication-bound AES-GCM and a [system prompt](https://developer.android.com/identity/sign-in/biometric-auth). A random key inside the profile encrypts the local activity book, including settings, request codes and private notes. redb stores the encrypted records under noBackupFilesDir. Structure and lengths are visible. Screenshots and backups are disabled. Managed input, keyboards and clipboards can retain sensitive text.

Authentication is required to unlock. Background lock defaults to immediate with optional delays of 30, 60 or 300 seconds. The additional prompt for each payment defaults on. Explicit confirmation is always required. Replacing a certificate checks the connection. Disconnect removes local state. If the Keystore key is lost, revoke credentials, clear app storage and pair again. Local history cannot be reconstructed from the node alone.

Optional JobScheduler checks use a separate Keystore key accessible while locked. The encrypted watch record contains endpoint information, a different ListPayments credential, request identifiers and seen receipt IDs. It excludes spending credentials, notes and the activity key. Android controls timing with a requested 15-minute interval. Unlock after reboot to restore scheduling. Disabling checks removes the watch record and key. Revoke credentials separately on the node.

## Displaying payments

The [interface](product/DESIGN.md) uses a Rust preview to decide whether an amount is required. The preview uses the stored network and makes no payment. Rust parses the input again during review, verifies the connected node and constructs the payment for confirmation. A send tracks the attempt ID from that review.

When Pocket opens a request, it remembers which local payments have already succeeded. After sync, Rust checks for a new successful incoming payment matching the method and identifier of one of the request's individual codes. This excludes old receipts for a reusable offer and unrelated balance changes. Saved requests from before identifiers were recorded can be redisplayed but cannot trigger the matching success screen. Activity continues to reflect the underlying ledger.

Amount masking is a display preference stored with the encrypted activity book. The temporary override ends at lock. It leaves the payment amount visible on entry, review and request screens. The debug gallery renders synthetic records without opening a wallet. It is excluded from the release manifest.
