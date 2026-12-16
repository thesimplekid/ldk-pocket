package dev.ldkpocket

import org.junit.Assert.*
import org.junit.Test
import uniffi.pocket.*

class BindingsTest {
    private val fixtureCert =
        """
        -----BEGIN CERTIFICATE-----
        MIIBiTCCAS+gAwIBAgIUBlrJbDWBffJrsYsRWliHfbW0mF8wCgYIKoZIzj0EAwIw
        GjEYMBYGA1UEAwwPZXhhbXBsZS5pbnZhbGlkMB4XDTI2MTIxNjEyMDE1OVoXDTI2
        MTIxNzEyMDE1OVowGjEYMBYGA1UEAwwPZXhhbXBsZS5pbnZhbGlkMFkwEwYHKoZI
        zj0CAQYIKoZIzj0DAQcDQgAEz4YQ5ndS2dzezKgcUaQUCmw8KVlpzyI0bTDY2hln
        QBEQx9UtEFlnWzl7E+KSyuH/LDO1A9wCh0Zdg1SzIZHPi6NTMFEwHQYDVR0OBBYE
        FJ7Qr5OLRKzEMaCyqLes5fQ+eahCMB8GA1UdIwQYMBaAFJ7Qr5OLRKzEMaCyqLes
        5fQ+eahCMA8GA1UdEwEB/wQFMAMBAf8wCgYIKoZIzj0EAwIDSAAwRQIgDc0cJWld
        dsatQOW7FTgyIPmdWWIUyXLCsUKkveCOSlUCIQC7+2n5KE4WYKQN37MyikeDa1Iq
        e0o2ehNEzboKHwzSfw==
        -----END CERTIFICATE-----
        """
            .trimIndent()

    @Test
    fun rejectsOnionBeforeAnyConnectionOrCredentialParsing() {
        val failure =
            assertThrows(PocketException.Tor::class.java) {
                Wallet.manual("https://example.onion:3536", "", "")
            }
        assertTrue(failure.message.orEmpty().contains("Tor"))
    }

    @Test
    fun rejectsUnknownPairingVersion() {
        assertThrows(PocketException.Pairing::class.java) { Wallet.scan("ldkpocket:2:{}") }
    }

    @Test
    fun rejectsMalformedPemCertificateAtPairing() {
        val token = "0202016100000620" + "00".repeat(32)
        assertThrows(PocketException.Credentials::class.java) {
            Wallet.manual("https://example.invalid:3536", "-----BEGIN CERTIFICATE-----", token)
        }
    }

    @Test
    fun paymentProfileRoundTripsThroughRust() {
        // Syntactically valid fixture with a zero signature. No network requests.
        val token = "0202016100000620" + "00".repeat(32)
        val endpoint = "tor+https://example.onion:3536"
        Wallet.manual(endpoint, fixtureCert, token).use { assertFalse(it.canPay()) }
        Wallet.spending(endpoint, fixtureCert, token).use { wallet ->
            val bytes = wallet.exportForEncryption()
            assertFalse(bytes.decodeToString().contains(token))
            Wallet.restore(bytes).use { restored ->
                assertTrue(restored.canPay())
                assertTrue(restored.usesTor())
                assertEquals("example.onion:3536", restored.server())
            }
        }
    }
}
