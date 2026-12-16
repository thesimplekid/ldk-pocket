package dev.ldkpocket

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.*
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.*
import uniffi.pocket.*

private const val WATCH_KEY = "ldk-pocket.watch.v1"
private const val JOB = 112
private const val CHANNEL = "receipts"
internal const val STORE_FILE = "pocket.redb"

private fun keyStore() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

private fun watchKey(create: Boolean): SecretKey? {
    val key = keyStore().getKey(WATCH_KEY, null) as? SecretKey
    if (key != null || !create) return key
    return KeyGenerator.getInstance("AES", "AndroidKeyStore").run {
        init(
            KeyGenParameterSpec.Builder(
                    WATCH_KEY,
                    KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        generateKey()
    }
}

private fun encryptWatch(data: ByteArray, key: SecretKey): ByteArray =
    try {
        Cipher.getInstance("AES/GCM/NoPadding").run {
            init(Cipher.ENCRYPT_MODE, key)
            iv + doFinal(data)
        }
    } finally {
        data.fill(0)
    }

private fun decryptWatch(sealed: ByteArray, key: SecretKey): ByteArray =
    Cipher.getInstance("AES/GCM/NoPadding").run {
        init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, 12))
        doFinal(sealed, 12, sealed.size - 12)
    }

internal fun Context.stopWatch() {
    getSystemService(JobScheduler::class.java).cancel(JOB)
    keyStore().deleteEntry(WATCH_KEY)
    getSystemService(NotificationManager::class.java).cancel(JOB)
}

internal fun Context.configureWatch(wallet: Wallet, path: String) {
    val existingSealed = readWatch(path)
    val existingPlain =
        if (existingSealed != null) {
            runCatching {
                    val key = watchKey(false) ?: return@runCatching null
                    decryptWatch(existingSealed, key)
                }
                .getOrNull()
        } else null
    val exported =
        try {
            wallet.exportWatch(path, existingPlain)
        } finally {
            existingPlain?.fill(0)
        }
    when (exported) {
        WatchExport.Disabled -> {
            replaceWatch(path, null, null)
            stopWatch()
            return
        }
        WatchExport.Unchanged -> Unit
        is WatchExport.Updated -> {
            val key = requireNotNull(watchKey(true))
            val sealed = encryptWatch(exported.payload, key)
            replaceWatch(path, null, sealed)
        }
    }
    val service = getSystemService(JobScheduler::class.java)
    if (service.getPendingJob(JOB) == null) {
        val config =
            JobInfo.Builder(JOB, ComponentName(this, WatchJob::class.java))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setPeriodic(15 * 60_000L)
                .build()
        check(service.schedule(config) == JobScheduler.RESULT_SUCCESS)
    }
}

class WatchJob : JobService() {
    private var running: Job? = null

    override fun onStartJob(params: JobParameters): Boolean {
        running =
            CoroutineScope(Dispatchers.IO).launch {
                var retry = false
                try {
                    configureTorDirectory(noBackupFilesDir.resolve("arti").path)
                    val path = noBackupFilesDir.resolve(STORE_FILE).path
                    val data = readWatch(path) ?: return@launch
                    val key = watchKey(false) ?: return@launch
                    val plain = decryptWatch(data, key)
                    val result =
                        try {
                            pollWatch(plain)
                        } finally {
                            plain.fill(0)
                        }
                    ensureActive()
                    val updated = result.updated
                    if (updated != null) {
                        val saved = replaceWatch(path, data, encryptWatch(updated, key))
                        if (saved && result.notify) notifyPayment()
                    }
                } catch (e: PocketException) {
                    retry =
                        e is PocketException.Connection ||
                            e is PocketException.Tor ||
                            e is PocketException.Sync ||
                            e is PocketException.Backend
                } catch (_: CancellationException) {
                    return@launch
                } catch (_: Exception) {
                    retry = false
                } finally {
                    if (isActive) jobFinished(params, retry)
                }
            }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        running?.cancel()
        return false
    }

    private fun notifyPayment() {
        val manager = getSystemService(NotificationManager::class.java)
        if (!manager.areNotificationsEnabled()) return
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Payments", NotificationManager.IMPORTANCE_DEFAULT)
        )
        val intent =
            PendingIntent.getActivity(
                this,
                0,
                Intent(this, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE,
            )
        manager.notify(
            JOB,
            Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_notify_more)
                .setContentTitle("Payment received")
                .setContentText("Unlock LDK Pocket to view activity.")
                .setContentIntent(intent)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setAutoCancel(true)
                .build(),
        )
    }
}
