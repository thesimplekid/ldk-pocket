package dev.ldkpocket

import android.graphics.Bitmap
import android.provider.Settings
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import uniffi.pocket.*

class VisualTest {
    @get:Rule val ui = createAndroidComposeRule<GalleryActivity>()

    @Test
    fun submissionOutcomes() {
        val summary = Summary(PaymentMethod.BOLT11, "₿500", "demo", "", "", "regtest")
        val rejected = submissionIssue(summary, PocketException.Request("Expired"))
        assertEquals(PaymentStatus.FAILED, rejected.status)
        assertEquals("Expired", rejected.reason)
        assertEquals(summary.value, rejected.value)
        assertEquals(summary.method, rejected.method)
        for (error in
            listOf(
                PocketException.Uncertain("Unknown"),
                PocketException.Duplicate("Duplicate"),
                PocketException.Storage("Storage"),
                IllegalStateException(),
            )) {
            assertEquals(PaymentStatus.UNKNOWN, submissionIssue(summary, error).status)
        }
    }

    @Test
    fun gallery() {
        val dir = File(ui.activity.cacheDir, "visual").apply { mkdirs() }
        for (dark in listOf(false, true)) {
            val theme = if (dark) "dark" else "light"
            for (scene in GalleryActivity.Scene.entries) {
                ui.runOnUiThread {
                    ui.activity.dark = dark
                    ui.activity.scene = scene
                }
                ui.waitForIdle()
                ui.onNodeWithText(
                        "DEMO   /   " + scene.name + "   ·   " + if (dark) "Dark" else "Light"
                    )
                    .assertExists()
                if (scene == GalleryActivity.Scene.HOME || scene == GalleryActivity.Scene.MASKED) {
                    assertEquals(
                        ui.onNodeWithText("Send").fetchSemanticsNode().size.height,
                        ui.onNodeWithText("Receive").fetchSemanticsNode().size.height,
                    )
                    ui.onNodeWithContentDescription("Scan payment QR code")
                        .assertIsEnabled()
                        .assertHasClickAction()
                }
                if (scene == GalleryActivity.Scene.MASKED) {
                    ui.onNodeWithText("₿", substring = true).assertDoesNotExist()
                }
                if (scene == GalleryActivity.Scene.PENDING) {
                    val scale =
                        Settings.Global.getFloat(
                            ui.activity.contentResolver,
                            Settings.Global.ANIMATOR_DURATION_SCALE,
                            1f,
                        )
                    val spinner =
                        ui.onNode(
                            SemanticsMatcher.keyIsDefined(SemanticsProperties.ProgressBarRangeInfo)
                        )
                    if (scale == 0f) spinner.assertDoesNotExist() else spinner.assertExists()
                    ui.onNodeWithText("Payment pending").assertIsDisplayed()
                    ui.onNodeWithText("Back home").assertIsDisplayed()
                    ui.onNodeWithText("₿1,200").assertIsDisplayed()
                }
                if (scene == GalleryActivity.Scene.FAILED || scene == GalleryActivity.Scene.ERROR) {
                    if (scene == GalleryActivity.Scene.FAILED) {
                        ui.onNodeWithText("Payment failed").assertIsDisplayed()
                        ui.onNodeWithText("The payment request has expired.").assertIsDisplayed()
                    } else {
                        ui.onNodeWithText("Payment status unknown").assertIsDisplayed()
                        ui.onNodeWithText("Check your node", substring = true).assertIsDisplayed()
                    }
                    ui.onNodeWithText("Back home").assertIsEnabled()
                    ui.onNodeWithText("Payment sent").assertDoesNotExist()
                    ui.onNodeWithText("Payment pending").assertDoesNotExist()
                }
                if (scene == GalleryActivity.Scene.RECEIVE) {
                    ui.onNodeWithText("Lightning").assertHasClickAction()
                    ui.onNodeWithText("Any amount").assertIsDisplayed()
                    ui.onNodeWithText("On-chain").assertDoesNotExist()
                    ui.onNodeWithText("Connect a chain server", substring = true)
                        .assertDoesNotExist()
                }
                val bitmap = ui.onRoot().captureToImage().asAndroidBitmap()
                File(dir, "$theme-${scene.name.lowercase()}.png").outputStream().use {
                    check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it))
                }
            }
        }
    }
}
