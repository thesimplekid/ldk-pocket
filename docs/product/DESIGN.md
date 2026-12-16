# Pocket interface

Keep one purpose per surface. Use the [palette and sizing](DESIGN.json) with Material 3, system type and soft rounded controls. Let balances sit directly on the page. The orange folded bolt identifies Pocket. Orange with dark text marks the next primary action. Reserve green for confirmed receipts and success. Pair color with words and shapes.

## Hierarchy

- Home leads with claimable Lightning and spendable on-chain funds in ₿ units. Never add them. Identify the network and route. Show four recent app payments with a route to full activity. Keep locking within reach. Place the payment scanner between Receive and Send.
- Send starts with a scannable or pasted destination. Rust chooses the method. Show a numeric keypad only for variable amounts. Keep the destination, network, amount and fee clear at final review. Never hide the amount being authorized.
- Receive starts with a unified BOLT11 and BOLT12 request. Only create an address when the user selects On-chain. Preserve access to individual formats, private notes, the reusable offer and the last code. Keep the entire QR on white with its quiet zone intact. Never animate the code.
- Settings groups privacy and authentication, fees, tracking, notifications and connection controls. Separate disconnect visually and require explicit confirmation.
- Session masking hides balances and activity values from view and accessibility. A saved preference can start sessions masked. Payment entry, review and shareable requests require visible amounts.

## Interaction

Use 48 dp targets and flexible wrapping. Place failures next to the current task. Keep typed input after a failed review. Mark unknown results explicitly and direct the operator to check the node. Center the payment spinner, status and amount while sending and waiting for settlement. Keep automatic refreshes free of top loading bars. Respect system animation and haptic settings. Never infer success from a submission response or a balance change.

Review both themes with fictional data only. Keep normal screenshot blocking intact. Inspired by [Cashu Wallet’s design guidance](https://github.com/cashubtc/wallet/tree/5aff2c0a0793328b1b5a9f83487a022c4cd2c994/docs/product).

## Feedback

A keypad press uses Android's keyboard tap feedback. Expanding an activity row or fee controls reveals more information in place. A matched success scales the check from 70% to full size over 220 ms and requests Android's confirmation feedback once on entry. Compose follows the system duration scale. With animations disabled, the final state still includes a check and a text label. Pending, unknown and failed payments do not trigger the confirmation cue. Show a red cross with a reason for confirmed failures and an amber warning for uncertain outcomes. Keep the amount masked when privacy mode is active.
