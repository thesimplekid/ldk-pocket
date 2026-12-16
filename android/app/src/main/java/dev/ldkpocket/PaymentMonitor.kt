package dev.ldkpocket

import androidx.compose.runtime.*
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import uniffi.pocket.*

internal fun WalletModel.refreshInterval(streaming: Boolean): Long? =
    when (page) {
        Page.HOME -> if (streaming) 120_000L else 30_000L
        Page.CODE ->
            if (streaming && codes.none { it.method == PaymentMethod.ONCHAIN || it.label == "On-chain" })
                30_000L
            else 5_000L
        Page.TRACK ->
            if (streaming && items.firstOrNull { it.id == attempt }?.method != PaymentMethod.ONCHAIN)
                30_000L
            else 5_000L
        else -> null
    }

// One subscription per resumed wallet. Page changes only affect reconciliation.
internal suspend fun WalletModel.monitorPayments(active: Wallet, refresh: suspend () -> Unit) =
    coroutineScope {
        var streaming by mutableStateOf(false)
        val checks = Channel<Unit>(Channel.CONFLATED)
        launch {
            var retry = 2_000L
            while (wallet === active) {
                val events =
                    try {
                        active.subscribePayments()
                    } catch (_: PocketException.Denied) {
                        return@launch // Profiles saved before event support.
                    } catch (_: PocketException.Connection) {
                        return@launch
                    }
                events.use {
                    while (true) {
                        when (it.nextUpdate()) {
                            PaymentUpdate.UNAVAILABLE -> {
                                streaming = false
                                return@launch
                            }
                            PaymentUpdate.DISCONNECTED -> break
                            PaymentUpdate.CHANGED -> retry = 2_000L
                            PaymentUpdate.CONNECTED -> Unit
                        }
                        streaming = true
                        // Also catch payments missed before the subscription was established.
                        checks.trySend(Unit)
                    }
                }
                if (streaming) checks.trySend(Unit)
                streaming = false
                delay(retry)
                retry = (retry * 2).coerceAtMost(60_000L)
            }
        }
        launch {
            snapshotFlow { if (busy) null else refreshInterval(streaming) }.collectLatest { interval ->
                if (interval == null) return@collectLatest
                while (true) {
                    delay(interval)
                    checks.trySend(Unit)
                }
            }
        }
        for (check in checks) {
            // Keep a pending hint through a send, manual refresh or screen change.
            snapshotFlow { !busy && refreshInterval(streaming) != null }.first { it }
            if (wallet !== active) break
            checks.tryReceive() // Coalesce any further hints received while we were busy.
            runOperation(background = true, block = refresh)
        }
    }
