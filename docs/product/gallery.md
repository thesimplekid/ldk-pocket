# LDK Pocket gallery

These [debug fixtures](../../android/app/src/debug/java/dev/ldkpocket/GalleryActivity.kt) use fictional balances, credentials and payment data. The QR contains demonstration text. The header controls belong to the gallery. The Send fixture reuses the sheet content in an inline overlay for capture.

Captured on an Android 11 x86_64 emulator with a 480 × 900 display at 180 dpi. Each section shows light mode first, then dark mode. Open an image for the full capture. See the [design system](DESIGN.md) and [test instructions](../testing.md#visual-review).

## Home and privacy

Tap the scanner between Receive and Send to scan a payment QR code. Tap the balances to hide both amounts and payment values. Expand an activity row to see its reference or change a private note. The list contains only payments attributed to this installation.

| Home | Amounts hidden | Activity |
|:--|:--|:--|
| ![Home in light mode](screenshots/light-home.png) | ![Amounts hidden in light mode](screenshots/light-masked.png) | ![Activity in light mode](screenshots/light-history.png) |
| ![Home in dark mode](screenshots/dark-home.png) | ![Amounts hidden in dark mode](screenshots/dark-masked.png) | ![Activity in dark mode](screenshots/dark-history.png) |

## Send

Scan, paste or select a QR image. Rust selects the payment method and identifies any fixed amount. Review the destination, network and fee before authorizing the payment.

| Choose a destination | Enter an amount | Review the payment |
|:--|:--|:--|
| ![Choose a destination in light mode](screenshots/light-send.png) | ![Enter an amount in light mode](screenshots/light-amount.png) | ![Review the payment in light mode](screenshots/light-review.png) |
| ![Choose a destination in dark mode](screenshots/dark-send.png) | ![Enter an amount in dark mode](screenshots/dark-amount.png) | ![Review the payment in dark mode](screenshots/dark-review.png) |

## Receive

Lightning combines BOLT11 and BOLT12 by default. Tap Lightning to choose a single format, a personal offer or On-chain. Only On-chain generates a new address. The QR stays still on white in both themes. A receipt appears only when the open request matches a newly recorded payment.

| Create a request | Share a code | Receipt |
|:--|:--|:--|
| ![Create a request in light mode](screenshots/light-receive.png) | ![Share a code in light mode](screenshots/light-code.png) | ![Receipt in light mode](screenshots/light-received.png) |
| ![Create a request in dark mode](screenshots/dark-receive.png) | ![Share a code in dark mode](screenshots/dark-code.png) | ![Receipt in dark mode](screenshots/dark-received.png) |

## Payment outcomes

A centered spinner shows that a payment is pending. You can return home and track it in Activity. A red cross marks a failure. An amber warning means the outcome is unknown. Check the node before sending again. A green check marks a confirmed payment. The examples are separate transactions.

| Awaiting settlement | Failed | Unknown outcome | Payment sent |
|:--|:--|:--|:--|
| ![Awaiting settlement in light mode](screenshots/light-pending.png) | ![Failed payment in light mode](screenshots/light-failed.png) | ![Unknown outcome in light mode](screenshots/light-error.png) | ![Payment sent in light mode](screenshots/light-sent.png) |
| ![Awaiting settlement in dark mode](screenshots/dark-pending.png) | ![Failed payment in dark mode](screenshots/dark-failed.png) | ![Unknown outcome in dark mode](screenshots/dark-error.png) | ![Payment sent in dark mode](screenshots/dark-sent.png) |

## Pairing

Scan the pairing QR or enter the connection manually. Review the server, route and access level. Spending access requires an explicit choice.

| Welcome | Manual entry | Review access |
|:--|:--|:--|
| ![Welcome in light mode](screenshots/light-welcome.png) | ![Manual entry in light mode](screenshots/light-manual.png) | ![Review access in light mode](screenshots/light-pair.png) |
| ![Welcome in dark mode](screenshots/dark-welcome.png) | ![Manual entry in dark mode](screenshots/dark-manual.png) | ![Review access in dark mode](screenshots/dark-pair.png) |

## Settings and lock

The first settings section covers privacy and payment approval. Connection controls appear farther down the same page. Unlock uses the system prompt.

| Preferences | Connection controls | Locked |
|:--|:--|:--|
| ![Preferences in light mode](screenshots/light-settings.png) | ![Connection controls in light mode](screenshots/light-connection.png) | ![Locked in light mode](screenshots/light-locked.png) |
| ![Preferences in dark mode](screenshots/dark-settings.png) | ![Connection controls in dark mode](screenshots/dark-connection.png) | ![Locked in dark mode](screenshots/dark-locked.png) |
