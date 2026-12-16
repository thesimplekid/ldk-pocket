package dev.ldkpocket

internal enum class LockAction {
    NONE,
    LOCK_NOW,
    SCHEDULE,
}

internal data class StopDecision(val action: LockAction, val delayMillis: Long = 0L)

internal class LockPolicy(private val clock: () -> Long) {
    var deadline: Long = Long.MAX_VALUE
        private set
    var prompting: Boolean = false
    var stoppedDuringPrompt: Boolean = false
    var graceUntil: Long = 0L
        private set

    fun beginExternalFlow(maxGraceMillis: Long = 30_000L) {
        graceUntil = clock() + maxGraceMillis
    }

    fun onStop(
        timeoutSeconds: Long,
        busy: Boolean,
        saving: Boolean,
        changingConfigurations: Boolean,
    ): StopDecision {
        if (changingConfigurations) return StopDecision(LockAction.NONE)
        if (prompting) {
            stoppedDuringPrompt = true
            return StopDecision(LockAction.NONE)
        }
        val now = clock()
        val graceRemaining = (graceUntil - now).coerceAtLeast(0L)
        if (timeoutSeconds == 0L && graceRemaining == 0L) {
            return StopDecision(LockAction.LOCK_NOW)
        }
        if (busy && !saving && graceRemaining == 0L) {
            return StopDecision(LockAction.LOCK_NOW)
        }
        val delayMillis = maxOf(timeoutSeconds * 1000L, graceRemaining)
        deadline = now + delayMillis
        return StopDecision(LockAction.SCHEDULE, delayMillis)
    }

    fun onStart(): Boolean {
        val expired = clock() >= deadline
        deadline = Long.MAX_VALUE
        graceUntil = 0L
        return expired
    }

    fun onPromptFailure(hasWallet: Boolean): Boolean {
        prompting = false
        val shouldLock = stoppedDuringPrompt && hasWallet
        stoppedDuringPrompt = false
        return shouldLock
    }

    fun onPromptEnd() {
        prompting = false
        stoppedDuringPrompt = false
    }

    fun reset() {
        deadline = Long.MAX_VALUE
        graceUntil = 0L
        prompting = false
        stoppedDuringPrompt = false
    }
}
