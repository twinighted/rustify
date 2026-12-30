package io.github.twinighted.rustifymobile

import android.Manifest
import android.app.Dialog
import android.app.NativeActivity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Insets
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
import android.widget.Toast
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import org.json.JSONObject

/**
 * Hosts the Rustify native window.
 *
 * Kotlin handles what the native side cannot do alone: the real window insets
 * (status bar, cutout, navigation bar, keyboard), the system back gesture, launching
 * intents, the fresh-start splash animation, notification permission and shortcuts to
 * the system battery and autostart settings.
 */
class RustifyActivity : NativeActivity() {
    private var askedNotificationPermission = false
    private var insetsMissingLogged = false
    private var stopped = false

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

    override fun onCreate(savedInstanceState: Bundle?) {
        installCrashLogger(applicationContext)
        nativeReady = false
        writeDeviceName()
        configureCutout()
        val fresh = savedInstanceState == null
        // The platform splash screen only exists on a fresh start, and its exit callback must
        // be registered before super.onCreate.
        if (fresh && Build.VERSION.SDK_INT >= 31) Api31.holdExit(this)
        super.onCreate(savedInstanceState)
        current = this
        appContext = applicationContext
        RustifyMedia.attach(applicationContext)
        if (Build.VERSION.SDK_INT >= 30) {
            Api30.setup(this)
        } else {
            // The window fits between the system bars by itself, so no padding is needed.
            safeInsets(0, 0, 0, 0, -1)
        }
        if (Build.VERSION.SDK_INT >= 33) Api33.registerBack(this)
        // A fresh start plays the splash; a recreated activity (saved state) and a return from
        // the background (no onCreate) skip it.
        if (fresh) startSplash()
        requestInsets()
        dispatchIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        dispatchIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        stopped = false
        current = this
        requestInsets()
        // Android 12+ starts the animation from the system splash exit callback. Should that
        // callback not arrive, this timer starts it anyway.
        if (Build.VERSION.SDK_INT >= 31 && splashDialog != null) armSplashTimer()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) requestInsets()
    }

    override fun onStop() {
        stopped = true
        // Returning from the background skips the splash: the app is already there.
        skipSplash()
        super.onStop()
    }

    override fun onDestroy() {
        if (Build.VERSION.SDK_INT >= 33) Api33.unregisterBack(this)
        if (Build.VERSION.SDK_INT >= 31) Api31.release(this)
        clearSplash()
        if (current === this) current = null
        super.onDestroy()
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
        try {
            onNativeBack()
        } catch (e: UnsatisfiedLinkError) {
            Log.e(TAG, "onNativeBack is not available in librustify", e)
        }
    }

    /**
     * Shows the splash in its own hardware-accelerated window. The NativeActivity window's
     * surface belongs to the Rust renderer, so views added to the activity window are never
     * drawn; a dialog has a window of its own that sits right above the native window.
     */
    private fun startSplash() {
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
        if (Build.VERSION.SDK_INT >= 33) Api33.registerSplashBack(dialog) { skipSplash() }
        // The system splash has already left (or there is none on Android 8-11): start now.
        if (systemSplashGone || Build.VERSION.SDK_INT < 31) view.start()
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
        cancelSplashTimer()
        splashView?.start()
    }

    private fun armSplashTimer() {
        if (splashTimer != null) return
        val run = Runnable {
            splashTimer = null
            splashView?.start()
        }
        splashTimer = run
        window.decorView.postDelayed(run, SPLASH_START_DELAY_MS)
    }

    private fun cancelSplashTimer() {
        val run = splashTimer ?: return
        splashTimer = null
        window.decorView.removeCallbacks(run)
    }

    /** Runs on the UI thread when the splash animation reaches its black end frame. */
    private fun onSplashAnimationEnd() {
        if (nativeReady) finishSplashNow()
    }

    /** Runs on the UI thread after Rust presented its first frame. */
    private fun onNativeReady() {
        if (splashView?.isFinished != false) finishSplashNow()
    }

    /** Removes the splash when both the animation and the app are done. */
    private fun finishSplashNow() {
        clearSplash()
        if (!stopped) requestNotificationPermission()
    }

    /** Ends the splash at once, for example when the user goes back or leaves the app. */
    private fun skipSplash() {
        val view = splashView
        clearSplash()
        view?.skip()
    }

    private fun clearSplash() {
        cancelSplashTimer()
        splashView = null
        val dialog = splashDialog ?: return
        splashDialog = null
        try {
            dialog.dismiss()
        } catch (_: Exception) {
            // The window is already gone.
        }
    }

    private fun dispatchIntent(intent: Intent?) {
        val uri = intent?.dataString?.takeIf { it.isNotEmpty() } ?: return
        try {
            onNativeUri(uri)
        } catch (e: UnsatisfiedLinkError) {
            Log.e(TAG, "onNativeUri is not available in librustify; the link is ignored", e)
        }
    }

    /** Calls the native inset callback; an older or incomplete library must not crash the UI. */
    private fun safeInsets(left: Int, top: Int, right: Int, bottom: Int, ime: Int) {
        try {
            onNativeInsets(left, top, right, bottom, ime)
        } catch (e: UnsatisfiedLinkError) {
            if (!insetsMissingLogged) {
                insetsMissingLogged = true
                Log.e(TAG, "onNativeInsets is not available in librustify; using the window as it is", e)
            }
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

        init {
            // NativeActivity opens librustify.so with dlopen, which does not add it to ART's
            // per-class-loader library table. Loading it here through System.loadLibrary
            // registers it for this app's class loader, so the native methods declared in
            // RustifyActivity and RustifyNative resolve. The same file is already open, so this
            // is a reference count bump, not a second copy.
            try {
                System.loadLibrary("rustify")
            } catch (e: Throwable) {
                Log.e(TAG, "could not load librustify; native callbacks are unavailable", e)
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
         * The last-resort crash log: every uncaught exception is written to logcat under the
         * tag Rustify and to `files/last-crash.txt` before the system handler runs.
         */
        internal fun installCrashLogger(context: Context) {
            if (crashLoggerInstalled) return
            crashLoggerInstalled = true
            val app = context.applicationContext
            val previous = Thread.getDefaultUncaughtExceptionHandler()
            Thread.setDefaultUncaughtExceptionHandler { thread, error ->
                try {
                    val trace = Log.getStackTraceString(error)
                    Log.e(TAG, "FATAL EXCEPTION on thread ${thread.name}", error)
                    try {
                        val dir = app.filesDir
                        if (dir != null) {
                            val stamp = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date())
                            File(dir, "last-crash.txt").writeText("$stamp thread=${thread.name}\n$trace\n")
                        }
                    } catch (_: Throwable) {
                        // Nothing more can be logged.
                    }
                } catch (_: Throwable) {
                    // The default handler must still run.
                }
                if (previous != null) {
                    previous.uncaughtException(thread, error)
                } else {
                    android.os.Process.killProcess(android.os.Process.myPid())
                }
            }
        }

        /** Shows a short message from native code, such as a startup problem. */
        @JvmStatic
        fun showMessage(message: String) {
            val activity = current ?: return
            activity.runOnUiThread {
                // An error must be visible: never leave the splash covering it.
                activity.clearSplash()
                if (!activity.isFinishing) {
                    Toast.makeText(activity.applicationContext, message, Toast.LENGTH_LONG).show()
                }
            }
        }

        /** Rust calls this after its first frame is on screen. Opens the app once the splash ends. */
        @JvmStatic
        fun notifyReady() {
            nativeReady = true
            val activity = current ?: return
            activity.runOnUiThread { activity.onNativeReady() }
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
                val bars: Insets = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
                )
                val ime: Insets = insets.getInsets(WindowInsets.Type.ime())
                activity.safeInsets(bars.left, bars.top, bars.right, bars.bottom, ime.bottom)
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
