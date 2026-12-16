package dev.ldkpocket

import android.os.SystemClock
import android.view.HapticFeedbackConstants
import androidx.compose.runtime.*
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import javax.crypto.Cipher
import kotlinx.coroutines.*
import uniffi.pocket.*

// Confirmation can fail before there is a local activity row.
internal data class SendIssue(
    val value: String,
    val method: PaymentMethod,
    val status: PaymentStatus,
    val reason: String?,
)

internal fun submissionIssue(summary: Summary, error: Exception): SendIssue {
    // Only definite rejections may be presented as failures.
    val status =
        when (error) {
            is PocketException.Request,
            is PocketException.Denied,
            is PocketException.Network,
            is PocketException.Connection,
            is PocketException.Tor -> PaymentStatus.FAILED
            else -> PaymentStatus.UNKNOWN
        }
    val reason =
        when {
            status == PaymentStatus.FAILED -> error.message
            error is PocketException.Duplicate -> error.message
            else -> null
        }
    return SendIssue(summary.value, summary.method, status, reason)
}

internal class WalletModel : ViewModel() {
    var envelope by mutableStateOf<ByteArray?>(null)
    var ready by mutableStateOf(false)
    var balances by mutableStateOf<Balances?>(null)
    var wallet by mutableStateOf<Wallet?>(null)
    var page by mutableStateOf(Page.HOME)
    var settings by mutableStateOf<Preferences?>(null)
    var items by mutableStateOf(listOf<ActivityItem>())
    var review by mutableStateOf<Review?>(null)
    var codes by mutableStateOf(listOf<PaymentCode>())
    var pending by mutableStateOf("")
    var hint by mutableStateOf<PaymentHint?>(null)
    var masked by mutableStateOf<Boolean?>(null)
    var attempt by mutableStateOf<String?>(null)
    var sendIssue by mutableStateOf<SendIssue?>(null)
    var previous = emptyList<String>()
    var result by mutableStateOf<ActivityItem?>(null)
    var scanned by mutableStateOf<Wallet?>(null)
        private set

    var message by mutableStateOf("")
    var busy by mutableStateOf(false)
    var session by mutableIntStateOf(0)

    val backBlocked: Boolean
        get() = busy && page != Page.CODE

    val lockPolicy = LockPolicy(SystemClock::elapsedRealtime)
    private var lockTimer: Job? = null
    private var operation: Job? = null
    private var saving = false

    fun updateScanned(candidate: Wallet?) {
        if (scanned !== candidate) scanned?.close()
        scanned = candidate
    }

    fun takeScanned(): Wallet? {
        val current = scanned
        scanned = null
        return current
    }

    private var lastFeedback: PaymentStatus? = null

    // Keep this in the session so that rotation and polling cannot replay a cue.
    fun takePaymentFeedback(status: PaymentStatus): Int? {
        if (status == lastFeedback) return null
        val cue =
            when (status) {
                PaymentStatus.SUCCEEDED -> HapticFeedbackConstants.CONFIRM
                PaymentStatus.FAILED -> HapticFeedbackConstants.REJECT
                else -> return null
            }
        lastFeedback = status
        return cue
    }

    fun navigate(to: Page, clearMessage: Boolean = true) {
        page = to
        if (clearMessage) message = ""
        if (to != Page.REVIEW) {
            review?.close()
            review = null
        }
        if (to != Page.TRACK) sendIssue = null
        if (to != Page.CODE) codes = emptyList()
        if (to == Page.HOME) {
            pending = ""
            hint = null
            lastFeedback = null
            attempt = null
            result = null
            previous = emptyList()
        }
    }

    suspend fun checkSettlement(
        lookup: suspend (String?, List<PaymentCode>, List<String>) -> String?
    ) {
        val screen = page
        if (screen != Page.CODE && screen != Page.TRACK) return
        val id = lookup(attempt, codes, previous) ?: return
        // Back can dismiss the QR while the wallet is looking up the receipt.
        if (page != screen) return
        result = items.firstOrNull { it.id == id } ?: return
        navigate(Page.SUCCESS)
    }

    fun runOperation(background: Boolean = false, block: suspend () -> Unit) {
        if (busy) return
        busy = true
        if (!background) message = ""
        operation = viewModelScope.launch {
            try {
                block()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (!background || message.isEmpty()) {
                    message =
                        when (e) {
                            is PocketException,
                            is UnlockFailure -> e.message.orEmpty()
                            else ->
                                "Operation failed. Check system authentication and device storage."
                        }
                }
            } finally {
                if (isActive) busy = false
            }
        }
    }

    suspend fun sealAndSave(candidate: Wallet, path: String, cipher: Cipher) {
        val plain = candidate.exportForEncryption()
        val sealedData =
            try {
                cipher.iv + cipher.doFinal(plain)
            } finally {
                plain.fill(0)
            }
        saving = true
        try {
            withContext(NonCancellable) {
                withContext(Dispatchers.IO) { saveSealed(path, sealedData) }
                envelope = sealedData
            }
        } finally {
            saving = false
            if (!currentCoroutineContext().isActive) busy = false
        }
        currentCoroutineContext().ensureActive()
    }

    fun lock() {
        lockTimer?.cancel()
        lockTimer = null
        operation?.cancel()
        operation = null
        lockPolicy.reset()
        masked = null
        settings = null
        items = emptyList()
        navigate(Page.HOME)
        updateScanned(null)
        wallet?.close()
        wallet = null
        balances = null
        busy = saving
        session++
        message = ""
    }

    fun onActivityStop(changingConfigurations: Boolean) {
        val decision =
            lockPolicy.onStop(
                timeoutSeconds = settings?.timeoutSeconds?.toLong() ?: 0L,
                busy = busy,
                saving = saving,
                changingConfigurations = changingConfigurations,
            )
        when (decision.action) {
            LockAction.NONE -> Unit
            LockAction.LOCK_NOW -> lock()
            LockAction.SCHEDULE -> {
                lockTimer?.cancel()
                lockTimer = viewModelScope.launch {
                    delay(decision.delayMillis)
                    lock()
                }
            }
        }
    }

    fun onActivityStart() {
        lockTimer?.cancel()
        lockTimer = null
        if (lockPolicy.onStart()) lock()
    }

    override fun onCleared() {
        lock()
        super.onCleared()
    }
}
