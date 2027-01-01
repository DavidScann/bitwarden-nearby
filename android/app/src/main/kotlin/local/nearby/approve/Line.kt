package local.nearby.approve

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothSocket
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.IOException
import java.io.InputStream
import java.security.SecureRandom
import java.util.UUID
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit

// RFCOMM has no SO_TIMEOUT. Closing the socket aborts blocked connect, read and write calls.
private val timer = ScheduledThreadPoolExecutor(1) { task ->
    Thread(task, "nearby-timeouts").apply { isDaemon = true }
}.apply { removeOnCancelPolicy = true }

internal fun <T> Closeable.withTimeout(ms: Int, action: () -> T): T {
    val alarm = timer.schedule({ close() }, ms.toLong(), TimeUnit.MILLISECONDS)
    return try {
        action()
    } finally {
        alarm.cancel(false)
    }
}

internal fun readMessage(input: InputStream): JSONObject {
    val bytes = ByteArrayOutputStream()
    while (true) {
        val byte = input.read()
        if (byte < 0) throw IOException("connection closed")
        if (byte == 10) return JSONObject(bytes.toString("UTF-8"))
        if (bytes.size() >= 4096) throw IOException("line too long")
        bytes.write(byte)
    }
}

/** One secure RFCOMM connection. The Bluetooth address only selects the transport. */
class Line private constructor(private val socket: BluetoothSocket, private val computer: Computer) : Closeable {
    private val input = BufferedInputStream(socket.inputStream)
    lateinit var serverNonce: ByteArray
        private set
    lateinit var session: ByteArray
        private set

    @Synchronized
    fun send(vararg fields: Pair<String, Any>) {
        val text = JSONObject(fields.toMap()).toString() + "\n"
        socket.withTimeout(4000) {
            socket.outputStream.run { write(text.toByteArray()); flush() }
        }
    }

    fun receive(timeoutMs: Int): JSONObject = socket.withTimeout(timeoutMs) { readMessage(input) }

    /** Prove who this phone is, then check that the computer is the paired one. */
    fun authenticate(linkAlias: String) {
        val nonce = ByteArray(32).also(SecureRandom()::nextBytes)
        val link = Keys.public(linkAlias)
        val sig = Keys.sign(linkAlias, Protocol.auth(computer.key, serverNonce, nonce))
        send("t" to "auth", "link" to Protocol.hex(link), "nonce" to Protocol.hex(nonce), "sig" to sig)
        val ready = receive(8000)
        val proof = Protocol.ready(link, serverNonce, nonce)
        if (ready.getString("t") != "ready" || !Protocol.verify(computer.key, proof, ready.getString("sig"))) {
            throw IOException("not the paired computer")
        }
        session = serverNonce + nonce
    }

    override fun close() = socket.close()

    companion object {
        private val service = UUID.fromString("37457a6a-198d-4fb6-8a4a-504790364cd4")

        @SuppressLint("MissingPermission") // Callers select from bonded devices with BLUETOOTH_CONNECT.
        fun open(device: BluetoothDevice, computer: Computer, opening: (BluetoothSocket) -> Unit = {}): Line {
            if (device.bondState != BluetoothDevice.BOND_BONDED) throw IOException("not Bluetooth paired")
            val socket = device.createRfcommSocketToServiceRecord(service)
            try {
                opening(socket)
                socket.withTimeout(12000) { socket.connect() }
                val line = Line(socket, computer)
                val hello = line.receive(5000)
                if (hello.getString("t") != "hello" || hello.getInt("v") != 1 ||
                    !Protocol.unhex(hello.getString("server")).contentEquals(computer.key)
                ) throw IOException("a different computer answered")
                line.serverNonce = Protocol.unhex(hello.getString("nonce"))
                return line
            } catch (e: Exception) {
                socket.close()
                throw e
            }
        }
    }
}
