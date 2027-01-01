package local.nearby.approve

import android.content.Context
import android.net.Uri
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.spec.ECGenParameterSpec

data class Computer(val name: String, val key: ByteArray)

/** The paired computer and the two keys that stay in Android's keystore. */
class Store(context: Context) {
    private val prefs = context.getSharedPreferences("pairing", Context.MODE_PRIVATE)

    val computer: Computer?
        get() {
            val key = prefs.getString("key", null) ?: return null
            return Computer(
                prefs.getString("name", "")!!,
                Protocol.unhex(key),
            )
        }

    // An in-place upgrade keeps the enrollment and needs only a Bluetooth device selection.
    var address: String?
        get() = prefs.getString("bluetooth", null)
        set(value) {
            prefs.edit().remove("addresses").remove("port").putString("bluetooth", value).apply()
        }

    val linkAlias get() = prefs.getString("link", "")!!
    val approveAlias get() = prefs.getString("approve", "")!!

    fun save(computer: Computer, address: String, link: String, approve: String) {
        val old = listOf(linkAlias, approveAlias)
        val saved = prefs.edit()
            .putString("name", computer.name)
            .remove("addresses").remove("port")
            .putString("bluetooth", address)
            .putString("key", Protocol.hex(computer.key))
            .putString("link", link)
            .putString("approve", approve)
            .commit()
        check(saved) { "Could not save the pairing" }
        old.forEach(Keys::delete)
    }

    fun clear() {
        val old = listOf(linkAlias, approveAlias)
        prefs.edit().clear().apply()
        old.forEach(Keys::delete)
    }
}

object Keys {
    private val store get() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    /** With [biometric], every single signature needs its own strong biometric check. */
    fun create(alias: String, biometric: Boolean) {
        fun generate(strongBox: Boolean) {
            val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .setIsStrongBoxBacked(strongBox)
            if (biometric) {
                spec.setUserAuthenticationRequired(true)
                    .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
                    .setInvalidatedByBiometricEnrollment(true)
            }
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").run {
                initialize(spec.build())
                generateKeyPair()
            }
        }
        try {
            generate(true)
        } catch (_: StrongBoxUnavailableException) {
            generate(false)
        }
    }

    fun public(alias: String): ByteArray = Protocol.encode(store.getCertificate(alias).publicKey)

    fun signer(alias: String): Signature =
        Signature.getInstance(Protocol.SIGNATURE).apply { initSign(store.getKey(alias, null) as PrivateKey) }

    fun sign(alias: String, message: ByteArray): String =
        Protocol.hex(signer(alias).run { update(message); sign() })

    fun delete(alias: String) {
        if (alias.isNotEmpty()) runCatching { store.deleteEntry(alias) }
    }
}

/** What `nearbyd pair` prints: bwnearby://pair?v=2&n=…&k=…&s=… */
class PairLink(val computer: Computer, val secret: ByteArray) {
    companion object {
        fun parse(uri: Uri): PairLink? = runCatching {
            require(uri.scheme == "bwnearby" && uri.host == "pair" && uri.getQueryParameter("v") == "2")
            val key = Protocol.unhex(uri.getQueryParameter("k")!!)
            Protocol.decode(key)
            val secret = Protocol.unhex(uri.getQueryParameter("s")!!)
            require(secret.size == 32)
            val name = uri.getQueryParameter("n")!!.take(60)
            require(name.isNotBlank())
            PairLink(Computer(name, key), secret)
        }.getOrNull()
    }
}
