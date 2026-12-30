package io.github.twinighted.rustifymobile

import android.app.Notification
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/**
 * Keeps Rustify alive while music plays in the background or the screen is
 * off, as a media playback foreground service.
 */
class RustifyPlaybackService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null

    override fun onCreate() {
        super.onCreate()
        instance = this
        try {
            RustifyActivity.installCrashLogger(applicationContext)
            RustifyMedia.ensureChannel(applicationContext)
        } catch (t: Throwable) {
            CrashLog.block("playback service create failed: ${brief(t)}\n")
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        try {
            when (intent?.action) {
                RustifyMedia.ACTION_PLAY -> RustifyNative.action(0)
                RustifyMedia.ACTION_PAUSE -> RustifyNative.action(1)
                RustifyMedia.ACTION_TOGGLE -> RustifyNative.action(2)
                RustifyMedia.ACTION_NEXT -> RustifyNative.action(3)
                RustifyMedia.ACTION_PREVIOUS -> RustifyNative.action(4)
                RustifyMedia.ACTION_STOP -> RustifyNative.action(5)
            }
            val notification = RustifyMedia.currentNotification
            if (notification == null) {
                stopSelf()
                return START_NOT_STICKY
            }
            if (!promote(notification, RustifyMedia.isPlaying) && RustifyMedia.isPlaying) {
                RustifyNative.action(1)
            }
        } catch (t: Throwable) {
            CrashLog.block("playback service command failed: ${brief(t)}\n")
            try {
                stopSelf()
            } catch (_: Throwable) {
            }
        }
        return START_NOT_STICKY
    }

    /** Updates an already running service without starting it again from the background. */
    fun sync(notification: Notification, playing: Boolean): Boolean {
        return promote(notification, playing)
    }

    private fun promote(notification: Notification, playing: Boolean): Boolean {
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(
                    RustifyMedia.NOTIFICATION_ID,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK,
                )
            } else {
                startForeground(RustifyMedia.NOTIFICATION_ID, notification)
            }
        } catch (t: Throwable) {
            // The system refused a foreground start (for example from the background).
            // Stop instead of leaving a startForegroundService() without startForeground().
            CrashLog.block("foreground start refused: ${brief(t)}\n")
            try {
                stopSelf()
            } catch (_: Throwable) {
            }
            return false
        }
        updateWakeLock(playing)
        return true
    }

    private fun updateWakeLock(playing: Boolean) {
        if (playing) {
            val lock = wakeLock ?: run {
                val power = applicationContext.getSystemService(Context.POWER_SERVICE) as? PowerManager
                power?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Rustify:playback")?.also {
                    it.setReferenceCounted(false)
                    wakeLock = it
                }
            }
            if (lock != null && !lock.isHeld) {
                try {
                    lock.acquire()
                } catch (_: Exception) {
                }
            }
        } else {
            wakeLock?.let {
                if (it.isHeld) {
                    try {
                        it.release()
                    } catch (_: Exception) {
                    }
                }
            }
        }
    }

    override fun onDestroy() {
        updateWakeLock(false)
        wakeLock = null
        if (instance === this) instance = null
        if (Build.VERSION.SDK_INT >= 24) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        @Volatile
        var instance: RustifyPlaybackService? = null
            private set

        fun start(ctx: Context): Boolean {
            return try {
                val intent = Intent(ctx, RustifyPlaybackService::class.java)
                if (Build.VERSION.SDK_INT >= 26) {
                    ctx.startForegroundService(intent)
                } else {
                    ctx.startService(intent)
                }
                true
            } catch (t: Throwable) {
                // Starting a foreground service from the background is not allowed.
                // The caller pauses playback instead of running without the service.
                CrashLog.step("playback service start refused: ${brief(t)}")
                false
            }
        }

        fun stop(ctx: Context) {
            try {
                ctx.stopService(Intent(ctx, RustifyPlaybackService::class.java))
            } catch (_: Exception) {
            }
        }
    }
}
