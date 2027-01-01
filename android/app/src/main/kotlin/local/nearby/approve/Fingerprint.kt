@file:Suppress("DEPRECATION") // BiometricPrompt cannot select only the fingerprint sensor.

package local.nearby.approve

import android.app.Activity
import android.hardware.fingerprint.FingerprintManager
import android.os.CancellationSignal
import java.security.GeneralSecurityException
import java.security.Signature

private fun Activity.fingerprintSensor(): FingerprintManager? = try {
    getSystemService(FingerprintManager::class.java)?.takeIf { it.isHardwareDetected && it.hasEnrolledFingerprints() }
} catch (_: SecurityException) {
    null
}

fun Activity.hasFingerprint(): Boolean = fingerprintSensor() != null

/**
 * FingerprintManager selects the fingerprint sensor, including on devices with
 * strong face unlock. The Keystore key still requires strong auth per operation.
 * Never retry with a broader authenticator if the fingerprint API is unavailable.
 */
fun Activity.askFingerprint(
    signature: Signature,
    onRefuse: () -> Unit, onError: (String) -> Unit, onSuccess: (Signature) -> Unit,
): CancellationSignal {
    val cancel = CancellationSignal()
    val sensor = fingerprintSensor()
    if (sensor == null) {
        onError("An enrolled fingerprint is required.")
        return cancel
    }
    val callback = object : FingerprintManager.AuthenticationCallback() {
        override fun onAuthenticationSucceeded(result: FingerprintManager.AuthenticationResult) {
            if (cancel.isCanceled || isFinishing || isDestroyed) return
            if (result.cryptoObject?.signature !== signature) {
                onError("The fingerprint did not authorize this request.")
                return
            }
            try {
                onSuccess(signature)
            } catch (_: GeneralSecurityException) {
                onError("Could not sign with this fingerprint.")
            }
        }

        override fun onAuthenticationError(code: Int, message: CharSequence) {
            if (cancel.isCanceled || isFinishing || isDestroyed) return
            when (code) {
                FingerprintManager.FINGERPRINT_ERROR_USER_CANCELED,
                FingerprintManager.FINGERPRINT_ERROR_CANCELED -> onRefuse()
                else -> onError(message.toString())
            }
        }
    }
    try {
        sensor.authenticate(FingerprintManager.CryptoObject(signature), cancel, 0, callback, null)
    } catch (_: RuntimeException) {
        onError("The fingerprint sensor is unavailable.")
    }
    return cancel
}
