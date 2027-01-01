package local.nearby.approve

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothSocket
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import java.io.IOException
import org.json.JSONObject

/** A request the user has not answered yet. */
class Approval(val id: ByteArray, val computer: Computer, val host: String, val user: String, val action: String, ttlMs: Long) {
    private val deadline = SystemClock.elapsedRealtime() + ttlMs
    val leftMs get() = deadline - SystemClock.elapsedRealtime()
    val message get() = Protocol.approve(computer.key, id, host, user, action)
}

/** Keeps one connection to the paired computer over Bluetooth and shows its requests. */
class LinkService : Service() {
    private val lock = Object()
    private val main = Handler(Looper.getMainLooper())
    private lateinit var store: Store
    private lateinit var notes: NotificationManager
    private var socket: BluetoothSocket? = null
    private var revision = 0
    private var line: Line? = null
    private var hurry = false
    private var stopped = false

    private val changes = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == BluetoothAdapter.ACTION_STATE_CHANGED &&
                intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, -1) == BluetoothAdapter.STATE_OFF
            ) resetConnection() else wake {}
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        store = Store(this)
        notes = getSystemService(NotificationManager::class.java)
        notes.createNotificationChannel(NotificationChannel(STATUS, "Connection", NotificationManager.IMPORTANCE_MIN))
        notes.createNotificationChannel(
            NotificationChannel(REQUESTS, "Unlock requests", NotificationManager.IMPORTANCE_HIGH).apply {
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
                enableVibration(true)
            },
        )
        startForeground(1, status("Not connected"), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        current = this
        val filter = IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(BluetoothAdapter.ACTION_STATE_CHANGED) }
        // Bluetooth state changes come from a privileged process outside the system UID.
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(changes, filter, RECEIVER_EXPORTED)
        else registerReceiver(changes, filter)
        Thread(::run, "link").start()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (store.computer == null || store.address == null) stopSelf() else wake {}
        return START_STICKY
    }

    override fun onDestroy() {
        unregisterReceiver(changes)
        wake {
            stopped = true
            revision++
            runCatching { socket?.close() }
        }
        if (current === this) current = null
        connected = false
        finish(null)
    }

    private fun wake(change: () -> Unit) = synchronized(lock) {
        change()
        hurry = true
        lock.notifyAll()
    }

    private fun resetConnection() = wake {
        revision++
        runCatching { socket?.close() }
    }

    private fun run() {
        var delay = FIRST_RETRY
        while (true) {
            val attempt = synchronized(lock) {
                if (stopped) return
                hurry = false
                revision
            }
            val computer = store.computer ?: return
            val address = store.address ?: return
            try {
                val adapter = getSystemService(BluetoothManager::class.java).adapter
                if (adapter == null || !adapter.isEnabled) throw IOException("Bluetooth off")
                val device = adapter.getRemoteDevice(address)
                Line.open(device, computer) { opening ->
                    synchronized(lock) {
                        if (revision != attempt) throw IOException("connection changed")
                        socket = opening
                    }
                }.use { line ->
                    line.authenticate(store.linkAlias)
                    synchronized(lock) {
                        if (revision != attempt) throw IOException("connection changed")
                        this.line = line
                    }
                    delay = FIRST_RETRY
                    connected(computer, true)
                    listen(line, computer)
                }
            } catch (e: Exception) {
                Log.i(TAG, "Bluetooth link: ${e.javaClass.simpleName}")
            }
            synchronized(lock) {
                socket = null
                line = null
                if (stopped) return
            }
            connected(computer, false)
            finish(null)
            synchronized(lock) {
                if (!hurry && !stopped) lock.wait(delay)
                delay = if (hurry) FIRST_RETRY else (delay * 2).coerceAtMost(LAST_RETRY)
            }
            // A screen that turns on repeatedly must not turn this into a busy loop.
            Thread.sleep(500)
        }
    }

    private fun listen(line: Line, computer: Computer) {
        while (true) {
            val message = line.receive(SILENCE)
            when (message.getString("t")) {
                "ping" -> line.send("t" to "pong")
                "request" -> request(line, computer, message)
                "closed" -> closed(message.getString("id"), message.getString("reason"))
            }
        }
    }

    private fun request(line: Line, computer: Computer, m: JSONObject) {
        val id = Protocol.unhex(m.getString("id"))
        val (host, user, action) = listOf("host", "user", "action").map(m::getString)
        val ttl = m.getLong("ttl_ms")
        val proof = Protocol.request(line.session, id, host, user, action, ttl)
        if (!Protocol.verify(computer.key, proof, m.getString("sig")) || action != Protocol.ACTION || ttl !in 1..60_000) {
            throw IOException("bad request")
        }
        val approval = Approval(id, computer, host, user, action, ttl)
        getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "nearby:request").acquire(ttl)
        // Without a visible prompt, stay silent so the computer falls back to the password.
        if (!notes.areNotificationsEnabled()) return
        pending = approval
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, ApproveActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        notes.notify(
            REQUEST_NOTE,
            Notification.Builder(this, REQUESTS).setSmallIcon(R.drawable.ic_note)
                .setContentTitle("$action on $host?")
                .setContentText("Tap to approve with your fingerprint")
                .setCategory(Notification.CATEGORY_CALL)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setContentIntent(open).setFullScreenIntent(open, true)
                .setTimeoutAfter(ttl).setAutoCancel(true).build(),
        )
        line.send("t" to "seen", "id" to Protocol.hex(id))
        main.post { if (MainActivity.visible) runCatching { open.send() } }
    }

    private fun closed(id: String, reason: String) {
        val approval = pending
        if (approval != null && Protocol.hex(approval.id) == id) finish(null)
        if (reason == "retry") {
            notes.notify(
                REQUEST_NOTE,
                Notification.Builder(this, REQUESTS).setSmallIcon(R.drawable.ic_note)
                    .setContentTitle("Approved, but the computer had stopped waiting")
                    .setContentText("Choose Unlock with biometrics again now")
                    .setTimeoutAfter(20_000).build(),
            )
        }
    }

    /** Forget the request and take its prompt off the screen. */
    private fun finish(approval: Approval?) {
        if (approval != null && pending !== approval) return
        pending = null
        notes.cancel(REQUEST_NOTE)
        main.post { ApproveActivity.dismiss() }
    }

    fun decide(approval: Approval, approve: Boolean, sig: String) {
        val session = synchronized(lock) {
            if (pending !== approval || approval.leftMs <= 0) return
            line ?: return
        }
        finish(approval)
        Thread {
            runCatching {
                session.send("t" to "decision", "id" to Protocol.hex(approval.id), "approve" to approve, "sig" to sig)
            }
        }.start()
    }

    fun deny(approval: Approval) =
        decide(approval, false, Keys.sign(store.linkAlias, Protocol.deny(approval.computer.key, approval.id)))

    private fun connected(computer: Computer, yes: Boolean) {
        connected = yes
        notes.notify(1, status(if (yes) "Connected to ${computer.name} via Bluetooth" else "Looking for ${computer.name} via Bluetooth"))
        main.post { MainActivity.refresh() }
    }

    private fun status(text: String): Notification {
        val open = PendingIntent.getActivity(this, 1, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, STATUS).setSmallIcon(R.drawable.ic_note)
            .setContentTitle(text).setContentIntent(open).setOngoing(true).build()
    }

    companion object {
        private const val TAG = "NearbyApprove"
        private const val STATUS = "status"
        const val REQUESTS = "requests"
        private const val REQUEST_NOTE = 2
        private const val FIRST_RETRY = 2_000L
        private const val LAST_RETRY = 120_000L
        /** The computer pings every two minutes. */
        private const val SILENCE = 270_000

        @Volatile var current: LinkService? = null
            private set
        @Volatile var pending: Approval? = null
            private set
        @Volatile var connected = false
            private set

        fun start(context: Context) {
            val store = Store(context)
            if (store.computer != null && store.address != null &&
                context.checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED
            ) {
                context.startForegroundService(Intent(context, LinkService::class.java))
            }
        }

        fun reconnect(context: Context) {
            current?.resetConnection()
            start(context)
        }

        fun stop(context: Context) = context.stopService(Intent(context, LinkService::class.java))
    }
}

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_BOOT_COMPLETED || intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
            LinkService.start(context)
        }
    }
}
