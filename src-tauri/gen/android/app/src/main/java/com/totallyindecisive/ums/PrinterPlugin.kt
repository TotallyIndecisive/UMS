package com.totallyindecisive.ums

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.security.KeyStore
import java.util.concurrent.Executors
import java.util.zip.ZipFile
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

@InvokeArg
class ProfileArgs {
    lateinit var data: String
    var encrypt: Boolean = false
}

@InvokeArg
class SliceArgs {
    lateinit var host: String
    lateinit var code: String
    lateinit var paths: Array<String>
    var preview: Boolean = false
}

@TauriPlugin
class PrinterPlugin(private val activity: Activity) : Plugin(activity) {
    @Command fun openKofi(invoke: Invoke) {
        val url = Uri.parse("https://ko-fi.com/totallyindecisive#payment-widget")
        try {
            activity.startActivity(Intent(Intent.ACTION_VIEW, url))
            invoke.resolve(JSObject().apply { put("data", "opened") })
        } catch (_: android.content.ActivityNotFoundException) {
            invoke.reject("No browser available.")
        }
    }

    private val viewer = AndroidViewer(activity)
    @Command fun openVideo(invoke: Invoke) = viewer.open(invoke)
    @Command fun readVideo(invoke: Invoke) = viewer.read(invoke)
    @Command fun closeVideo(invoke: Invoke) = viewer.close(invoke)
    @Command fun fullscreen(invoke: Invoke) = viewer.fullscreen(invoke)

    override fun onDestroy(activity: androidx.appcompat.app.AppCompatActivity) {
        viewer.destroy()
        files.shutdown()
        profiles.shutdown()
    }

    private val files = Executors.newSingleThreadExecutor()
    private val profiles = Executors.newSingleThreadExecutor()

    private fun key(create: Boolean): SecretKey {
        val alias = "ums-printer-profiles-v1"
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(alias, null) as? SecretKey)?.let { return it }
        check(create)
        val generator = KeyGenerator.getInstance("AES", "AndroidKeyStore")
        generator.init(KeyGenParameterSpec.Builder(alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        return generator.generateKey()
    }

    @Command
    fun profile(invoke: Invoke) {
        val args = invoke.parseArgs(ProfileArgs::class.java)
        profiles.execute {
            try {
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                val result = if (args.encrypt) {
                    cipher.init(Cipher.ENCRYPT_MODE, key(true))
                    Base64.encodeToString(cipher.iv + cipher.doFinal(args.data.toByteArray()), Base64.NO_WRAP)
                } else {
                    val bytes = Base64.decode(args.data, Base64.NO_WRAP)
                    cipher.init(Cipher.DECRYPT_MODE, key(false), GCMParameterSpec(128, bytes, 0, 12))
                    String(cipher.doFinal(bytes, 12, bytes.size - 12), Charsets.UTF_8)
                }
                invoke.resolve(JSObject().apply { put("data", result) })
            } catch (_: Exception) {
                invoke.reject("Android could not access saved printer profiles.")
            }
        }
    }

    // Only bring the slicer's usage metadata across the bridge.
    @Command
    fun slice(invoke: Invoke) {
        val args = invoke.parseArgs(SliceArgs::class.java)
        files.execute {
            var dest: File? = null
            try {
                require(args.code.matches(Regex("[!-~]{8}")))
                val paths = args.paths.filter { p -> ".." !in p && p.none { it.isISOControl() } }
                val tmp = File.createTempFile("ums-job-", ".3mf", activity.cacheDir)
                dest = tmp
                checkNotNull(BambuFtps.download(args.host, 990, "bblp", args.code, paths, tmp,
                    8000, 128L * 1024 * 1024))
                if (args.preview) {
                    invoke.resolve(JSObject().apply { put("data", tmp.absolutePath) })
                    dest = null
                    return@execute
                }
                val xml = ZipFile(tmp).use { archive ->
                    val entry = checkNotNull(archive.getEntry("Metadata/slice_info.config"))
                    require(entry.size in 1L until 2_000_000L)
                    val bytes = ByteArray(entry.size.toInt())
                    java.io.DataInputStream(archive.getInputStream(entry)).use { it.readFully(bytes) }
                    String(bytes, Charsets.UTF_8)
                }
                invoke.resolve(JSObject().apply { put("data", xml) })
            } catch (_: Exception) {
                invoke.reject("Local print weights unavailable.")
            } finally {
                dest?.delete()
            }
        }
    }
}
