package io.github.twinighted.rustifymobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import android.util.LruCache
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Keeps music alive and controllable while Rustify is in the background:
 * a media-style foreground notification, a media session for the lock screen
 * and Bluetooth, audio focus, a partial wake lock while a song plays, and
 * pause on unplugged headphones. All decisions stay in Rust; this service only
 * shows what Rust reports and sends button presses back through
 * [Native.mediaAction].
 */
class PlaybackService : Service() {
    companion object {
        private const val TAG = "Rustify"
        const val CHANNEL_ID = "rustify_playback"
        const val NOTIF_ID = 1001
        private const val ACTION_UPDATE = "io.github.twinighted.rustifymobile.PLAYBACK_UPDATE"
        private const val ACTION_CONTROL = "io.github.twinighted.rustifymobile.PLAYBACK_CONTROL"
        private const val ART_MAX_BYTES = 3 * 1024 * 1024

        @Volatile
        private var running = false

        /** Called from Rust through the shell. Returns false when Android refused the start. */
        fun update(
            context: Context,
            playing: Boolean,
            title: String,
            artist: String,
            artUrl: String,
            durationMs: Long,
            positionMs: Long
        ): Boolean {
            if (!playing && !running) {
                // Nothing is active: make sure no stale notification is left
                // and cancel a startForegroundService that is still queued.
                val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                nm?.cancel(NOTIF_ID)
                try {
                    context.stopService(Intent(context, PlaybackService::class.java))
                } catch (_: Throwable) {
                }
                return true
            }
            val i = Intent(context, PlaybackService::class.java).setAction(ACTION_UPDATE)
            i.putExtra("playing", playing)
            i.putExtra("title", title)
            i.putExtra("artist", artist)
            i.putExtra("artUrl", artUrl)
            i.putExtra("durationMs", durationMs)
            i.putExtra("positionMs", positionMs)
            return try {
                if (running) {
                    context.startService(i)
                } else {
                    context.startForegroundService(i)
                }
                true
            } catch (t: Throwable) {
                Log.w(TAG, "playback service start", t)
                false
            }
        }

        fun stop(context: Context) {
            // Always send stopService, even when `running` is still false: a
            // startForegroundService that has not reached onStartCommand yet
            // must not come up after the music was stopped.
            try {
                context.stopService(Intent(context, PlaybackService::class.java))
            } catch (t: Throwable) {
                Log.w(TAG, "playback service stop", t)
            }
            try {
                val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                nm?.cancel(NOTIF_ID)
            } catch (_: Throwable) {
            }
        }
    }

    private val main = Handler(Looper.getMainLooper())
    private val artCache = LruCache<String, Bitmap>(6)
    private var artLoader: ExecutorService? = null
    private var notifications: NotificationManager? = null
    private var session: MediaSession? = null
    private var audio: AudioManager? = null
    private var focusRequest: AudioFocusRequest? = null
    private var focusHeld = false
    private var pausedByFocus = false
    private var wakeLock: PowerManager.WakeLock? = null

    private var foregroundStarted = false
    private var playing = false
    private var title = ""
    private var artist = ""
    private var artUrl = ""
    private var artLoading = ""
    private var artBitmap: Bitmap? = null
    private var durationMs = 0L
    private var positionMs = 0L
    private var noisy: BroadcastReceiver? = null

