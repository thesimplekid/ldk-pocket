package dev.ldkpocket

import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.lifecycle.lifecycleScope
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import uniffi.pocket.*

class PaymentMonitorTest {
    @get:Rule val ui = createAndroidComposeRule<GalleryActivity>()

    @Test
    fun eventsSurviveBusyWalletAndReconnectAcrossPages() {
        val updates = Channel<PaymentUpdate>(Channel.UNLIMITED)
        val subscriptions = AtomicInteger()
        val closed = AtomicInteger()
        val checks = AtomicInteger()
        val active =
            object : Wallet(NoHandle) {
                override fun subscribePayments(): PaymentEvents {
                    subscriptions.incrementAndGet()
                    return object : PaymentEvents(NoHandle) {
                        override suspend fun nextUpdate() = updates.receive()

                        override fun destroy() {
                            closed.incrementAndGet()
                            super.destroy()
                        }
                    }
                }
            }
        val model = WalletModel()
        lateinit var monitor: Job
        ui.runOnUiThread {
            model.wallet = active
            monitor =
                ui.activity.lifecycleScope.launch {
                    model.monitorPayments(active) { checks.incrementAndGet() }
                }
        }
        updates.trySend(PaymentUpdate.CONNECTED)
        ui.waitUntil(5000) { checks.get() == 1 }
        ui.runOnUiThread {
            model.navigate(Page.CODE)
            model.busy = true
        }
        updates.trySend(PaymentUpdate.CHANGED)
        updates.trySend(PaymentUpdate.CHANGED)
        updates.trySend(PaymentUpdate.DISCONNECTED)
        ui.waitUntil(5000) { closed.get() == 1 }
        assertEquals(1, checks.get())
        ui.runOnUiThread { model.busy = false }
        ui.waitUntil(5000) { checks.get() == 2 }
        updates.trySend(PaymentUpdate.CONNECTED)
        ui.waitUntil(8000) { checks.get() == 3 }
        assertEquals(2, subscriptions.get())
        ui.runOnUiThread { monitor.cancel() }
        ui.waitUntil(5000) { closed.get() == 2 }
    }
}
