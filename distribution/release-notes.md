# LDK Pocket 0.1.0

Experimental Android client for one existing LDK Server node. Use disposable regtest funds during evaluation. Requires ARM64 Android 11 or later and a secure screen lock.

- Send and receive BOLT11, BOLT12 and on-chain payments. Share one combined request or a reusable personal offer.
- Connect directly over HTTPS or over embedded Tor. Pair with a dedicated, revocable device credential. A payment credential can spend the node’s funds.
- Keep encrypted activity and notes on this device. The node’s balances can include funds from other clients.

Incoming on-chain activity requires a trusted Esplora or Electrum backend. It can see unrelated incoming transaction IDs. A dropped reply can leave a send marked Unknown. Check the node before attempting another payment. Clearing storage or disconnecting erases local activity.
