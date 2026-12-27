package me.leoank.saarthi

import android.content.Context
import android.content.SharedPreferences
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.io.File
import java.security.KeyStore
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONArray
import org.json.JSONObject
import uniffi.saarthi_core.Hub
import uniffi.saarthi_core.TailnetLogin

/** One hub the phone can connect to. With a tailnet auth key the app reaches it through an
 *  identity of its own on the hub's tailnet (ADR-0016); without one, over the phone's own
 *  network (the Tailscale app). */
data class HubProfile(
    val id: String = UUID.randomUUID().toString(),
    val name: String,
    val address: String,
    val token: String,
    /** The tailnet auth key; kept on the phone, encrypted, so the app can log in again. */
    val tailnetKey: String = "",
    /** This phone's device name on the hub's tailnet. */
    val tailnetHost: String = "",
    /** When this phone last took a fresh tailnet identity for the hub, or 0 for its first:
     *  names the identity's state directory. A fresh identity logs in again with the key;
     *  the old one's directory is left to a join tsnet cannot stop, if one is still running. */
    val tailnetEpoch: Long = 0,
    /** As whom this phone is there, as the hub last said it. */
    val person: String = "",
) {
    /** The address's host, for a hub without a name and for resolving. */
    val host: String
        get() = address.trim().removePrefix("http://").removePrefix("https://").substringBefore('/').substringBefore(':')

    val title: String
        get() = name.ifBlank { host.ifBlank { "hub" } }

    val viaTailnet: Boolean
        get() = tailnetKey.isNotBlank()

    /** Where this hub's tailnet identity keeps its state. */
    fun tailnetDir(context: Context): File =
        File(context.filesDir, if (tailnetEpoch == 0L) "tailnet/$id" else "tailnet/$id-$tailnetEpoch")

    /** Every state directory this hub's identities have had. */
    fun tailnetDirs(context: Context): List<File> =
        File(context.filesDir, "tailnet").listFiles { f -> f.name == id || f.name.startsWith("$id-") }?.toList().orEmpty()

    /** The same hub with a new tailnet identity, which logs in again with the key. */
    fun freshTailnet(): HubProfile = copy(tailnetEpoch = System.currentTimeMillis())

    /** This phone's device name on the hub's tailnet. */
    val tailnetName: String
        get() = tailnetHost.ifBlank { defaultTailnetHost() }

    fun tailnetLogin(context: Context) = TailnetLogin(tailnetDir(context).path, tailnetName, tailnetKey.trim())

    /** Opens the hub, through the tailnet identity when the hub has one. */
    suspend fun connect(context: Context): Hub =
        if (viaTailnet) Hub.connectViaTailnet(address.trim(), token.trim(), tailnetLogin(context))
        else Hub.connect(address.trim(), token.trim())

    companion object {
        /** `saarthi-` and the phone's model, as a tailnet machine name. */
        fun defaultTailnetHost(): String =
            "saarthi-" + Build.MODEL.lowercase().replace(Regex("[^a-z0-9]+"), "-").trim('-')
    }
}

/** As whom this phone goes to [h], where that tells it from another way to the same hub. */
fun List<HubProfile>.asWhom(h: HubProfile): String {
    fun HubProfile.at() = address.trim().trimEnd('/')
    return if (any { it.id != h.id && it.at() == h.at() && it.person != h.person }) h.person else ""
}

/** The hubs as they are stored: tokens and tailnet keys sealed. */
internal object HubsJson {
    fun write(hubs: List<HubProfile>, seal: (String) -> String): String {
        val arr = JSONArray()
        for (h in hubs) {
            val o = JSONObject().put("id", h.id).put("name", h.name).put("address", h.address).put("person", h.person)
            // A phone whose Keystore will not seal keeps its hubs all the same.
            runCatching { seal(h.token) }.onSuccess { o.put("token_sealed", it) }.onFailure { o.put("token", h.token) }
            if (h.viaTailnet) {
                o.put("tailnet_key", seal(h.tailnetKey)).put("tailnet_host", h.tailnetHost).put("tailnet_epoch", h.tailnetEpoch)
            }
            arr.put(o)
        }
        return arr.toString()
    }

