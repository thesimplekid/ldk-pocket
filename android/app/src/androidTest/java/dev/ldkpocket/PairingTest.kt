package dev.ldkpocket

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import org.junit.Rule
import org.junit.Test

// Run on a clean test profile. Never enter a live node token.
class PairingTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()

    @Test
    fun startsReadOnlyAndRejectsInsecureInput() {
        ui.waitUntil(60000) {
            ui.onAllNodesWithText("Enter details manually").fetchSemanticsNodes().isNotEmpty()
        }
        ui.onNodeWithText("Scan pairing code").assertExists()
        ui.onNodeWithText("Enter details manually").performScrollTo().performClick()
        ui.onNode(isToggleable()).assertIsOff()
        ui.onAllNodes(hasSetTextAction())[0].performTextInput("http://127.0.0.1")
        ui.onNodeWithText("Connect manually").performScrollTo().performClick()
        ui.onNodeWithText("Use an HTTPS server address", substring = true).assertExists()
        ui.onNodeWithText("Send").assertDoesNotExist()
        ui.onNodeWithContentDescription("Scan payment QR code").assertDoesNotExist()
    }
}
