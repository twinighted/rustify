package io.github.twinighted.rustifymobile

import android.app.NativeActivity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Insets
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.Log
import android.view.Display
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher

/**
 * The one activity of Rustify Mobile. It hosts the Rust NativeActivity and
 * keeps the system informed about insets, focus, Back and the watchdog.
 *
 * The native library is loaded before the native activity starts, so the Rust
 * thread can call back into [Shell] from its very first instruction.
 */
class RustifyActivity : NativeActivity() {
    private companion object {
        const val TAG = "Rustify"

        /** The host loop must have beaten within this time while we are in front. */
        const val HANG_AGE_MS = 9000L

        /** Grace for the engine to reach its first pass after the activity resumes. */
        const val START_GRACE_MS = 20000L
    }

    @Volatile
    private var resumed = false

    @Volatile
    private var resumedAt = 0L

    @Volatile
    private var hangShown = false
    private var imeShown = false
    private var lastHangAt = 0L
    private var watchdog: Thread? = null
    private val watchdogLock = java.lang.Object()
    private var backCallback: OnBackInvokedCallback? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // 1. Register with the shell and load the library before native code runs.
        Shell.attach(this)
        Shell.crumb("activity onCreate")
        try {
            Native.load()
            Shell.crumb("native library loaded")
        } catch (t: Throwable) {
            Log.e(TAG, "native library failed to load", t)
            Shell.crumb("native library failed: $t")
            try {
                super.onCreate(savedInstanceState)
            } catch (inner: Throwable) {
                Log.e(TAG, "native activity failed to start", inner)
            }
            Shell.showFatal("The native engine could not be loaded on this phone.\n\n$t")
            return
        }

        configureWindow()

        // The intent may already carry a link or shared text.
        handleIntent(intent)

        try {
            super.onCreate(savedInstanceState)
        } catch (t: Throwable) {
            Log.e(TAG, "native activity failed to start", t)
            Shell.crumb("native activity failed: $t")
            Shell.showFatal("The native engine stopped while the window was created.\n\n$t")
            return
        }
        Shell.crumb("activity created")

        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        val decor = window.decorView
        decor.setOnApplyWindowInsetsListener { _, insets ->
            val left: Int
            val top: Int
            val right: Int
            val bottom: Int
            if (Build.VERSION.SDK_INT >= 30) {
                val i: Insets = insets.getInsets(
                    WindowInsets.Type.systemBars() or
                        WindowInsets.Type.displayCutout() or
                        WindowInsets.Type.ime()
                )
                left = i.left
                top = i.top
                right = i.right
                bottom = i.bottom
            } else {
                @Suppress("DEPRECATION")
                left = insets.systemWindowInsetLeft
                @Suppress("DEPRECATION")
                top = insets.systemWindowInsetTop
                @Suppress("DEPRECATION")
                right = insets.systemWindowInsetRight
                @Suppress("DEPRECATION")
                bottom = insets.systemWindowInsetBottom
            }
            try {
                Native.insets(left, top, right, bottom)
            } catch (t: Throwable) {
                Log.w(TAG, "insets", t)
            }
            try {
                val up = if (Build.VERSION.SDK_INT >= 30) {
                    insets.isVisible(WindowInsets.Type.ime())
                } else {
                    @Suppress("DEPRECATION")
                    insets.systemWindowInsetBottom > 120
                }
                if (up != imeShown) {
                    imeShown = up
                    Native.imeVisible(up)
                }
            } catch (t: Throwable) {
                Log.w(TAG, "ime visible", t)
            }
            insets
        }
        decor.requestApplyInsets()

