package io.github.twinighted.rustifymobile

import android.Manifest
import android.app.Dialog
import android.app.NativeActivity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Insets
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.util.Locale
import org.json.JSONObject

/**
 * Hosts the Rustify native window.
 *
 * Kotlin handles what the native side cannot do alone: the real window insets
 * (status bar, cutout, navigation bar, keyboard), the system back gesture, launching
 * intents, the fresh-start splash animation, notification permission and shortcuts to
 * the system battery and autostart settings.
 *
 * Startup is written step by step to `files/last-crash.txt` ([CrashLog]). Every step and
 * every call into native code is guarded: a failure is written to the trail and the next
 * step still runs. If the native side cannot start, the activity shows an English error
 * screen with the reason instead of closing.
 */
class RustifyActivity : NativeActivity() {
    private var askedNotificationPermission = false
    private var insetsFailureLogged = false
    private var backFailureLogged = false
    private var uriFailureLogged = false
    private var stopped = false

    /** True once `NativeActivity.onCreate` returned, so later super calls may reach native code. */
    private var nativeBaseCreated = false

    /** The window that hosts the fresh-start splash animation; null once the splash ends. */
    private var splashDialog: Dialog? = null

    /** The animation view inside [splashDialog], or null when no splash is shown. */
    private var splashView: SplashView? = null

    /** Starts the splash at the latest when the system splash never reports its exit. */
    private var splashTimer: Runnable? = null

    /** Set when the system splash screen has left the screen (Android 12+). */
    private var systemSplashGone = false

    /** Set on API 33+ so the back callback can be unregistered in onDestroy. */
    private var backCallback: Any? = null

    /** The full-screen error report shown when the app cannot start; null when there is none. */
    private var errorDialog: Dialog? = null

    /** Fires when the native side has not reported its first frame in time. */
    private var startupWatchdog: Runnable? = null

    /** True once onCreate finished its startup work; error reports wait until then. */
    @Volatile
    private var created = false

