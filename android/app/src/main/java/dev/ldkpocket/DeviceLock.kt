package dev.ldkpocket

import android.app.Activity
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine

private const val ALIAS = "ldk-pocket.connection.v1"

// Bind each seal/unseal to an individual system authentication operation.
internal suspend fun Activity.authenticate(
    envelope: ByteArray?,
    title: String,
    reuse: Boolean,
): Cipher {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    val key =
        if (envelope == null && !reuse) {
            val params =
                KeyGenParameterSpec.Builder(
                        ALIAS,
                        KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                    )
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .setUserAuthenticationRequired(true)
                    .setUserAuthenticationParameters(
                        0,
                        KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL,
                    )
                    .build()
            KeyGenerator.getInstance("AES", "AndroidKeyStore").run {
                init(params)
                generateKey()
            }
        } else store.getKey(ALIAS, null) as SecretKey

    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    if (envelope == null) cipher.init(Cipher.ENCRYPT_MODE, key)
    else cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, envelope, 0, 12))
    val prompt =
        BiometricPrompt.Builder(this)
            .setTitle(title)
            .setAllowedAuthenticators(
                Authenticators.BIOMETRIC_STRONG or Authenticators.DEVICE_CREDENTIAL
            )
            .build()
    return suspendCancellableCoroutine { cont ->
        val signal = CancellationSignal()
        cont.invokeOnCancellation { signal.cancel() }
        prompt.authenticate(
            BiometricPrompt.CryptoObject(cipher),
            signal,
            mainExecutor,
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(
                    result: BiometricPrompt.AuthenticationResult
                ) {
                    if (cont.isActive) cont.resume(requireNotNull(result.cryptoObject?.cipher))
                }

                override fun onAuthenticationError(code: Int, message: CharSequence) {
                    if (cont.isActive) cont.resumeWithException(UnlockFailure(message.toString()))
                }
            },
        )
    }
}

internal class UnlockFailure(message: String) : Exception(message)

internal fun forgetKey() {
    KeyStore.getInstance("AndroidKeyStore").apply {
        load(null)
        deleteEntry(ALIAS)
    }
}
