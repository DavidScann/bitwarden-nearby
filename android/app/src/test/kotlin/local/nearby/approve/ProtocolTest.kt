package local.nearby.approve

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.Signature
import java.security.spec.ECGenParameterSpec

class ProtocolTest {
    private fun sha(bytes: ByteArray) = Protocol.hex(MessageDigest.getInstance("SHA-256").digest(bytes))
    private fun fill(n: Int, size: Int = 32) = ByteArray(size) { n.toByte() }

    /** The same values are asserted in nearbyd/tests/vectors.rs. */
    @Test
    fun messagesMatchTheComputer() {
        val all = listOf(
            Protocol.auth(fill(1, 65), fill(2), fill(3)),
            Protocol.ready(fill(1, 65), fill(2), fill(3)),
            Protocol.pair(fill(1, 65), fill(2), fill(3, 65), fill(4, 65), "Phone é"),
            Protocol.paired(fill(1, 65), fill(2), fill(3, 65), fill(4, 65)),
            Protocol.request(fill(1, 64), fill(2), "pc", "me", Protocol.ACTION, 30_000),
            Protocol.approve(fill(1, 65), fill(2), "pc", "me", Protocol.ACTION),
            Protocol.deny(fill(1, 65), fill(2)),
        )
        assertEquals(VECTOR, sha(all.reduce(ByteArray::plus)))
    }

    @Test
    fun keysRoundTripAndSignaturesVerify() {
        repeat(20) {
            val pair = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1")) }.generateKeyPair()
            val encoded = Protocol.encode(pair.public)
            assertEquals(65, encoded.size)
            assertArrayEquals(encoded, Protocol.encode(Protocol.decode(encoded)))
            val sig = Signature.getInstance(Protocol.SIGNATURE).run {
                initSign(pair.private); update(fill(9)); Protocol.hex(sign())
            }
            assertTrue(Protocol.verify(encoded, fill(9), sig))
            assertFalse(Protocol.verify(encoded, fill(8), sig))
            assertFalse(Protocol.verify(encoded, fill(9), "zz"))
        }
    }

    private companion object {
        const val VECTOR = "5120e40d4dffba449ee6bb2d8af91d0ce4ca7455eeb19e852a1a1da8212121d6"
    }
}