    /** A native error that arrived before the activity could show its error screen. */
    @Volatile
    private var pendingError: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // Kept first, so a native error that arrives during super.onCreate still finds us.
        current = this
        appContext = applicationContext
        CrashLog.begin(applicationContext)
        CrashLog.step("activity create")
        step("crash logger") { installCrashLogger(applicationContext) }
        nativeReady = false
        CrashLog.step(
            if (libraryError == null) {
                "native library loaded (System.loadLibrary)"
            } else {
                "native library load failed: $libraryError"
            },
        )
        step("device name") { writeDeviceName() }
        step("cutout") { configureCutout() }
        val fresh = savedInstanceState == null
        // The platform splash screen only exists on a fresh start, and its exit callback must
        // be registered before super.onCreate.
        if (fresh && Build.VERSION.SDK_INT >= 31) step("hold system splash") { Api31.holdExit(this) }
        try {
            super.onCreate(savedInstanceState)
            nativeBaseCreated = true
            CrashLog.step("native activity created (library loaded, native main started)")
        } catch (t: Throwable) {
            nativeBaseCreated = false
            nativeCreateError = brief(t)
            CrashLog.step("native activity create failed: ${brief(t)}")
            Log.e(TAG, "native activity create failed", t)
        }
        step("media attach") { RustifyMedia.attach(applicationContext) }
        if (nativeBaseCreated) {
            step("native attach callback") {
                onNativeAttach()
                CrashLog.step("native attach ok (JNI symbol resolved)")
            }
            if (Build.VERSION.SDK_INT >= 30) {
                step("insets listener") { Api30.setup(this) }
            } else {
                // The window fits between the system bars by itself, so no padding is needed.
                safeInsets(0, 0, 0, 0, -1)
            }
            if (Build.VERSION.SDK_INT >= 33) step("back callback") { Api33.registerBack(this) }
            // A fresh start plays the splash; a recreated activity (saved state) and a return from
            // the background (no onCreate) skip it.
            if (fresh) step("splash") { startSplash() }
            step("request insets") { requestInsets() }
            step("dispatch intent") { dispatchIntent(intent) }
            armStartupWatchdog()
            created = true
            val pending = pendingError
            pendingError = null
            if (pending != null) showErrorScreen(pending)
        } else {
            created = true
            pendingError = null
            showErrorScreen(
                "The native activity could not be created.\n\n" +
                    (nativeCreateError ?: libraryError ?: "The reason was not reported."),
            )
        }
    }

    override fun onStart() {
        if (nativeBaseCreated) {
            try {
                super.onStart()
            } catch (t: Throwable) {
                CrashLog.step("super.onStart failed: ${brief(t)}")
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        if (nativeBaseCreated) {
            try {
                super.onNewIntent(intent)
            } catch (t: Throwable) {
                CrashLog.step("super.onNewIntent failed: ${brief(t)}")
            }
        }
        setIntent(intent)
        step("new intent") { dispatchIntent(intent) }
    }

    override fun onResume() {
        if (nativeBaseCreated) {
            try {
                super.onResume()
            } catch (t: Throwable) {
                CrashLog.step("super.onResume failed: ${brief(t)}")
            }
        }
        stopped = false
        current = this
        CrashLog.step("resumed")
        step("request insets") { requestInsets() }
        // Android 12+ starts the animation from the system splash exit callback. Should that
        // callback not arrive, this timer starts it anyway.
        if (Build.VERSION.SDK_INT >= 31 && splashDialog != null) step("splash timer") { armSplashTimer() }
        armStartupWatchdog()
    }

    override fun onPause() {
        if (nativeBaseCreated) {
            try {
                super.onPause()
            } catch (t: Throwable) {
                CrashLog.step("super.onPause failed: ${brief(t)}")
            }
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        if (nativeBaseCreated) {
            try {
                super.onWindowFocusChanged(hasFocus)
            } catch (t: Throwable) {
                CrashLog.step("super.onWindowFocusChanged failed: ${brief(t)}")
            }
        }
        if (hasFocus) step("request insets") { requestInsets() }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        if (nativeBaseCreated) {
            try {
                super.onConfigurationChanged(newConfig)
            } catch (t: Throwable) {
                CrashLog.step("super.onConfigurationChanged failed: ${brief(t)}")
            }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        if (nativeBaseCreated) {
            try {
                super.onSaveInstanceState(outState)
            } catch (t: Throwable) {
                CrashLog.step("super.onSaveInstanceState failed: ${brief(t)}")
            }
        }
    }

    override fun onLowMemory() {
        if (nativeBaseCreated) {
            try {
                super.onLowMemory()
            } catch (t: Throwable) {
                CrashLog.step("super.onLowMemory failed: ${brief(t)}")
            }
        }
    }

    override fun onStop() {
        stopped = true
        CrashLog.step("stopped")
        cancelStartupWatchdog()
        // Returning from the background skips the splash: the app is already there.
        step("skip splash") { skipSplash() }
        if (nativeBaseCreated) {
            try {
                super.onStop()
            } catch (t: Throwable) {
                CrashLog.step("super.onStop failed: ${brief(t)}")
            }
        }
    }

    override fun onDestroy() {
        CrashLog.step("destroyed")
        cancelStartupWatchdog()
        if (Build.VERSION.SDK_INT >= 33) step("unregister back") { Api33.unregisterBack(this) }
        if (Build.VERSION.SDK_INT >= 31) step("release system splash") { Api31.release(this) }
        step("clear splash") { clearSplash() }
        dismissErrorScreen()
        if (current === this) current = null
        if (nativeBaseCreated) {
            try {
                super.onDestroy()
            } catch (t: Throwable) {
                CrashLog.step("super.onDestroy failed: ${brief(t)}")
            }
        }
    }

    @Deprecated("Used on Android 12 and older; Android 13+ delivers back through Api33.")
    override fun onBackPressed() {
        handleBack()
    }

    private fun handleBack() {
        if (splashDialog != null) {
            skipSplash()
            return
        }
        if (errorDialog != null) {
            closeErrorScreen()
            return
        }
        // Back before the first frame means the app never came up: leave cleanly instead of
        // sending back to a native side that cannot answer.
        if (!nativeReady) {
            closeErrorScreen()
            return
        }
        safeBack()
    }

    /**
     * Shows the splash in its own hardware-accelerated window. The NativeActivity window's
     * surface belongs to the Rust renderer, so views added to the activity window are never
     * drawn; a dialog has a window of its own that sits right above the native window.
     */
    private fun startSplash() {
        try {
            val dialog = object : Dialog(this, R.style.SplashTheme) {
                @Deprecated("Used on Android 12 and older; Android 13+ delivers back through Api33.")
                override fun onBackPressed() {
                    skipSplash()
                }
            }
            dialog.setCancelable(false)
            dialog.setCanceledOnTouchOutside(false)
            val (shader, highFps) = splashPrefs()
            val view = SplashView(this, shader, highFps) { onSplashAnimationEnd() }
            dialog.setContentView(view)
            prepareSplashWindow(dialog.window, highFps)
            dialog.show()
            splashDialog = dialog
            splashView = view
            CrashLog.step("splash shown (shader=$shader, high performance=$highFps)")
            if (Build.VERSION.SDK_INT >= 33) Api33.registerSplashBack(dialog) { skipSplash() }
            // The system splash has already left (or there is none on Android 8-11): start now.
            if (systemSplashGone || Build.VERSION.SDK_INT < 31) view.start()
        } catch (t: Throwable) {
            CrashLog.step("splash failed: ${brief(t)}")
            Log.e(TAG, "splash failed", t)
            step("clear failed splash") { clearSplash() }
        }
    }

    /** The saved GPU shader splash and high performance choices; defaults are shader on, high performance on. */
    private fun splashPrefs(): Pair<Boolean, Boolean> {
        var shader = true
        var highFps = true
        try {
            val file = File(File(filesDir, "rustify"), "splash.json")
            if (file.isFile) {
                val json = JSONObject(file.readText())
                shader = json.optBoolean("shader", true)
                highFps = json.optBoolean("high_fps", true)
            }
        } catch (_: Throwable) {
            // Keep the defaults.
        }
        return shader to highFps
    }

    /** Stores the phone's name for the player screen; Rust reads it once at the first song. */
    private fun writeDeviceName() {
        try {
            val dir = File(filesDir, "rustify")
            dir.mkdirs()
            val chosen = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.trim().orEmpty()
            val name = chosen.ifEmpty { Build.MODEL?.trim().orEmpty() }.ifEmpty { "This phone" }
            File(dir, "device.txt").writeText(name)
        } catch (_: Throwable) {
            // The player falls back to "This phone".
        }
    }

    /** Asks the panel for its fastest mode while the splash runs, in high performance mode. */
    @Suppress("DEPRECATION")
    private fun applyHighFrameRate(window: Window) {
        try {
            val display = windowManager.defaultDisplay ?: return
            val best = display.supportedModes.maxByOrNull { it.refreshRate } ?: return
            if (best.refreshRate > 60.5f) {
                window.attributes = window.attributes.apply { preferredDisplayModeId = best.modeId }
            }
        } catch (_: Throwable) {
            // Keep the default mode of the display.
        }
    }

    /** Makes the splash window full-screen black, edge to edge, with light system bar icons. */
    @Suppress("DEPRECATION")
    private fun prepareSplashWindow(window: Window?, highFps: Boolean) {
        window ?: return
        window.setBackgroundDrawable(ColorDrawable(Color.BLACK))
        window.addFlags(
            WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED or
                WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS,
        )
        window.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        if (highFps) applyHighFrameRate(window)
        if (Build.VERSION.SDK_INT >= 30) {
            edgeToEdge(window, cutoutAlways = true)
            return
        }
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT
        window.decorView.systemUiVisibility = (
            View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
                View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            )
        if (Build.VERSION.SDK_INT >= 28) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
    }

    /** Runs on the UI thread when the system splash screen has left the screen (Android 12+). */
    private fun onSystemSplashGone() {
        systemSplashGone = true
        CrashLog.step("system splash gone")
        step("cancel splash timer") { cancelSplashTimer() }
        try {
            splashView?.start()
        } catch (t: Throwable) {
            CrashLog.step("splash start failed: ${brief(t)}")
        }
    }

    private fun armSplashTimer() {
        if (splashTimer != null) return
        val run = Runnable {
            splashTimer = null
            try {
                splashView?.start()
            } catch (t: Throwable) {
                CrashLog.step("splash timer start failed: ${brief(t)}")
            }
        }
        splashTimer = run
        window.decorView.postDelayed(run, SPLASH_START_DELAY_MS)
    }

    private fun cancelSplashTimer() {
        val run = splashTimer ?: return
        splashTimer = null
        try {
            window.decorView.removeCallbacks(run)
        } catch (_: Throwable) {
            // The window is already gone.
        }
    }

    /** Shows the error screen when the native side has not presented its first frame in time. */
    private fun armStartupWatchdog() {
        if (nativeReady || startupWatchdog != null || !nativeBaseCreated) return
        val run = Runnable {
            startupWatchdog = null
            if (!nativeReady) {
                val last = CrashLog.lastStep.ifEmpty { "no step recorded" }
                CrashLog.step("watchdog: no first frame after ${STARTUP_WATCHDOG_MS / 1000} s")
                showErrorScreen("The app did not finish starting in time.\n\nLast step: $last.")
            }
        }
        startupWatchdog = run
        try {
            window.decorView.postDelayed(run, STARTUP_WATCHDOG_MS)
        } catch (_: Throwable) {
            startupWatchdog = null
        }
    }

    private fun cancelStartupWatchdog() {
        val run = startupWatchdog ?: return
        startupWatchdog = null
        try {
            window.decorView.removeCallbacks(run)
        } catch (_: Throwable) {
            // The window is already gone.
        }
    }

    /** Runs on the UI thread when the splash animation reaches its black end frame. */
    private fun onSplashAnimationEnd() {
        CrashLog.step("splash animation ended (native ready: $nativeReady)")
        if (nativeReady) finishSplashNow() else armStartupWatchdog()
    }

    /** Runs on the UI thread after Rust presented its first frame. */
    private fun onNativeReady() {
        if (splashView?.isFinished != false) finishSplashNow()
    }

    /** Removes the splash when both the animation and the app are done. */
    private fun finishSplashNow() {
        step("clear splash") { clearSplash() }
        cancelStartupWatchdog()
        if (!stopped) step("notification permission") { requestNotificationPermission() }
    }

    /** Ends the splash at once, for example when the user goes back or leaves the app. */
    private fun skipSplash() {
        val view = splashView
        clearSplash()
        try {
            view?.skip()
        } catch (t: Throwable) {
            CrashLog.step("splash skip failed: ${brief(t)}")
        }
    }

    private fun clearSplash() {
        cancelSplashTimer()
        splashView = null
        val dialog = splashDialog ?: return
        splashDialog = null
        try {
            dialog.dismiss()
        } catch (_: Throwable) {
            // The window is already gone.
        }
    }

    /** Shows a full-screen English error report with the reason; the app stays open to show it. */
    private fun showErrorScreen(reason: String) {
        if (isFinishing || isDestroyed) return
        step("clear splash") { clearSplash() }
        cancelStartupWatchdog()
        val existing = errorDialog
        if (existing != null && existing.isShowing) return
        try {
            val dialog = Dialog(this, R.style.SplashTheme)
            dialog.setCancelable(true)
            dialog.setCanceledOnTouchOutside(false)
            val dp = resources.displayMetrics.density
            fun px(v: Int) = (v * dp).toInt()
            val root = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setBackgroundColor(Color.BLACK)
                setPadding(px(24), px(48), px(24), px(24))
            }
            val title = TextView(this).apply {
                text = "Rustify could not start"
                setTextColor(Color.WHITE)
                textSize = 22f
                setTypeface(typeface, Typeface.BOLD)
                setPadding(0, 0, 0, px(16))
            }
            val body = TextView(this).apply {
                text = "$reason\n\n" +
                    "Rustify saved a startup report in its files/last-crash.txt file " +
                    "(Android/data/io.github.twinighted.rustifymobile/files/last-crash.txt). " +
                    "Tap Share report to send it to the developer."
                setTextColor(Color.rgb(0xDD, 0xDD, 0xDD))
                textSize = 15f
                setTextIsSelectable(true)
            }
            val scroll = ScrollView(this).apply {
                addView(body)
                layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
            }
            val share = Button(this).apply {
                text = "Share report"
                setOnClickListener { shareReport() }
            }
            val close = Button(this).apply {
                text = "Close"
                setOnClickListener { closeErrorScreen() }
            }
            val buttons = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
            }
            buttons.addView(share, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            buttons.addView(close, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            root.addView(title)
            root.addView(scroll)
            root.addView(buttons)
            dialog.setContentView(root)
            dialog.setOnDismissListener { if (errorDialog === dialog) errorDialog = null }
            dialog.show()
            errorDialog = dialog
            CrashLog.step("error screen shown")
        } catch (t: Throwable) {
            Log.e(TAG, "error screen failed", t)
            CrashLog.step("error screen failed: ${brief(t)}")
            try {
                Toast.makeText(applicationContext, "Rustify could not start: $reason", Toast.LENGTH_LONG).show()
            } catch (_: Throwable) {
                // Nothing else can be shown.
            }
        }
    }

    private fun dismissErrorScreen() {
        val dialog = errorDialog ?: return
        errorDialog = null
        try {
            dialog.dismiss()
        } catch (_: Throwable) {
            // Already gone.
        }
    }

    /** Sends the startup report to another app, such as a mail app or a chat app. */
    private fun shareReport() {
        try {
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_SUBJECT, "Rustify Mobile startup report")
                putExtra(Intent.EXTRA_TEXT, CrashLog.report())
            }
            startActivity(Intent.createChooser(send, "Share startup report"))
        } catch (t: Throwable) {
            CrashLog.step("share report failed: ${brief(t)}")
            try {
                Toast.makeText(applicationContext, "Could not open the share sheet", Toast.LENGTH_SHORT).show()
            } catch (_: Throwable) {
                // Nothing else can be shown.
            }
        }
    }

    /** Leaves the app from the error screen; the native side has nothing to go back to. */
    private fun closeErrorScreen() {
        dismissErrorScreen()
        try {
            finishAndRemoveTask()
        } catch (_: Throwable) {
            try {
                finish()
            } catch (_: Throwable) {
                // The system closes it.
            }
        }
    }

    private fun dispatchIntent(intent: Intent?) {
        val uri = intent?.dataString?.takeIf { it.isNotEmpty() } ?: return
        try {
            onNativeUri(uri)
        } catch (t: Throwable) {
            if (!uriFailureLogged) {
                uriFailureLogged = true
                CrashLog.step("native call onNativeUri failed: ${brief(t)}")
            }
        }
    }

    /** Calls the native inset callback; an older or incomplete library must not crash the UI. */
    private fun safeInsets(left: Int, top: Int, right: Int, bottom: Int, ime: Int) {
        try {
            onNativeInsets(left, top, right, bottom, ime)
        } catch (t: Throwable) {
            if (!insetsFailureLogged) {
                insetsFailureLogged = true
                CrashLog.step("native call onNativeInsets failed: ${brief(t)}")
            }
        }
    }

    /** Calls the native back callback; a missing symbol must not crash the back gesture. */
    private fun safeBack() {
        try {
            onNativeBack()
        } catch (t: Throwable) {
            if (!backFailureLogged) {
                backFailureLogged = true
                CrashLog.step("native call onNativeBack failed: ${brief(t)}")
            }
        }
    }

    /** Runs one startup step; a failure is written to the trail and the next step still runs. */
    private inline fun step(label: String, block: () -> Unit) {
        try {
            block()
        } catch (t: Throwable) {
            CrashLog.step("$label failed: ${brief(t)}")
            Log.e(TAG, "$label failed", t)
        }
    }

    /** Asked once per activity, after the UI replaces the splash, so the dialog never covers it. */
    private fun requestNotificationPermission() {
        if (askedNotificationPermission) return
        askedNotificationPermission = true
        if (Build.VERSION.SDK_INT < 33) return
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), NOTIFICATION_PERMISSION_REQUEST)
    }

    private fun requestInsets() {
        val decor: View = window.decorView
        decor.post { decor.requestApplyInsets() }
    }

    private fun configureCutout() {
        if (Build.VERSION.SDK_INT >= 28) {
            val window: Window = window
            val lp: WindowManager.LayoutParams = window.attributes
            lp.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            window.attributes = lp
        }
    }

    /** Tells native code that the activity is there and its JNI callbacks resolve. */
    private external fun onNativeAttach()

    private external fun onNativeBack()

    /** Insets in physical pixels from the bottom edge; `ime < 0` means the window fits. */
    private external fun onNativeInsets(left: Int, top: Int, right: Int, bottom: Int, ime: Int)

    /** A `spotify:` or `https://open.spotify.com/...` link that launched or reached the activity. */
    private external fun onNativeUri(uri: String)

    companion object {
        const val TAG = "Rustify"
        private const val NOTIFICATION_PERMISSION_REQUEST = 1001

        /** Backup start for the splash animation when the system splash reports no exit. */
        private const val SPLASH_START_DELAY_MS = 450L

        /** Shows the error screen when native code has not presented a frame after this time. */
        private const val STARTUP_WATCHDOG_MS = 15_000L

        /** Why `System.loadLibrary` failed in the static init, or null when it worked. */
        @Volatile
        private var libraryError: String? = null

        /** Why the native activity could not be created, or null when it worked. */
        @Volatile
        private var nativeCreateError: String? = null

        init {
            // NativeActivity opens librustify.so with dlopen, which does not add it to ART's
            // per-class-loader library table. Loading it here through System.loadLibrary
            // registers it for this app's class loader, so the native methods declared in
            // RustifyActivity and RustifyNative resolve. The same file is already open, so this
            // is a reference count bump, not a second copy.
            try {
                System.loadLibrary("rustify")
            } catch (t: Throwable) {
                libraryError = brief(t)
                Log.e(TAG, "could not load librustify; native callbacks are unavailable", t)
            }
        }

        @Volatile
        private var current: RustifyActivity? = null

        @Volatile
        private var appContext: Context? = null

        /** Set when Rust reports its first frame on screen. */
        @Volatile
        private var nativeReady = false

        @Volatile
        private var crashLoggerInstalled = false

        internal fun applicationContext(): Context? = appContext

        /**
         * The last-resort crash log: every uncaught exception is appended to
         * `files/last-crash.txt` under the startup steps and logged under the tag Rustify
         * before the system handler runs.
         */
        internal fun installCrashLogger(context: Context) {
            CrashLog.attach(context)
            if (crashLoggerInstalled) return
            crashLoggerInstalled = true
            val previous = Thread.getDefaultUncaughtExceptionHandler()
            Thread.setDefaultUncaughtExceptionHandler { thread, error ->
                try {
                    val trace = Log.getStackTraceString(error)
                    val stamp = java.text.SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(java.util.Date())
                    CrashLog.block("\nFATAL EXCEPTION on thread ${thread.name} at $stamp\n$trace\n")
                } catch (_: Throwable) {
                    // Nothing more can be logged.
                }
                if (previous != null) {
                    try {
                        previous.uncaughtException(thread, error)
                    } catch (_: Throwable) {
                        android.os.Process.killProcess(android.os.Process.myPid())
                    }
                } else {
                    android.os.Process.killProcess(android.os.Process.myPid())
                }
            }
        }

        /** Shows a short message over the app, such as "starting slowly". */
        @JvmStatic
        fun showMessage(message: String) {
            val activity = current ?: return
            activity.runOnUiThread {
                if (!activity.isFinishing) {
                    try {
                        Toast.makeText(activity.applicationContext, message, Toast.LENGTH_LONG).show()
                    } catch (_: Throwable) {
                        // Nothing else can be shown.
                    }
                }
            }
        }

        /**
         * Shows the error screen with the reason Rust gave. Called when the native side
         * cannot start; the activity stays open so the user can read the reason.
         */
        @JvmStatic
        fun showError(message: String) {
            CrashLog.block("FATAL: $message\n")
            val activity = current
            if (activity == null) {
                CrashLog.step("error before the activity existed: ${message.lineSequence().firstOrNull() ?: ""}")
                return
            }
            activity.runOnUiThread {
                try {
                    if (!activity.created || activity.isFinishing || activity.isDestroyed) {
                        activity.pendingError = message
                    } else {
                        activity.showErrorScreen(message)
                    }
                } catch (t: Throwable) {
                    Log.e(TAG, "showError failed", t)
                    CrashLog.step("showError failed: ${brief(t)}")
                }
            }
        }

        /** Rust calls this after its first frame is on screen. Opens the app once the splash ends. */
        @JvmStatic
        fun notifyReady() {
            nativeReady = true
            CrashLog.step("native ready received")
            val activity = current ?: return
            activity.runOnUiThread {
                try {
                    activity.pendingError = null
                    activity.dismissErrorScreen()
                    activity.onNativeReady()
                } catch (t: Throwable) {
                    CrashLog.step("native ready handler failed: ${brief(t)}")
                }
            }
        }

        /** Opens the system battery optimisation exemption request for this app. */
        @JvmStatic
        fun openBatterySettings() {
            val context = current ?: appContext ?: return
            val run = Runnable {
                val packageUri = Uri.parse("package:${context.packageName}")
                val tries = listOf(
                    Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, packageUri),
                    Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, packageUri),
                )
                launchFirst(context, tries)
            }
            if (context is android.app.Activity) context.runOnUiThread(run) else run.run()
        }

        /** Opens the HyperOS / MIUI autostart screen, with a safe fallback to app details. */
        @JvmStatic
        fun openAutostartSettings() {
            val context = current ?: appContext ?: return
            val run = Runnable {
                val packageUri = Uri.parse("package:${context.packageName}")
                val miui = Intent()
                    .setComponent(
                        ComponentName(
                            "com.miui.securitycenter",
                            "com.miui.permcenter.autostart.AutoStartManagementActivity",
                        ),
                    )
                val miuiAction = Intent("miui.intent.action.OP_AUTO_START")
                    .addCategory(Intent.CATEGORY_DEFAULT)
                    .setComponent(ComponentName("com.miui.securitycenter", "com.miui.permcenter.autostart.AutoStartManagementActivity"))
                val miuiPermissions = Intent("miui.intent.action.APP_PERM_EDITOR")
                    .setComponent(
                        ComponentName(
                            "com.miui.securitycenter",
                            "com.miui.permcenter.permissions.PermissionsEditorActivity",
                        ),
                    )
                    .putExtra("extra_pkgname", context.packageName)
                val tries = listOf(
                    miui,
                    miuiAction,
                    miuiPermissions,
                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, packageUri),
                )
                launchFirst(context, tries)
            }
            if (context is android.app.Activity) context.runOnUiThread(run) else run.run()
        }

        /** Draws behind transparent system bars with dark icons (Android 11+). */
        @android.annotation.TargetApi(30)
        private fun edgeToEdge(window: Window, cutoutAlways: Boolean) {
            window.setDecorFitsSystemWindows(false)
            window.statusBarColor = Color.TRANSPARENT
            window.navigationBarColor = Color.TRANSPARENT
            window.isStatusBarContrastEnforced = false
            window.isNavigationBarContrastEnforced = false
            window.insetsController?.setSystemBarsAppearance(
                0,
                WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS,
            )
            if (cutoutAlways) {
                window.attributes = window.attributes.apply {
                    layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                }
            }
        }

        private fun launchFirst(context: Context, tries: List<Intent>) {
            for (intent in tries) {
                try {
                    if (context !is android.app.Activity) {
                        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    context.startActivity(intent)
                    return
                } catch (_: Exception) {
                    // Try the next screen.
                }
            }
            if (context is android.app.Activity) {
                Toast.makeText(
                    context,
                    "Could not open the system settings screen.",
                    Toast.LENGTH_SHORT,
                ).show()
            }
        }
    }

    /** Only loaded on Android 11 and newer, where the decor can draw behind the system bars. */
    @android.annotation.TargetApi(30)
    private object Api30 {
        fun setup(activity: RustifyActivity) {
            val window: Window = activity.window
            edgeToEdge(window, cutoutAlways = false)
            window.decorView.setOnApplyWindowInsetsListener { _, insets ->
                try {
                    val bars: Insets = insets.getInsets(
                        WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
                    )
                    val ime: Insets = insets.getInsets(WindowInsets.Type.ime())
                    activity.safeInsets(bars.left, bars.top, bars.right, bars.bottom, ime.bottom)
                } catch (t: Throwable) {
                    if (!activity.insetsFailureLogged) {
                        activity.insetsFailureLogged = true
                        CrashLog.step("insets listener failed: ${brief(t)}")
                    }
                }
                insets
            }
        }
    }

    /**
     * Android 13+ back dispatch (the predictive back dispatcher). On Android 16 with target
     * SDK 36 this is the only back path: `onBackPressed` and `enableOnBackInvokedCallback=false`
     * are ignored there.
     */
    @android.annotation.TargetApi(33)
    private object Api33 {
        fun registerBack(activity: RustifyActivity) {
            val callback = android.window.OnBackInvokedCallback { activity.handleBack() }
            activity.backCallback = callback
            activity.onBackInvokedDispatcher.registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                callback,
            )
        }

        fun unregisterBack(activity: RustifyActivity) {
            val callback = activity.backCallback as? android.window.OnBackInvokedCallback ?: return
            activity.backCallback = null
            activity.onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
        }

        /** Back while the splash window has focus skips the animation. */
        fun registerSplashBack(dialog: Dialog, onBack: () -> Unit) {
            val callback = android.window.OnBackInvokedCallback { onBack() }
            dialog.onBackInvokedDispatcher.registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                callback,
            )
        }
    }

    /**
     * Android 12+ platform splash screen. Its exit callback fires when the starting window is
     * about to leave (right after the native window is marked drawn). Removing the system
     * splash view at once reveals the in-app [SplashView] window underneath, and the callback
     * starts the animation clock at that moment.
     */
    @android.annotation.TargetApi(31)
    private object Api31 {
        fun holdExit(activity: RustifyActivity) {
            val splash = activity.splashScreen ?: return
            splash.setOnExitAnimationListener { view ->
                remove(view)
                activity.onSystemSplashGone()
            }
        }

        fun release(activity: RustifyActivity) {
            try {
                activity.splashScreen?.clearOnExitAnimationListener()
            } catch (_: Exception) {
                // The activity is already gone.
            }
        }

        private fun remove(view: android.window.SplashScreenView) {
            try {
                view.remove()
            } catch (_: Exception) {
                // The splash screen view is already removed.
            }
        }
    }
}
