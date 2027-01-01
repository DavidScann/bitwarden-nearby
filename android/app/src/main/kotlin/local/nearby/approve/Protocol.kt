package local.nearby.approve

import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.math.BigInteger
import java.security.AlgorithmParameters
import java.security.KeyFactory
import java.security.PublicKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/** Must match nearbyd/src/protocol.rs byte for byte. */
object Protocol {
    const val ACTION = "Unlock Bitwarden"
    const val SIGNATURE = "SHA256withECDSA"

    fun transcript(tag: String, vararg fields: ByteArray): ByteArray {
        val bytes = ByteArrayOutputStream()
        val out = DataOutputStream(bytes)
        for (field in listOf(tag.toByteArray(), *fields)) {
            out.writeInt(field.size)
            out.write(field)
        }
        return bytes.toByteArray()
    }

    fun long(value: Long): ByteArray = ByteArray(8) { (value shr (56 - 8 * it)).toByte() }

    fun auth(server: ByteArray, serverNonce: ByteArray, nonce: ByteArray) =
        transcript("bwn/1/phone-auth", server, serverNonce, nonce)

    fun ready(link: ByteArray, serverNonce: ByteArray, nonce: ByteArray) =
        transcript("bwn/1/server-auth", link, serverNonce, nonce)

    fun pair(server: ByteArray, nonce: ByteArray, link: ByteArray, approve: ByteArray, name: String) =
        transcript("bwn/1/pair", server, nonce, link, approve, name.toByteArray())

    fun paired(server: ByteArray, nonce: ByteArray, link: ByteArray, approve: ByteArray) =
        transcript("bwn/1/paired", server, nonce, link, approve)

    fun request(session: ByteArray, id: ByteArray, host: String, user: String, action: String, ttlMs: Long) =
        transcript(
            "bwn/1/request", session, id, host.toByteArray(), user.toByteArray(), action.toByteArray(), long(ttlMs),
        )

    fun approve(server: ByteArray, id: ByteArray, host: String, user: String, action: String) =
        transcript("bwn/1/approve", server, id, host.toByteArray(), user.toByteArray(), action.toByteArray())

    fun deny(server: ByteArray, id: ByteArray) = transcript("bwn/1/deny", server, id)

    fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it) }

    fun unhex(text: String): ByteArray {
        require(text.length % 2 == 0 && text.all { it in "0123456789abcdefABCDEF" }) { "not hex" }
        return ByteArray(text.length / 2) { text.substring(2 * it, 2 * it + 2).toInt(16).toByte() }
    }

    fun mac(secret: ByteArray, message: ByteArray): ByteArray =
        Mac.getInstance("HmacSHA256").run { init(SecretKeySpec(secret, "HmacSHA256")); doFinal(message) }

    /** Uncompressed point: 0x04, x, y. */
    fun encode(key: PublicKey): ByteArray {
        fun fixed(n: BigInteger) = n.toByteArray().takeLast(32).toByteArray().let { ByteArray(32 - it.size) + it }
        val point = (key as ECPublicKey).w
        return byteArrayOf(4) + fixed(point.affineX) + fixed(point.affineY)
    }

    fun decode(bytes: ByteArray): PublicKey {
        require(bytes.size == 65 && bytes[0] == 4.toByte()) { "not a P-256 key" }
        val curve = AlgorithmParameters.getInstance("EC").run {
            init(ECGenParameterSpec("secp256r1"))
            getParameterSpec(ECParameterSpec::class.java)
        }
        val point = ECPoint(BigInteger(1, bytes.copyOfRange(1, 33)), BigInteger(1, bytes.copyOfRange(33, 65)))
        return KeyFactory.getInstance("EC").generatePublic(ECPublicKeySpec(point, curve))
    }

    fun verify(key: ByteArray, message: ByteArray, signature: String): Boolean = try {
        Signature.getInstance(SIGNATURE).run {
            initVerify(decode(key))
            update(message)
            verify(unhex(signature))
        }
    } catch (_: Exception) {
        false
    }
}
