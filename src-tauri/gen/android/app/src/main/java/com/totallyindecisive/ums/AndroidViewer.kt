package com.totallyindecisive.ums

import android.app.Activity
import android.content.pm.ActivityInfo
import android.graphics.Bitmap
import android.net.Uri
import android.util.Base64
import android.view.TextureView
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.media3.common.*
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.rtsp.RtspMediaSource
import app.tauri.annotation.InvokeArg
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import java.io.ByteArrayOutputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.Executors
import javax.net.SocketFactory
import javax.net.ssl.*

@InvokeArg
class VideoArgs {
    var session: String = ""
    var url: String = ""
    var serial: String = ""
    var enabled: Boolean = false
}

// X2D has a self-signed printer certificate. Restrict the exception to this
// host, port and serial. Cloud and other clients retain their own TLS policy.
private class PrinterSockets(val ip: String, val serial: String) : SocketFactory() {
    override fun createSocket(host: String, port: Int): Socket {
        if (host != ip || port != 322) throw java.io.IOException("Unexpected camera endpoint")
        val trust = object : X509TrustManager {
            override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
            override fun checkClientTrusted(chain: Array<X509Certificate>, type: String) =
                throw CertificateException()
            override fun checkServerTrusted(chain: Array<X509Certificate>, type: String) {
                val subject = chain.first().subjectX500Principal.name
                if (subject.split(',').none { it.trim() == "CN=$serial" }) throw CertificateException()
            }
        }
        val tls = SSLContext.getInstance("TLS").apply { init(null, arrayOf(trust), null) }
        val socket = tls.socketFactory.createSocket() as SSLSocket
        try {
            socket.connect(InetSocketAddress(ip, port), 6000)
            socket.soTimeout = 10000
            socket.startHandshake()
            return socket
        } catch (e: Exception) {
            socket.close()
            throw e
        }
    }
    override fun createSocket(h: InetAddress, p: Int) = createSocket(h.hostAddress!!, p)
    override fun createSocket(h: String, p: Int, l: InetAddress, lp: Int) = throw java.io.IOException()
    override fun createSocket(h: InetAddress, p: Int, l: InetAddress, lp: Int) = throw java.io.IOException()
}

@androidx.media3.common.util.UnstableApi
class AndroidViewer(private val activity: Activity) {
    private var session = ""
    private var player: ExoPlayer? = null
    private var surface: TextureView? = null
    private val encoder = Executors.newSingleThreadExecutor()
    private var firstFrame = false
    private var timestamp = -1L
    private var previousOrientation: Int? = null

    private fun done(i: Invoke, text: String = "") {
        i.resolve(JSObject().apply { put("data", text) })
    }

    fun fullscreen(i: Invoke) {
        val enabled = i.parseArgs(VideoArgs::class.java).enabled
        activity.runOnUiThread {
            val window = activity.window
            val bars = WindowCompat.getInsetsController(window, window.decorView)
            if (enabled) {
                if (previousOrientation == null) previousOrientation = activity.requestedOrientation
                activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                bars.hide(WindowInsetsCompat.Type.systemBars())
            } else {
                bars.show(WindowInsetsCompat.Type.systemBars())
                previousOrientation?.let { activity.requestedOrientation = it }
                previousOrientation = null
            }
            done(i)
        }
    }

    fun destroy() {
        release()
        encoder.shutdown()
    }

    private fun release() {
        session = ""
        player?.release()
        player = null
        surface?.let { (it.parent as? ViewGroup)?.removeView(it) }
        surface = null
        firstFrame = false
        timestamp = -1L
    }

    fun close(i: Invoke) {
        val id = i.parseArgs(VideoArgs::class.java).session
        activity.runOnUiThread {
            if (id == session) release()
            done(i)
        }
    }

    fun open(i: Invoke) {
        val args = i.parseArgs(VideoArgs::class.java)
        activity.runOnUiThread {
            release()
            try {
                val uri = Uri.parse(args.url)
                val source = RtspMediaSource.Factory().setForceUseRtpTcp(true).setTimeoutMs(10000)
                if (args.serial.isNotEmpty()) {
                    source.setSocketFactory(PrinterSockets(requireNotNull(uri.host), args.serial))
                }
                session = args.session
                // Render behind the WebView. The shared viewer presents sampled
                // frames, keeping scrolling, clipping and fullscreen in sync.
                val texture = TextureView(activity)
                surface = texture
                activity.findViewById<FrameLayout>(android.R.id.content)
                    .addView(texture, 0, FrameLayout.LayoutParams(480, 270))
                val current = ExoPlayer.Builder(activity).build()
                player = current
                current.trackSelectionParameters = current.trackSelectionParameters.buildUpon()
                    .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, true).build()
                current.setVideoTextureView(texture)
                current.addListener(object : Player.Listener {
                    override fun onRenderedFirstFrame() {
                        if (player === current) firstFrame = true
                    }
                })
                current.setMediaSource(source.createMediaSource(MediaItem.fromUri(uri)))
                current.prepare()
                current.play()
                done(i)
            } catch (_: Exception) {
                release()
                i.reject("Unable to start camera")
            }
        }
    }

    fun read(i: Invoke) {
        val id = i.parseArgs(VideoArgs::class.java).session
        activity.runOnUiThread {
            val view = surface
            val current = player
            if (session != id || view == null || current == null || current.playerError != null) {
                i.reject("Camera unavailable")
                return@runOnUiThread
            }
            val time = view.surfaceTexture?.timestamp ?: -1L
            val size = current.videoSize
            if (!firstFrame || time == timestamp || size.width <= 0 || size.height <= 0) {
                done(i)
                return@runOnUiThread
            }
            val width = minOf(size.width, 1280)
            val height = (width.toLong() * size.height / size.width).coerceIn(1, 1080).toInt()
            val bitmap = view.getBitmap(width, height)
            if (bitmap == null) {
                done(i)
                return@runOnUiThread
            }
            timestamp = time
            encoder.execute {
                try {
                    val buffer = ByteArrayOutputStream()
                    check(bitmap.compress(Bitmap.CompressFormat.JPEG, 82, buffer))
                    done(i, Base64.encodeToString(buffer.toByteArray(), Base64.NO_WRAP))
                } catch (_: Exception) {
                    i.reject("Camera frame unavailable")
                } finally {
                    bitmap.recycle()
                }
            }
        }
    }
}
