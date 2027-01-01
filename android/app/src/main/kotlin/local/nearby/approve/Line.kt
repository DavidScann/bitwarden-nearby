package local.nearby.approve

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothSocket
import android.net.Network
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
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

/** One RFCOMM or TCP connection. The address only selects the transport, the keys establish identity. */
class Line private constructor(
    private val socket: Closeable,
    stream: InputStream,
    private val output: OutputStream,
    private val computer: Computer,
) : Closeable {
    private val input = BufferedInputStream(stream)
    lateinit var serverNonce: ByteArray
        private set
    lateinit var session: ByteArray
        private set

    @Synchronized
    fun send(vararg fields: Pair<String, Any>) {
        val text = JSONObject(fields.toMap()).toString() + "\n"
        socket.withTimeout(4000) {
            output.run { write(text.toByteArray()); flush() }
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
        fun open(device: BluetoothDevice, computer: Computer, opening: (Closeable) -> Unit = {}): Line {
            if (device.bondState != BluetoothDevice.BOND_BONDED) throw IOException("not Bluetooth paired")
            val socket = device.createRfcommSocketToServiceRecord(service)
            return greet(socket, computer, opening) {
                socket.withTimeout(12000) { socket.connect() }
                socket.inputStream to socket.outputStream
            }
        }

        /** Tries each of the computer's addresses on [network], which keeps the traffic on Wi-Fi. */
        fun open(network: Network, computer: Computer, opening: (Closeable) -> Unit = {}): Line {
            var last: Exception = IOException("no address")
            for (host in computer.hosts) {
                try {
                    val socket = network.socketFactory.createSocket()
                    return greet(socket, computer, opening) {
                        socket.connect(InetSocketAddress(network.getByName(host), computer.port), 4000)
                        socket.tcpNoDelay = true
                        socket.getInputStream() to socket.getOutputStream()
                    }
                } catch (e: Exception) {
                    last = e
                }
            }
            throw last
        }

        private fun greet(
            socket: Closeable,
            computer: Computer,
            opening: (Closeable) -> Unit,
            connect: () -> Pair<InputStream, OutputStream>,
        ): Line {
            try {
                opening(socket)
                val (input, output) = connect()
                val line = Line(socket, input, output, computer)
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
