package local.nearby.approve

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.app.NotificationManager
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import java.security.MessageDigest

class MainActivity : Activity() {
    private lateinit var screen: Screen
    private var busy = false
    private var offered: Approval? = null
    private var afterPermission: (() -> Unit)? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        screen = Screen(this)
        setContentView(screen.root)
        if (state == null) intent.data?.let(::confirmPairing)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        intent.data?.let(::confirmPairing)
    }

    override fun onStart() {
        super.onStart()
        visible = true
        current = this
        LinkService.start(this)
        draw()
        // The notification may have been silenced, so opening the app also shows the request.
        val waiting = LinkService.pending
        if (waiting != null && waiting !== offered) {
            offered = waiting
            startActivity(Intent(this, ApproveActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    override fun onStop() {
        visible = false
        current = null
        super.onStop()
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        if (code == BLUETOOTH) {
            val action = afterPermission
            afterPermission = null
            if (canConnect()) action?.invoke()
            else message("Allow Nearby devices in Android's app permissions to use Bluetooth.")
        }
        draw()
    }

    private fun canConnect() = checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED

    private fun chooseComputer(name: String, selected: (BluetoothDevice) -> Unit) {
        if (!canConnect()) {
            afterPermission = { chooseComputer(name, selected) }
            requestPermissions(arrayOf(Manifest.permission.BLUETOOTH_CONNECT), BLUETOOTH)
            return
        }
        val adapter = getSystemService(BluetoothManager::class.java).adapter
        if (adapter == null || !adapter.isEnabled) return message("Turn Bluetooth on, then try again.")
        val devices: List<BluetoothDevice>
        val labels: Array<String>
        try {
            devices = adapter.bondedDevices.sortedBy { it.name }
            labels = devices.map { "${it.name ?: "Device"}  ·  ${it.address.takeLast(5)}" }.toTypedArray()
        } catch (_: SecurityException) {
            return message("Allow Nearby devices in Android's app permissions to choose a computer.")
        }
        if (devices.isEmpty()) return message("Pair $name in Android's Bluetooth settings first.")
        AlertDialog.Builder(this)
            .setTitle("Choose $name from paired devices")
            .setItems(labels) { _, index -> selected(devices[index]) }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun draw() {
        if (busy) return
        val store = Store(this)
        val computer = store.computer
            ?: return screen.show(
                "Not paired",
                "Run the pairing command on your computer and open the link it shows on this phone.",
            )
        val buttons = mutableListOf<Pair<String, () -> Unit>>()
        val configured = computer.wifi || (store.address != null && canConnect())
        var detail = when {
            !configured -> "Your approval keys are saved. Choose the computer you paired in Bluetooth settings."
            LinkService.connected -> "Connected via ${computer.transport}. Unlock requests need your fingerprint."
            computer.wifi -> "Waiting for Wi-Fi. Check that both devices are on the same network."
            else -> "Waiting for Bluetooth. Check that both devices have Bluetooth on and are paired."
        }
        if (!computer.wifi) {
            buttons += (if (configured) "Change Bluetooth computer" else "Choose Bluetooth computer") to {
                chooseComputer(computer.name) { device ->
                    store.address = device.address
                    LinkService.reconnect(this)
                    draw()
                }
            }
            if (!LinkService.connected) {
                buttons += "Bluetooth settings" to { startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS)) }
            }
        } else if (!LinkService.connected) {
            buttons += "Wi-Fi settings" to { startActivity(Intent(Settings.ACTION_WIFI_SETTINGS)) }
        }
        if (Build.VERSION.SDK_INT >= 33 &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            detail += "\n\nNotifications are off, so requests can't reach you."
            buttons += "Allow notifications" to {
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
            }
        }
        if (Build.VERSION.SDK_INT >= 34 && !getSystemService(NotificationManager::class.java).canUseFullScreenIntent()) {
            detail += "\n\nAllow full-screen notifications to see requests while the phone is locked."
            buttons += "Allow full-screen requests" to {
                startActivity(Intent(Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, Uri.parse("package:$packageName")))
            }
        }
        val notes = getSystemService(NotificationManager::class.java)
        if (notes.getNotificationChannel(LinkService.REQUESTS)?.canBypassDnd() == false) {
            if (notes.currentInterruptionFilter != NotificationManager.INTERRUPTION_FILTER_ALL) {
                detail += "\n\nDo Not Disturb is on, so requests arrive silently. Open this app to answer one."
            }
            buttons += "Allow during Do Not Disturb" to {
                startActivity(
                    Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, packageName)
                        .putExtra(Settings.EXTRA_CHANNEL_ID, LinkService.REQUESTS),
                )
            }
        }
        buttons += "Unpair ${computer.name}" to ::confirmUnpair
        screen.show(computer.name, detail, *buttons.toTypedArray())
    }

    private fun confirmUnpair() {
        AlertDialog.Builder(this).setTitle("Unpair this computer?")
            .setMessage("Use your Bitwarden master password to unlock without the phone. Run the unpair command on the computer too.")
            .setNegativeButton("Keep", null)
            .setPositiveButton("Unpair") { _, _ ->
                LinkService.stop(this)
                Store(this).clear()
                draw()
            }.show()
    }

    private fun confirmPairing(uri: Uri) {
        intent.data = null
        val link = PairLink.parse(uri) ?: return message("That pairing link isn't valid")
        if (!hasFingerprint() ||
            getSystemService(BiometricManager::class.java).canAuthenticate(BIOMETRIC_STRONG) != BiometricManager.BIOMETRIC_SUCCESS
        ) {
            return message("Add a fingerprint in Android's settings first")
        }
        val replaced = Store(this).computer?.let { " This replaces ${it.name}." } ?: ""
        AlertDialog.Builder(this).setTitle("Pair with ${link.computer.name}?")
            .setMessage(
                "Your fingerprint will be able to unlock Bitwarden there. Continue only if you just started " +
                    "pairing on that computer.$replaced\n\nComputer key: ${fingerprint(link.computer.key)}",
            )
            .setNegativeButton("Cancel", null)
            .setPositiveButton(if (link.computer.wifi) "Pair" else "Choose computer") { _, _ ->
                if (link.computer.wifi) pair(link, null)
                else chooseComputer(link.computer.name) { pair(link, it) }
            }.show()
    }

    private fun fingerprint(key: ByteArray) =
        Protocol.hex(MessageDigest.getInstance("SHA-256").digest(key)).take(16).chunked(4).joinToString(" ")

    private fun message(text: String) {
        AlertDialog.Builder(this).setMessage(text).setPositiveButton("OK", null).show()
    }

    private fun wifi(): Network? {
        val manager = getSystemService(ConnectivityManager::class.java)
        @Suppress("DEPRECATION") // A callback is overkill for one lookup at pairing time.
        return manager.allNetworks.firstOrNull {
            val caps = manager.getNetworkCapabilities(it)
            caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) &&
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
        }
    }

    /** [device] is the chosen Bluetooth computer, or null to pair over Wi-Fi. */
    private fun pair(link: PairLink, device: BluetoothDevice?) {
        busy = true
        screen.show("Pairing with ${link.computer.name}", "Connecting…")
        val suffix = Protocol.hex(link.secret).take(12)
        val linkAlias = "link-$suffix"
        val approveAlias = "approve-$suffix"
        fun failed(reason: String, line: Line? = null) {
            Keys.delete(linkAlias)
            Keys.delete(approveAlias)
            Thread { line?.close() }.start()
            runOnUiThread {
                busy = false
                draw()
                if (!isFinishing) message("Pairing failed. $reason")
            }
        }
        Thread {
            var line: Line? = null
            try {
                Keys.create(linkAlias, false)
                Keys.create(approveAlias, true)
                val open = if (device != null) Line.open(device, link.computer)
                else Line.open(checkNotNull(wifi()) { "no Wi-Fi" }, link.computer)
                line = open
                val name = "${Build.MANUFACTURER} ${Build.MODEL}"
                val (linkKey, approveKey) = Keys.public(linkAlias) to Keys.public(approveAlias)
                val proof = Protocol.pair(link.computer.key, open.serverNonce, linkKey, approveKey, name)
                val linkSig = Keys.sign(linkAlias, proof)
                val signer = Keys.signer(approveAlias)
                runOnUiThread {
                    val cancel = askFingerprint(
                        signer,
                        onRefuse = { failed("You cancelled it.", open) },
                        onError = { failed(it, open) },
                    ) { unlocked ->
                        unlocked.update(proof)
                        val approveSig = Protocol.hex(unlocked.sign())
                        screen.show("Pairing with ${link.computer.name}", "Confirming the pairing…")
                        Thread {
                            try {
                                open.send(
                                    "t" to "pair", "name" to name,
                                    "link" to Protocol.hex(linkKey), "approve" to Protocol.hex(approveKey),
                                    "link_sig" to linkSig, "approve_sig" to approveSig,
                                    "mac" to Protocol.hex(Protocol.mac(link.secret, proof)),
                                )
                                val reply = open.receive(8000)
                                val expected = Protocol.paired(link.computer.key, open.serverNonce, linkKey, approveKey)
                                check(reply.getString("t") == "paired")
                                check(Protocol.verify(link.computer.key, expected, reply.getString("sig")))
                                check(
                                    MessageDigest.isEqual(
                                        Protocol.mac(link.secret, expected), Protocol.unhex(reply.getString("mac")),
                                    ),
                                )
                                open.close()
                                Store(this).save(link.computer, device?.address, linkAlias, approveAlias)
                                runOnUiThread {
                                    busy = false
                                    LinkService.reconnect(this)
                                    draw()
                                    if (Build.VERSION.SDK_INT >= 33) {
                                        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
                                    }
                                }
                            } catch (_: Exception) {
                                failed("The computer didn't accept it. Start pairing there again.", open)
                            }
                        }.start()
                    }
                    if (busy) {
                        screen.show("Pair with ${link.computer.name}", "Use your fingerprint to finish pairing.", "Cancel" to {
                            cancel.cancel()
                            failed("You cancelled it.", open)
                        })
                    }
                }
            } catch (_: Exception) {
                failed("Couldn't reach the computer. Check ${link.computer.transport} on both devices and the computer’s Nearby service.", line)
            }
        }.start()
    }

    companion object {
        private const val BLUETOOTH = 2
        @Volatile var visible = false
            private set
        private var current: MainActivity? = null
        fun refresh() = current?.draw()
    }
}