    /** The hubs, and whether a token of them stands there in plain text, as it did before 0.30. */
    fun read(json: String, open: (String) -> String): Pair<List<HubProfile>, Boolean> {
        val arr = JSONArray(json)
        var plain = false
        val hubs = (0 until arr.length()).map { k ->
            val o = arr.getJSONObject(k)
            val sealed = o.optString("token_sealed")
            if (sealed.isEmpty()) plain = true
            HubProfile(
                o.getString("id"), o.optString("name"), o.getString("address"), if (sealed.isEmpty()) o.getString("token") else open(sealed),
                tailnetKey = o.optString("tailnet_key").takeIf { it.isNotEmpty() }?.let(open).orEmpty(),
                tailnetHost = o.optString("tailnet_host"),
                tailnetEpoch = o.optLong("tailnet_epoch"),
                person = o.optString("person"),
            )
        }
        return hubs to plain
    }
}

/** The hubs and the active one, in the app's preferences. Client tokens and tailnet keys are stored
 *  encrypted under a key in the Android Keystore, which never leaves it. What an earlier app left in plain
 *  text, a token in the list or the one hub it knew before it had a list, is sealed as it is first read. */
class HubStore(private val prefs: SharedPreferences) {
    fun load(): List<HubProfile> {
        val json = prefs.getString(HUBS, null)
        if (json == null) {
            val address = prefs.getString(ADDRESS, null)?.trim().orEmpty()
            val token = prefs.getString(TOKEN, null)?.trim().orEmpty()
            if (address.isEmpty() || token.isEmpty()) return emptyList()
            val only = HubProfile(name = "", address = address, token = token)
            save(listOf(only), only.id)
            return listOf(only)
        }
        val (hubs, plain) = runCatching { HubsJson.read(json, Sealed::open) }.getOrDefault(emptyList<HubProfile>() to false)
        if (plain || prefs.contains(TOKEN)) save(hubs, active(hubs))
        return hubs
    }

    /** The active hub, as the notification actions find it. */
    fun current(): HubProfile? = load().let { hubs -> hubs.firstOrNull { it.id == active(hubs) } }

    fun active(hubs: List<HubProfile>): String? =
        prefs.getString(ACTIVE, null)?.takeIf { id -> hubs.any { it.id == id } } ?: hubs.firstOrNull()?.id

    fun save(hubs: List<HubProfile>, active: String?) {
        prefs.edit()
            .putString(HUBS, HubsJson.write(hubs, Sealed::seal))
            .putString(ACTIVE, hubs.firstOrNull { it.id == active }?.id)
            // Where the app had them before it had a list, in plain text.
            .remove(ADDRESS)
            .remove(TOKEN)
            .apply()
    }

    /** What was made for an invite of which no answer came yet; none once there was one. */
    var asked: Asked?
        get() = prefs.getString(ASKED, null)?.let(Sealed::open)?.let(Asked::read)
        set(value) {
            val sealed = value?.let { runCatching { Sealed.seal(it.write()) }.getOrNull() }
            prefs.edit().run { if (sealed == null) remove(ASKED) else putString(ASKED, sealed) }.commit()
        }

    private companion object {
        const val ASKED = "asked_to_join"
        const val HUBS = "hubs"
        const val ACTIVE = "active_hub"
        const val ADDRESS = "address"
        const val TOKEN = "token"
    }
}

/** AES-GCM under a key kept in the Android Keystore: the stored text is the IV and the
 *  ciphertext, in base64. */
private object Sealed {
    private const val ALIAS = "saarthi-hub-secrets"
    private const val CIPHER = "AES/GCM/NoPadding"

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build()
        )
        return gen.generateKey()
    }

    fun seal(plain: String): String {
        val c = Cipher.getInstance(CIPHER).apply { init(Cipher.ENCRYPT_MODE, key()) }
        return Base64.encodeToString(c.iv + c.doFinal(plain.toByteArray()), Base64.NO_WRAP)
    }

    /** The plain text, or empty when it cannot be opened (the Keystore key is gone, as
     *  after a restore onto another phone): the hub then needs its key again. */
    fun open(sealed: String): String = runCatching {
        val bytes = Base64.decode(sealed, Base64.NO_WRAP)
        val c = Cipher.getInstance(CIPHER).apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, 12)) }
        String(c.doFinal(bytes, 12, bytes.size - 12))
    }.getOrDefault("")
}
