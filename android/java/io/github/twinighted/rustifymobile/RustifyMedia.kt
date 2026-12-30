package io.github.twinighted.rustifymobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper

/**
 * The single place where playback state reaches Android: a MediaSession for
 * lock-screen and headset controls and a MediaStyle notification backed by a
 * foreground service.
 *
 * Rust calls [update] through JNI; user actions call back into Rust with
 * [RustifyNative].
 */
object RustifyMedia {
    const val CHANNEL_ID = "rustify_playback"
    const val NOTIFICATION_ID = 4217

    const val ACTION_PLAY = "io.github.twinighted.rustifymobile.action.PLAY"
    const val ACTION_PAUSE = "io.github.twinighted.rustifymobile.action.PAUSE"
    const val ACTION_TOGGLE = "io.github.twinighted.rustifymobile.action.TOGGLE"
    const val ACTION_NEXT = "io.github.twinighted.rustifymobile.action.NEXT"
    const val ACTION_PREVIOUS = "io.github.twinighted.rustifymobile.action.PREVIOUS"
    const val ACTION_STOP = "io.github.twinighted.rustifymobile.action.STOP"

    private val main = Handler(Looper.getMainLooper())

    /** Artwork decoding and metadata preparation happen here, never on the UI thread. */
    private val worker: Handler by lazy {
        val thread = HandlerThread("RustifyMedia")
        thread.start()
        Handler(thread.looper)
    }

    @Volatile
    private var context: Context? = null

    private var session: MediaSession? = null
    private var focusRequest: AudioFocusRequest? = null
    private var hasAudioFocus = false
    private var resumeOnFocusGain = false
    private var pausePendingFromFocus = false
    private var artwork: Bitmap? = null
    private var lastArtHash = 0
    private var lastArtSize = -1

    @Volatile
    var currentNotification: Notification? = null
        private set

    @Volatile
    var isPlaying: Boolean = false
        private set

    @Volatile
    private var hasTrack: Boolean = false

    fun attach(appContext: Context) {
        context = appContext.applicationContext
        ensureChannel(appContext.applicationContext)
    }

    /**
     * Called from Rust. Returns at once; artwork is decoded on a worker thread and the
     * notification/session is applied on the main thread. Artwork rule: non-null bytes
     * replace the art (an empty array clears it), null keeps the current art.
     */
    @JvmStatic
    fun update(
        title: String,
        artist: String,
        album: String,
        durationMs: Long,
        positionMs: Long,
        playing: Boolean,
        art: ByteArray?,
    ) {
        val ctx = context ?: RustifyActivity.applicationContext() ?: return
        context = ctx
        val safeTitle = title.ifBlank { "Rustify" }
        val safeArtist = artist.ifBlank { "" }
        val safeAlbum = album.ifBlank { "" }
        val safeDuration = durationMs.coerceAtLeast(0L)
        val safePosition = positionMs.coerceAtLeast(0L)

        try {
            worker.post {
                val artBitmap = try {
                    nextArtwork(art)
                } catch (_: Throwable) {
                    null
                }
                main.post {
                    // A failure here must never crash the UI thread during startup.
                    try {
                        apply(
                            ctx,
                            safeTitle,
                            safeArtist,
                            safeAlbum,
                            safeDuration,
                            safePosition,
                            playing,
                            artBitmap,
                        )
                    } catch (t: Throwable) {
                        CrashLog.block("media update failed: ${brief(t)}\n${android.util.Log.getStackTraceString(t)}\n")
                    }
                }
            }
        } catch (t: Throwable) {
            CrashLog.block("media worker failed: ${brief(t)}\n")
        }
    }

    @JvmStatic
    fun clear() {
        val ctx = context ?: return
        // Ordered after every update already queued on the worker thread.
        worker.post {
            artwork = null
            lastArtHash = 0
            lastArtSize = -1
            main.post {
                try {
                    hasTrack = false
                    isPlaying = false
                    resumeOnFocusGain = false
                    pausePendingFromFocus = false
                    abandonFocus(ctx)
                    currentNotification = null
                    val manager = ctx.getSystemService(NotificationManager::class.java)
                    manager?.cancel(NOTIFICATION_ID)
                    RustifyPlaybackService.stop(ctx)
                    session?.let { s ->
                        s.isActive = false
                        s.release()
                    }
                    session = null
                } catch (t: Throwable) {
                    CrashLog.block("media clear failed: ${brief(t)}\n")
                }
            }
        }
    }

