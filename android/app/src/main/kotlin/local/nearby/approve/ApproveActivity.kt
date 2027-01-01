package local.nearby.approve

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.CancellationSignal
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.widget.Toast

/** The approval prompt. Can appear above the lock screen and never unlocks the phone. */
class ApproveActivity : Activity() {
    private var shown: Approval? = null
    private var cancel: CancellationSignal? = null
    private lateinit var screen: Screen

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        current = this
        screen = Screen(this)
        setContentView(screen.root)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        ask(false)
    }

    override fun onResume() {
        super.onResume()
        ask(false)
    }

    private fun ask(again: Boolean) {
        val approval = LinkService.pending
        if (approval == null || approval.leftMs <= 0) return finish()
        if (approval === shown && !again) return
        shown = approval
        cancel?.cancel()
        val title = "${approval.action} on ${approval.host}?"
        val detail = "Requested by ${approval.user}. Approve only if you just asked for this."
        screen.show(title, detail, "Use fingerprint" to { ask(true) }, "Refuse, use master password" to { refuse(approval) })
        val signature = try {
            Keys.signer(Store(this).approveAlias)
        } catch (_: KeyPermanentlyInvalidatedException) {
            return broken("Your fingerprints changed. Pair the computer again.")
        } catch (_: Exception) {
            return broken("The approval key is unavailable. Pair the computer again.")
        }
        cancel = askFingerprint(
            signature,
            onRefuse = { refuse(approval) },
            onError = { if (LinkService.pending === approval) screen.note(it) },
            onSuccess = {
                it.update(approval.message)
                LinkService.current?.decide(approval, true, Protocol.hex(it.sign()))
            },
        )
    }

    private fun refuse(approval: Approval) {
        LinkService.current?.deny(approval)
        finish()
    }

    private fun broken(message: String) {
        shown?.let { LinkService.current?.deny(it) }
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
        finish()
    }

    override fun onDestroy() {
        cancel?.cancel()
        if (current === this) current = null
        super.onDestroy()
    }

    companion object {
        private var current: ApproveActivity? = null
        fun dismiss() = current?.finish()
    }
}
