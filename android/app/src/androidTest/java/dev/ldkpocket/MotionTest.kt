package dev.ldkpocket

import android.view.HapticFeedbackConstants
import androidx.activity.BackEventCompat
import androidx.activity.compose.setContent
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import uniffi.pocket.*

class MotionTest {
    @get:Rule val ui = createAndroidComposeRule<GalleryActivity>()

    @Test
    fun paymentFeedbackRequiresConfirmationAndDoesNotReplay() {
        val model = WalletModel()
        val row =
            ActivityItem(
                "id",
                true,
                PaymentMethod.BOLT11,
                "₿1",
                "",
                PaymentStatus.SUCCEEDED,
                1uL,
                "demo",
            )
        assertNull(model.takePaymentFeedback(outcomeStatus(row, null, false)))
        assertNull(model.takePaymentFeedback(PaymentStatus.UNKNOWN))
        val confirmed = outcomeStatus(row, null, true)
        assertEquals(HapticFeedbackConstants.CONFIRM, model.takePaymentFeedback(confirmed))
        assertNull(model.takePaymentFeedback(confirmed))
        model.navigate(Page.HOME)
        assertEquals(
            HapticFeedbackConstants.REJECT,
            model.takePaymentFeedback(PaymentStatus.FAILED),
        )
        assertNull(model.takePaymentFeedback(PaymentStatus.FAILED))
    }

    @Test
    fun checkingRequestUsesButtonInsteadOfLoadingBar() {
        ui.runOnUiThread {
            ui.activity.setContent {
                PocketTheme {
                    Layout(Page.SEND) {
                        SendBody("demo", true, "", {}, {}, { "" }, {}) {}
                    }
                }
            }
        }
        ui.onNodeWithText("Checking request…").assertIsNotEnabled()
        ui.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.ProgressBarRangeInfo))
            .assertDoesNotExist()
    }

    @Test
    fun copyFeedbackResetsAndChangingFormatClearsIt() {
        ui.runOnUiThread { ui.activity.scene = GalleryActivity.Scene.CODE }
        ui.onNodeWithText("Copy").performClick()
        ui.onNodeWithText("Copied").assertExists()
        ui.onNodeWithText("BOLT11").performClick()
        ui.onNodeWithText("Copied").assertDoesNotExist()
        ui.onNodeWithText("Copy").performClick()
        ui.waitUntil(5000) { ui.onAllNodesWithText("Copy").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun receiveMethodIsExplicitAndPreservesAmount() {
        ui.runOnUiThread { ui.activity.scene = GalleryActivity.Scene.RECEIVE }
        ui.onNodeWithText("5").performScrollTo().performClick()
        ui.onNodeWithText("Lightning").performScrollTo().performClick()
        ui.onNodeWithText("BOLT11 invoice").assertExists()
        ui.onNodeWithText("BOLT12 offer").assertExists()
        ui.onNodeWithText("Personal offer").assertExists()
        ui.onNodeWithText("On-chain").performScrollTo().performClick()
        ui.onNodeWithText("₿5").assertExists()
        ui.onNodeWithText("Connect a chain server", substring = true).assertExists()
    }

    @Test
    fun receiveDetailsKeepInputAcrossCollapse() {
        ui.runOnUiThread { ui.activity.scene = GalleryActivity.Scene.RECEIVE }
        ui.onNodeWithText("Add details").performScrollTo().performClick()
        ui.onNodeWithText("Private note").performScrollTo().performTextInput("demo note")
        ui.onNodeWithText("Hide details").performScrollTo().performClick()
        ui.onNodeWithText("demo note").assertDoesNotExist()
        ui.onNodeWithText("Edit details").performScrollTo().performClick()
        ui.onNodeWithText("demo note").assertExists()
    }

    @Test
    fun backDismissesReceiveCodeBeforePaymentCheckFinishes() {
        val model = WalletModel()
        val settlement = CompletableDeferred<String?>()
        ui.runOnUiThread {
            model.navigate(Page.CODE)
            model.items =
                listOf(
                    ActivityItem(
                        "id",
                        false,
                        PaymentMethod.BOLT11,
                        "₿1",
                        "",
                        PaymentStatus.SUCCEEDED,
                        1uL,
                        "demo",
                    )
                )
            model.runOperation(background = true) {
                model.checkSettlement { _, _, _ -> settlement.await() }
            }
            ui.activity.setContent {
                WalletNavigation(model.page, model.backBlocked, { model.navigate(Page.HOME) }, {}) {
                    Text(model.page.name)
                }
            }
        }
        ui.waitForIdle()
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.onNodeWithText("HOME").assertExists()
        ui.runOnIdle {
            assertEquals(true, model.busy)
            settlement.complete("id")
        }
        ui.waitUntil(5000) { !model.busy }
        ui.onNodeWithText("HOME").assertExists()
        assertNull(model.result)
    }

    @Test
    fun cancelledBackKeepsThePageAndCommittedBackReturnsHome() {
        var page by mutableStateOf(Page.RECEIVE)
        val dispatcher = ui.activity.onBackPressedDispatcher
        ui.runOnUiThread {
            ui.activity.setContent {
                WalletNavigation(page, false, { page = Page.HOME }, { Text("Preview") }) {
                    Text(page.name)
                }
            }
        }
        ui.waitForIdle()
        ui.runOnUiThread {
            dispatcher.dispatchOnBackStarted(BackEventCompat(0f, 0f, 0f, BackEventCompat.EDGE_LEFT))
            dispatcher.dispatchOnBackProgressed(
                BackEventCompat(50f, 0f, .5f, BackEventCompat.EDGE_LEFT)
            )
        }
        ui.waitForIdle()
        ui.runOnUiThread { dispatcher.dispatchOnBackCancelled() }
        ui.onNodeWithText("RECEIVE").assertExists()
        ui.runOnUiThread { dispatcher.onBackPressed() }
        ui.onNodeWithText("HOME").assertExists()
    }
}
