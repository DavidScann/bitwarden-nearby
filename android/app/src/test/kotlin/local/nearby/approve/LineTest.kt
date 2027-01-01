package local.nearby.approve

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.Closeable
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class LineTest {
    @Test
    fun readsOneUtf8MessageAtATime() {
        val input = "{\"host\":\"máy tính\"}\n{\"t\":\"ping\"}\n".byteInputStream()
        assertEquals("máy tính", readMessage(input).getString("host"))
        assertEquals("ping", readMessage(input).getString("t"))
        assertThrows(IOException::class.java) { readMessage(input) }
    }

    @Test
    fun rejectsTruncatedAndOversizedFrames() {
        assertThrows(IOException::class.java) { readMessage("{}".byteInputStream()) }
        assertThrows(IOException::class.java) { readMessage((" ".repeat(4096) + "{}\n").byteInputStream()) }
    }

    @Test
    fun timeoutClosesOnlyAStalledSocket() {
        val stalled = CountDownLatch(1)
        Closeable { stalled.countDown() }.withTimeout(30) {
            assertTrue(stalled.await(2, TimeUnit.SECONDS))
        }
        val healthy = CountDownLatch(1)
        assertEquals(42, Closeable { healthy.countDown() }.withTimeout(100) { 42 })
        assertFalse(healthy.await(200, TimeUnit.MILLISECONDS))
    }
}