    override fun onCreate() {
        super.onCreate()
        notifications = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        audio = getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        val power = getSystemService(Context.POWER_SERVICE) as? PowerManager
        if (power != null) {
            wakeLock = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rustify:playback")
            wakeLock?.setReferenceCounted(false)
        }
        artLoader = Executors.newSingleThreadExecutor { r ->
            Thread(r, "rustify-art").apply { isDaemon = true }
        }
        createChannel()
        val s = MediaSession(this, "Rustify")
        s.setCallback(object : MediaSession.Callback() {
            override fun onPlay() {
                sendAction("play")
            }

            override fun onPause() {
                sendAction("pause")
            }

            override fun onSkipToNext() {
                sendAction("next")
            }

            override fun onSkipToPrevious() {
                sendAction("prev")
            }

            override fun onStop() {
                sendAction("stop")
            }

            override fun onSeekTo(pos: Long) {
                seekTo(pos)
            }
        })
        s.isActive = true
        session = s

        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (AudioManager.ACTION_AUDIO_BECOMING_NOISY == intent.action && playing) {
                    sendAction("pause")
                }
            }
        }
        noisy = receiver
        val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(receiver, filter)
        }
    }

    /** Sends one media button press to Rust. Never throws. */
    private fun sendAction(cmd: String) {
        try {
            Native.mediaAction(cmd)
        } catch (t: Throwable) {
            Log.w(TAG, "media action", t)
        }
    }

    /** Sends a seek request to Rust. Never throws. */
    private fun seekTo(positionMs: Long) {
        try {
            Native.mediaSeek(positionMs)
        } catch (t: Throwable) {
            Log.w(TAG, "media seek", t)
        }
    }

    private fun createChannel() {
        val nm = notifications ?: return
        val channel = NotificationChannel(
            CHANNEL_ID, "Playback", NotificationManager.IMPORTANCE_LOW
        )
        channel.description = "What is playing, with play and skip controls."
        channel.setShowBadge(false)
        channel.setSound(null, null)
        channel.enableVibration(false)
        channel.lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        nm.createNotificationChannel(channel)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent == null) return START_NOT_STICKY
        val action = intent.action
        if (ACTION_CONTROL == action) {
            val cmd = intent.getStringExtra("cmd")
            if (cmd != null) sendAction(cmd)
            return START_NOT_STICKY
        }
        if (ACTION_UPDATE != action) return START_NOT_STICKY

        val nextPlaying = intent.getBooleanExtra("playing", false)
        val nextTitle = intent.getStringExtra("title") ?: ""
        val nextArtist = intent.getStringExtra("artist") ?: ""
        val nextArt = intent.getStringExtra("artUrl") ?: ""
        durationMs = intent.getLongExtra("durationMs", 0)
        positionMs = intent.getLongExtra("positionMs", 0)

        if (nextArt != artUrl) {
            artUrl = nextArt
            artBitmap = if (nextArt.isEmpty()) null else artCache.get(nextArt)
            if (artBitmap == null && nextArt.isNotEmpty()) {
                requestArt(nextArt)
            }
        }
        title = nextTitle
        artist = nextArtist

        if (nextPlaying) {
            pausedByFocus = false
            acquireFocus()
            acquireLock()
        } else {
            releaseLock()
            // Keep focus while paused only if we paused ourselves for a short loss.
            if (!pausedByFocus) releaseFocus()
        }
        playing = nextPlaying
        updateSession()
        val n = buildNotification()
        try {
            if (!foregroundStarted) {
                if (Build.VERSION.SDK_INT >= 29) {
                    startForeground(
                        NOTIF_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
                    )
                } else {
                    startForeground(NOTIF_ID, n)
                }
                foregroundStarted = true
            } else {
                notifications?.notify(NOTIF_ID, n)
            }
            running = true
        } catch (t: Throwable) {
            Log.e(TAG, "foreground notification", t)
            stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun requestArt(url: String) {
        if (url == artLoading) return
        artLoading = url
        try {
            artLoader?.execute {
                val bitmap = fetchArt(url)
                main.post {
                    if (bitmap != null) artCache.put(url, bitmap)
                    if (url == artUrl) {
                        artBitmap = bitmap
                        if (running && foregroundStarted) {
                            try {
                                notifications?.notify(NOTIF_ID, buildNotification())
                            } catch (_: Throwable) {
                            }
                        }
                    }
                }
            }
        } catch (_: Throwable) {
            artLoading = ""
        }
    }

    private fun fetchArt(address: String): Bitmap? {
        var conn: HttpURLConnection? = null
        return try {
            var url = URL(address)
            if (url.protocol != "https") return null
            // Follow redirects by hand so every hop must stay on HTTPS.
            var response = 0
            for (hop in 0..5) {
                val c = (url.openConnection() as HttpURLConnection).apply {
                    connectTimeout = 8000
                    readTimeout = 8000
                    instanceFollowRedirects = false
                    setRequestProperty("User-Agent", "Rustify-Mobile")
                }
                conn = c
                response = c.responseCode
                if (response !in 300..399) break
                val location = c.getHeaderField("Location")
                c.disconnect()
                conn = null
                if (location.isNullOrEmpty() || hop == 5) return null
                val next = URL(url, location)
                if (next.protocol != "https") return null
                url = next
            }
            if (response != 200) return null
            val active = conn ?: return null
            val data: ByteArray
            active.inputStream.use { input ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(16384)
                while (true) {
                    val n = input.read(buf)
                    if (n <= 0) break
                    if (out.size() + n > ART_MAX_BYTES) return null
                    out.write(buf, 0, n)
                }
                data = out.toByteArray()
            }
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(data, 0, data.size, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            var sample = 1
            while (bounds.outWidth / (sample * 2) >= 384 && bounds.outHeight / (sample * 2) >= 384) {
                sample *= 2
            }
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            val decoded = BitmapFactory.decodeByteArray(data, 0, data.size, opts) ?: return null
            val side = minOf(decoded.width, decoded.height)
            val x = (decoded.width - side) / 2
            val y = (decoded.height - side) / 2
            var square = Bitmap.createBitmap(decoded, x, y, side, side)
            if (square.width > 384) {
                square = Bitmap.createScaledBitmap(square, 384, 384, true)
            }
            square
        } catch (_: Throwable) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    private fun acquireLock() {
        try {
            val lock = wakeLock
            if (lock != null && !lock.isHeld) lock.acquire()
        } catch (_: Throwable) {
        }
    }

    private fun releaseLock() {
        try {
            val lock = wakeLock
            if (lock != null && lock.isHeld) lock.release()
        } catch (_: Throwable) {
        }
    }

    private fun acquireFocus() {
        val manager = audio ?: return
        if (focusHeld) return
        try {
            var request = focusRequest
            if (request == null) {
                val attrs = AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build()
                request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                    .setAudioAttributes(attrs)
                    .setAcceptsDelayedFocusGain(false)
                    .setWillPauseWhenDucked(true)
                    .setOnAudioFocusChangeListener({ change -> onFocusChange(change) }, main)
                    .build()
                focusRequest = request
            }
            focusHeld = manager.requestAudioFocus(request) ==
                AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        } catch (_: Throwable) {
            focusHeld = false
        }
    }

    private fun releaseFocus() {
        val manager = audio ?: return
        if (!focusHeld) return
        try {
            focusRequest?.let { manager.abandonAudioFocusRequest(it) }
        } catch (_: Throwable) {
        }
        focusHeld = false
    }

    private fun onFocusChange(change: Int) {
        if (change == AudioManager.AUDIOFOCUS_LOSS) {
            pausedByFocus = false
            if (playing) sendAction("pause")
        } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT ||
            change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK
        ) {
            if (playing) {
                pausedByFocus = true
                sendAction("pause")
            }
        } else if (change == AudioManager.AUDIOFOCUS_GAIN) {
            if (pausedByFocus && !playing) {
                pausedByFocus = false
                sendAction("play")
            }
        }
    }

    private fun updateSession() {
        val s = session ?: return
        try {
            val meta = MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, maxOf(0L, durationMs))
            artBitmap?.let { meta.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) }
            s.setMetadata(meta.build())
            val actions = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
                PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or
                PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_STOP or
                PlaybackState.ACTION_SEEK_TO
            s.setPlaybackState(
                PlaybackState.Builder()
                    .setActions(actions.toLong())
                    .setState(
                        if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                        maxOf(0L, positionMs), if (playing) 1f else 0f
                    )
                    .build()
            )
        } catch (_: Throwable) {
        }
    }

    private fun controlIntent(cmd: String, requestCode: Int): PendingIntent {
        val i = Intent(this, PlaybackService::class.java)
            .setAction(ACTION_CONTROL)
            .putExtra("cmd", cmd)
        return PendingIntent.getService(
            this, requestCode, i,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
    }

    private fun action(icon: Int, label: String, cmd: String, requestCode: Int): Notification.Action {
        return Notification.Action.Builder(
            Icon.createWithResource(this, icon), label, controlIntent(cmd, requestCode)
        ).build()
    }

    private fun buildNotification(): Notification {
        val open = Intent(this, RustifyActivity::class.java)
            .setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        val content = PendingIntent.getActivity(
            this, 0, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val shownTitle = if (title.isEmpty()) "Rustify" else title
        val builder = Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_note)
            .setContentTitle(shownTitle)
            .setContentText(artist)
            .setContentIntent(content)
            .setDeleteIntent(controlIntent("stop", 9))
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setShowWhen(false)
            .setOngoing(playing)
            .setOnlyAlertOnce(true)
            .setColor(0xFF1ED760.toInt())
            .addAction(action(R.drawable.ic_prev, "Previous", "prev", 1))
            .addAction(
                if (playing) action(R.drawable.ic_pause, "Pause", "toggle", 2)
                else action(R.drawable.ic_play, "Play", "toggle", 3)
            )
            .addAction(action(R.drawable.ic_next, "Next", "next", 4))
        val s = session
        if (s != null) {
            builder.setStyle(
                Notification.MediaStyle()
                    .setMediaSession(s.sessionToken)
                    .setShowActionsInCompactView(0, 1, 2)
            )
        }
        artBitmap?.let { builder.setLargeIcon(it) }
        return builder.build()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // The task is gone; never leave a stale playback notification behind.
        try {
            stopSelf()
        } catch (_: Throwable) {
        }
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        running = false
        try {
            noisy?.let { unregisterReceiver(it) }
        } catch (_: Throwable) {
        }
        releaseLock()
        releaseFocus()
        try {
            session?.let {
                it.isActive = false
                it.release()
            }
        } catch (_: Throwable) {
        }
        try {
            notifications?.cancel(NOTIF_ID)
        } catch (_: Throwable) {
        }
        try {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } catch (_: Throwable) {
        }
        artLoader?.shutdownNow()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null
}
