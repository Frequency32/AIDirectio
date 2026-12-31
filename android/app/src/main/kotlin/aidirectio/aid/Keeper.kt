package aidirectio.aid

import android.content.Context
import android.net.ConnectivityManager
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.net.NetworkInterface
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import link.Phone
import org.json.JSONArray
import org.json.JSONObject

/** Keeps Tailscale's keys, locked with a key that never leaves the phone's key store, and lists its networks. */
class Keeper(context: Context) : Phone {
    private val kept = context.getSharedPreferences("tailscale", Context.MODE_PRIVATE)
    private val ways = context.getSystemService(ConnectivityManager::class.java)

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(STORE).apply { load(null) }
        (store.getKey(NAME, null) as? SecretKey)?.let { return it }
        val use = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val about = KeyGenParameterSpec.Builder(NAME, use).setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(about) }.generateKey()
    }

    @Synchronized
    override fun load(name: String): String = try {
        val all = Base64.decode(kept.getString(name, null) ?: return "", Base64.NO_WRAP)
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, all, 0, 12))
        cipher.updateAAD(name.toByteArray())
        String(cipher.doFinal(all, 12, all.size - 12))
    } catch (_: Exception) {
        // The key is gone, for example after the phone was reset. Then the user signs in again.
        ""
    }

    @Synchronized
    override fun save(name: String, value: String): Boolean = try {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(name.toByteArray())
        val all = cipher.iv + cipher.doFinal(value.toByteArray())
        kept.edit().putString(name, Base64.encodeToString(all, Base64.NO_WRAP)).commit()
    } catch (_: Exception) {
        false
    }

    override fun interfaces(): String {
        val all = JSONArray()
        for (one in NetworkInterface.getNetworkInterfaces() ?: return "[]") {
            try {
                val addresses = JSONArray(one.interfaceAddresses.map { "${it.address.hostAddress}/${it.networkPrefixLength}" })
                all.put(
                    JSONObject().put("name", one.name).put("index", one.index).put("mtu", one.mtu).put("up", one.isUp)
                        .put("loopback", one.isLoopback).put("point", one.isPointToPoint)
                        .put("multicast", one.supportsMulticast()).put("addresses", addresses),
                )
            } catch (_: Exception) {
                // It went away meanwhile.
            }
        }
        return all.toString()
    }

    /** The network the phone uses now, such as wlan0. */
    override fun way(): String = ways.getLinkProperties(ways.activeNetwork)?.interfaceName ?: ""

    private companion object {
        const val STORE = "AndroidKeyStore"
        const val NAME = "tailscale"
        const val CIPHER = "AES/GCM/NoPadding"
    }
}