        if (Build.VERSION.SDK_INT >= 33) {
            val cb = OnBackInvokedCallback {
                try {
                    Native.back()
                } catch (t: Throwable) {
                    Log.w(TAG, "back", t)
                }
            }
            backCallback = cb
            onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT, cb
            )
        }
    }

    /** Edge to edge, transparent bars, cutout allowed, 120 Hz when the panel has it. */
    private fun configureWindow() {
        val w = window
        w.statusBarColor = Color.TRANSPARENT
        w.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= 30) {
            w.setDecorFitsSystemWindows(false)
            val lp = w.attributes
            lp.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            w.attributes = lp
        } else {
            @Suppress("DEPRECATION")
            w.decorView.systemUiVisibility =
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
                    View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                    View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            if (Build.VERSION.SDK_INT >= 28) {
                val lp = w.attributes
                lp.layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                w.attributes = lp
            }
        }
        if (Build.VERSION.SDK_INT >= 29) {
            w.isStatusBarContrastEnforced = false
            w.isNavigationBarContrastEnforced = false
        }
    }

    private fun preferHighRefresh() {
        try {
            val display: Display = windowManager.defaultDisplay ?: return
            val current: Display.Mode? = display.mode
            var best: Display.Mode? = current
            for (mode in display.supportedModes) {
                if (current != null &&
                    mode.physicalWidth == current.physicalWidth &&
                    mode.physicalHeight == current.physicalHeight &&
                    (best == null || mode.refreshRate > best.refreshRate)
                ) {
                    best = mode
                }
            }
            if (best == null) return
            val lp = window.attributes
            var change = false
            if (lp.preferredRefreshRate != best.refreshRate) {
                lp.preferredRefreshRate = best.refreshRate
                change = true
            }
            if (lp.preferredDisplayModeId != best.modeId) {
                lp.preferredDisplayModeId = best.modeId
                change = true
            }
            if (change) window.attributes = lp
        } catch (t: Throwable) {
            Log.w(TAG, "refresh rate", t)
        }
    }

    private fun handleIntent(intent: Intent?) {
        if (intent == null) return
        val action = intent.action
        var link: String? = null
        try {
            if (Intent.ACTION_VIEW == action) {
                val data: Uri? = intent.data
                if (data != null) link = data.toString()
            } else if (Intent.ACTION_SEND == action) {
                link = intent.getStringExtra(Intent.EXTRA_TEXT)
            }
        } catch (t: Throwable) {
            Log.w(TAG, "intent", t)
        }
        if (!link.isNullOrEmpty()) {
            try {
                Native.uri(link)
            } catch (t: Throwable) {
                Log.w(TAG, "uri", t)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIntent(intent)
    }

    public override fun onResume() {
        super.onResume()
        Shell.attach(this)
        resumedAt = SystemClock.uptimeMillis()
        hangShown = false
        resumed = true
        try {
            Native.foreground(true)
        } catch (t: Throwable) {
            Log.w(TAG, "foreground", t)
        }
        preferHighRefresh()
        window.decorView.requestApplyInsets()
        startWatchdog()
        synchronized(watchdogLock) { watchdogLock.notifyAll() }
        Shell.crumb("activity resumed")
    }

    public override fun onPause() {
        resumed = false
        try {
            // Stop native drawing before the system tears the surface down.
            Native.foreground(false)
        } catch (t: Throwable) {
            Log.w(TAG, "pause", t)
        }
        super.onPause()
        // Let the watchdog thread sleep until the next resume.
        synchronized(watchdogLock) { watchdogLock.notifyAll() }
        Shell.crumb("activity paused")
    }

    override fun onDestroy() {
        resumed = false
        val thread = watchdog
        watchdog = null
        if (thread != null) {
            try {
                thread.interrupt()
            } catch (_: Throwable) {
            }
        }
        val cb = backCallback
        if (Build.VERSION.SDK_INT >= 33 && cb != null) {
            try {
                onBackInvokedDispatcher.unregisterOnBackInvokedCallback(cb)
            } catch (_: Throwable) {
            }
            backCallback = null
        }
        // Tell the native loop to stop before the system waits for it. The
        // shell stays attached until the loop has saved its state and stopped
        // the playback service.
        try {
            Native.destroyed()
        } catch (t: Throwable) {
            Log.w(TAG, "destroyed", t)
        }
        try {
            super.onDestroy()
        } finally {
            Shell.detach(this)
        }
    }

    /** Called by the shell when the hang dialog is dismissed. */
    internal fun clearHang() {
        hangShown = false
        lastHangAt = SystemClock.uptimeMillis()
    }

    @Deprecated("Used on Android 12 and older; Android 13+ uses the back callback.")
    override fun onBackPressed() {
        try {
            Native.back()
        } catch (_: Throwable) {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
    }

    /**
     * Watches the native loop while the activity is in front. A negative age
     * of -2 means the loop is idle (nothing to draw, waiting for input), which
     * is healthy; -1 means it has not answered yet since the resume.
     */
    private fun startWatchdog() {
        if (watchdog != null) return
        val thread = Thread({
            while (!Thread.currentThread().isInterrupted) {
                try {
                    synchronized(watchdogLock) {
                        // No timed wait while the app is not in front: the
                        // thread sleeps until onResume wakes it, so a paused
                        // app uses no timer and no battery.
                        if (!resumed) {
                            watchdogLock.wait()
                        } else {
                            watchdogLock.wait(1000)
                        }
                    }
                } catch (_: InterruptedException) {
                    return@Thread
                }
                if (!resumed || hangShown) continue
                val age: Long = try {
                    Native.hostAgeMs()
                } catch (_: Throwable) {
                    continue
                }
                val now = SystemClock.uptimeMillis()
                val hung = when {
                    age == -2L -> false
                    age >= 0 -> age > HANG_AGE_MS
                    else -> now - resumedAt > START_GRACE_MS
                }
                if (hung && now - lastHangAt >= 15000L) {
                    hangShown = true
                    lastHangAt = now
                    val why = if (age < 0) {
                        "The engine did not start in time."
                    } else {
                        "The engine has not answered for ${age / 1000} seconds."
                    }
                    Shell.crumb("watchdog: host unresponsive, age=$age ms")
                    Shell.showHang(
                        "Rustify stopped responding.\n\n$why\n\nTap Wait to give it more time, " +
                            "or share the report so the cause can be fixed."
                    )
                }
            }
        }, "rustify-watchdog")
        thread.isDaemon = true
        watchdog = thread
        thread.start()
    }
}