    private fun apply(
        ctx: Context,
        title: String,
        artist: String,
        album: String,
        durationMs: Long,
        positionMs: Long,
        playing: Boolean,
        art: Bitmap?,
    ) {
        ensureChannel(ctx)
        val mediaSession = session ?: createSession(ctx).also { session = it }
        hasTrack = true
        val wasPlaying = isPlaying
        var active = playing
        if (playing) {
            if (pausePendingFromFocus && !hasAudioFocus) {
                // A stale playing update arrived while the call-induced pause is still on its way.
                active = false
            } else if (!wasPlaying || !hasAudioFocus) {
                active = ensureFocus(ctx)
                if (!active) {
                    resumeOnFocusGain = false
                    RustifyNative.action(1)
                } else {
                    resumeOnFocusGain = false
                }
            } else {
                resumeOnFocusGain = false
            }
        } else {
            pausePendingFromFocus = false
            if (!resumeOnFocusGain) {
                abandonFocus(ctx)
            }
        }
        isPlaying = active

        val metadata = MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
            .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, durationMs)
            .apply {
                if (art != null) {
                    putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art)
                    putBitmap(MediaMetadata.METADATA_KEY_ART, art)
                }
            }
            .build()
        mediaSession.setMetadata(metadata)

        val state = if (active) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED
        val builder = PlaybackState.Builder()
            .setActions(
                PlaybackState.ACTION_PLAY or
                    PlaybackState.ACTION_PAUSE or
                    PlaybackState.ACTION_PLAY_PAUSE or
                    PlaybackState.ACTION_SKIP_TO_NEXT or
                    PlaybackState.ACTION_SKIP_TO_PREVIOUS or
                    PlaybackState.ACTION_SEEK_TO or
                    PlaybackState.ACTION_STOP,
            )
            .setState(state, positionMs, if (active) 1f else 0f)
        if (durationMs > 0L) {
            builder.setBufferedPosition(durationMs)
        }
        mediaSession.setPlaybackState(builder.build())

        val notification = buildNotification(ctx, mediaSession, title, artist, album, active, art)
        currentNotification = notification
        val manager = ctx.getSystemService(NotificationManager::class.java)
        manager?.notify(NOTIFICATION_ID, notification)

        // Playback must not keep running without its foreground service. If the system refuses the
        // start (background restriction after a service kill), pause until the app is in front.
        val service = RustifyPlaybackService.instance
        val protected = if (service != null) {
            service.sync(notification, active)
        } else {
            RustifyPlaybackService.start(ctx)
        }
        if (active && !protected) {
            isPlaying = false
            RustifyNative.action(1)
        }
    }

    private fun ensureFocus(ctx: Context): Boolean {
        if (hasAudioFocus) return true
        val audio = ctx.getSystemService(AudioManager::class.java) ?: return false
        abandonFocus(ctx)
        val attrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
            .build()
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(attrs)
            .setAcceptsDelayedFocusGain(false)
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener({ change -> onFocusChange(change) }, main)
            .build()
        val granted = audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        if (granted) {
            focusRequest = request
            hasAudioFocus = true
        } else {
            focusRequest = null
            hasAudioFocus = false
            audio.abandonAudioFocusRequest(request)
        }
        return granted
    }

    private fun abandonFocus(ctx: Context) {
        val request = focusRequest
        focusRequest = null
        hasAudioFocus = false
        if (request != null) {
            ctx.getSystemService(AudioManager::class.java)?.abandonAudioFocusRequest(request)
        }
    }

    /** Runs on the main thread. Pauses for calls and other apps; resumes after a short loss. */
    private fun onFocusChange(change: Int) {
        when (change) {
            AudioManager.AUDIOFOCUS_LOSS -> {
                resumeOnFocusGain = false
                pausePendingFromFocus = false
                context?.let { abandonFocus(it) }
                if (isPlaying) RustifyNative.action(1)
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT,
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK,
            -> {
                hasAudioFocus = false
                if (isPlaying) {
                    resumeOnFocusGain = true
                    pausePendingFromFocus = true
                    RustifyNative.action(1)
                }
            }
            AudioManager.AUDIOFOCUS_GAIN -> {
                hasAudioFocus = true
                pausePendingFromFocus = false
                if (resumeOnFocusGain) {
                    resumeOnFocusGain = false
                    RustifyNative.action(0)
                }
            }
        }
    }

    private fun createSession(ctx: Context): MediaSession {
        val s = MediaSession(ctx, "Rustify")
        s.setPlaybackToLocal(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build(),
        )
        s.setFlags(
            MediaSession.FLAG_HANDLES_MEDIA_BUTTONS or
                MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS,
        )
        s.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = RustifyNative.action(0)
            override fun onPause() = RustifyNative.action(1)
            override fun onSkipToNext() = RustifyNative.action(3)
            override fun onSkipToPrevious() = RustifyNative.action(4)
            override fun onStop() = RustifyNative.action(5)
            override fun onSeekTo(pos: Long) = RustifyNative.seek(pos)
        }, main)
        s.isActive = true
        return s
    }

    private fun buildNotification(
        ctx: Context,
        mediaSession: MediaSession,
        title: String,
        artist: String,
        album: String,
        playing: Boolean,
        art: Bitmap?,
    ): Notification {
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val contentIntent = PendingIntent.getActivity(
            ctx,
            0,
            Intent(ctx, RustifyActivity::class.java).addFlags(
                Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP,
            ),
            flags,
        )
        val previous = actionIntent(ctx, ACTION_PREVIOUS, 1, flags)
        val toggle = actionIntent(ctx, ACTION_TOGGLE, 2, flags)
        val next = actionIntent(ctx, ACTION_NEXT, 3, flags)
        val toggleIcon = if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play
        val toggleLabel = if (playing) "Pause" else "Play"

        val style = Notification.MediaStyle()
            .setMediaSession(mediaSession.sessionToken)
            .setShowActionsInCompactView(0, 1, 2)

        val builder = Notification.Builder(ctx, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_rustify)
            .setContentTitle(title)
            .setContentText(artist)
            .setSubText(album.ifBlank { null })
            .setContentIntent(contentIntent)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setShowWhen(false)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setStyle(style)
            .addAction(Notification.Action.Builder(android.R.drawable.ic_media_previous, "Previous", previous).build())
            .addAction(Notification.Action.Builder(toggleIcon, toggleLabel, toggle).build())
            .addAction(Notification.Action.Builder(android.R.drawable.ic_media_next, "Next", next).build())
        if (art != null) builder.setLargeIcon(art)
        return builder.build()
    }

    private fun actionIntent(ctx: Context, action: String, requestCode: Int, flags: Int): PendingIntent {
        val intent = Intent(ctx, RustifyPlaybackService::class.java).setAction(action)
        return PendingIntent.getService(ctx, requestCode, intent, flags)
    }

    internal fun ensureChannel(ctx: Context) {
        val manager = ctx.getSystemService(NotificationManager::class.java) ?: return
        if (manager.getNotificationChannel(CHANNEL_ID) != null) return
        val channel = NotificationChannel(CHANNEL_ID, "Playback", NotificationManager.IMPORTANCE_LOW)
        channel.description = "Playback controls for Rustify"
        channel.setSound(null, null)
        channel.enableVibration(false)
        channel.setShowBadge(false)
        channel.lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        manager.createNotificationChannel(channel)
    }

    /** Runs on the worker thread only. */
    private fun nextArtwork(art: ByteArray?): Bitmap? {
        if (art == null) return artwork
        if (art.isEmpty()) {
            artwork = null
            lastArtHash = 0
            lastArtSize = 0
            return null
        }
        val hash = (art.size * 31) + art.contentHashCode()
        if (hash == lastArtHash && art.size == lastArtSize) return artwork
        val decoded = decodeArt(art)
        artwork = decoded
        lastArtHash = hash
        lastArtSize = art.size
        return decoded
    }

    private fun decodeArt(art: ByteArray): Bitmap? {
        return try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(art, 0, art.size, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            var sample = 1
            while (bounds.outWidth / (sample * 2) >= 512 && bounds.outHeight / (sample * 2) >= 512) {
                sample *= 2
            }
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            val decoded = BitmapFactory.decodeByteArray(art, 0, art.size, opts) ?: return null
            val max = maxOf(decoded.width, decoded.height)
            if (max > 512) {
                val scale = 512f / max
                val scaled = Bitmap.createScaledBitmap(
                    decoded,
                    (decoded.width * scale).toInt().coerceAtLeast(1),
                    (decoded.height * scale).toInt().coerceAtLeast(1),
                    true,
                )
                scaled
            } else {
                decoded
            }
        } catch (_: Throwable) {
            null
        }
    }
}
