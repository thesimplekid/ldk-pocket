package dev.ldkpocket

import org.junit.Assert.*
import org.junit.Test

class LockPolicyTest {
    @Test
    fun immediateLockOnNormalStop() {
        var now = 1_000L
        val policy = LockPolicy { now }
        assertEquals(
            StopDecision(LockAction.LOCK_NOW),
            policy.onStop(
                timeoutSeconds = 0,
                busy = false,
                saving = false,
                changingConfigurations = false,
            ),
        )
    }

    @Test
    fun configurationChangeDoesNotLock() {
        val policy = LockPolicy { 1_000L }
        assertEquals(
            StopDecision(LockAction.NONE),
            policy.onStop(
                timeoutSeconds = 0,
                busy = true,
                saving = false,
                changingConfigurations = true,
            ),
        )
    }

    @Test
    fun promptCancellationAfterStopLocksExistingWallet() {
        val policy = LockPolicy { 1_000L }
        policy.prompting = true
        assertEquals(
            StopDecision(LockAction.NONE),
            policy.onStop(
                timeoutSeconds = 0,
                busy = true,
                saving = false,
                changingConfigurations = false,
            ),
        )
        assertTrue(policy.stoppedDuringPrompt)
        assertTrue(policy.onPromptFailure(hasWallet = true))
        assertFalse(policy.prompting)
        assertFalse(policy.stoppedDuringPrompt)
    }

    @Test
    fun delayedTimeoutRespectsDeadlineOnStart() {
        var now = 10_000L
        val policy = LockPolicy { now }
        assertEquals(
            StopDecision(LockAction.SCHEDULE, 30_000L),
            policy.onStop(
                timeoutSeconds = 30,
                busy = false,
                saving = false,
                changingConfigurations = false,
            ),
        )
        now += 15_000L
        assertFalse(policy.onStart())

        assertEquals(
            StopDecision(LockAction.SCHEDULE, 30_000L),
            policy.onStop(
                timeoutSeconds = 30,
                busy = false,
                saving = false,
                changingConfigurations = false,
            ),
        )
        now += 30_000L
        assertTrue(policy.onStart())
    }

    @Test
    fun externalFlowGraceStaysUnlockedWithinBoundAndLocksAfter() {
        var now = 5_000L
        val policy = LockPolicy { now }
        policy.beginExternalFlow(maxGraceMillis = 30_000L)
        assertEquals(
            StopDecision(LockAction.SCHEDULE, 30_000L),
            policy.onStop(
                timeoutSeconds = 0,
                busy = false,
                saving = false,
                changingConfigurations = false,
            ),
        )
        now += 10_000L
        assertFalse(policy.onStart())
        // Grace is cleared after returning; next normal stop locks immediately.
        assertEquals(
            StopDecision(LockAction.LOCK_NOW),
            policy.onStop(
                timeoutSeconds = 0,
                busy = false,
                saving = false,
                changingConfigurations = false,
            ),
        )

        policy.beginExternalFlow(maxGraceMillis = 30_000L)
        policy.onStop(
            timeoutSeconds = 0,
            busy = false,
            saving = false,
            changingConfigurations = false,
        )
        now += 31_000L
        assertTrue(policy.onStart())
    }

    @Test
    fun busyLocksImmediatelyUnlessSaving() {
        val policy = LockPolicy { 1_000L }
        assertEquals(
            StopDecision(LockAction.LOCK_NOW),
            policy.onStop(
                timeoutSeconds = 60,
                busy = true,
                saving = false,
                changingConfigurations = false,
            ),
        )
        assertEquals(
            StopDecision(LockAction.SCHEDULE, 60_000L),
            policy.onStop(
                timeoutSeconds = 60,
                busy = true,
                saving = true,
                changingConfigurations = false,
            ),
        )
    }
}
