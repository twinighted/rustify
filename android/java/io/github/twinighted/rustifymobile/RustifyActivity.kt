package io.github.twinighted.rustifymobile

import android.Manifest
import android.app.NativeActivity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Insets
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.View
import android.view.Window
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.Toast

/**
 * Hosts the Rustify native window.
 *
 * Kotlin handles what the native side cannot do alone: the real window insets
 * (status bar, cutout, navigation bar, keyboard), the system back gesture,
 * launching intents, the native splash screen, notification permission and
 * shortcuts to the system battery and autostart settings.
 */
class RustifyActivity : NativeActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        uiReady = false
        configureCutout()
        if (Build.VERSION.SDK_INT >= 31) Api31.install(this)
        super.onCreate(savedInstanceState)
        current = this
        appContext = applicationContext
        RustifyMedia.attach(applicationContext)
        if (Build.VERSION.SDK_INT >= 30) {
            Api30.setup(this)
        } else {
            // The window fits between the system bars by itself, so no padding is needed.
            onNativeInsets(0, 0, 0, 0, -1)
        }
        requestInsets()
        dispatchIntent(intent)
    }

    private var askedNotificationPermission = false

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        dispatchIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        current = this
        requestInsets()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) requestInsets()
    }

    override fun onDestroy() {
        if (current === this) current = null
        // Never leak the splash view if the activity goes away while it is held.
        if (Build.VERSION.SDK_INT >= 31) Api31.release()
        super.onDestroy()
    }

    @Deprecated("Native back handling is kept for Android versions without the predictive back dispatcher.")
    override fun onBackPressed() {
        onNativeBack()
    }

    private fun dispatchIntent(intent: Intent?) {
        val uri = intent?.dataString?.takeIf { it.isNotEmpty() } ?: return
        onNativeUri(uri)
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
        private const val NOTIFICATION_PERMISSION_REQUEST = 1001

        @Volatile
        private var current: RustifyActivity? = null

        @Volatile
        private var appContext: Context? = null

        /** Set once the Rust side has a frame on screen, or once an error must be shown. */
        @Volatile
        private var uiReady = false

        /** The splash screen can be dismissed at once; used by the API 31 splash listener. */
        @JvmStatic
        internal fun isUiReady(): Boolean = uiReady

        internal fun applicationContext(): Context? = appContext

        /** Shows a short message from native code, such as a startup problem. */
        @JvmStatic
        fun showMessage(message: String) {
            // An error must be visible: never leave the splash screen covering it.
            dismissSplash()
            val activity = current ?: return
            activity.runOnUiThread {
                if (!activity.isFinishing) {
                    Toast.makeText(activity.applicationContext, message, Toast.LENGTH_LONG).show()
                }
            }
        }

        /** Rust calls this after its first frame is on screen. Cuts the splash off immediately. */
        @JvmStatic
        fun notifyReady() {
            dismissSplash()
            val activity = current ?: return
            activity.runOnUiThread { activity.requestNotificationPermission() }
        }

        @JvmStatic
        internal fun dismissSplash() {
            uiReady = true
            val activity = current ?: return
            activity.runOnUiThread {
                if (Build.VERSION.SDK_INT >= 31) Api31.release()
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
            window.setDecorFitsSystemWindows(false)
            window.statusBarColor = Color.TRANSPARENT
            window.navigationBarColor = Color.TRANSPARENT
            window.isStatusBarContrastEnforced = false
            window.isNavigationBarContrastEnforced = false
            val controller: WindowInsetsController? = window.insetsController
            controller?.setSystemBarsAppearance(
                0,
                WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS,
            )
            window.decorView.setOnApplyWindowInsetsListener { _, insets ->
                val bars: Insets = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
                )
                val ime: Insets = insets.getInsets(WindowInsets.Type.ime())
                activity.onNativeInsets(bars.left, bars.top, bars.right, bars.bottom, ime.bottom)
                insets
            }
        }
    }

    /**
     * Only loaded on Android 12 and newer. The platform splash screen plays the
     * animated vector on pure black; its exit is held until Rust reports the
     * first frame, or released at once when Rust is ready earlier.
     */
    @android.annotation.TargetApi(31)
    private object Api31 {
        private var provider: android.window.SplashScreenView? = null

        fun install(activity: RustifyActivity) {
            val splash = activity.splashScreen ?: return
            splash.setOnExitAnimationListener { viewProvider ->
                if (isUiReady()) {
                    remove(viewProvider)
                } else {
                    provider?.let { remove(it) }
                    provider = viewProvider
                }
            }
        }

        fun release() {
            val held = provider ?: return
            provider = null
            remove(held)
        }

        private fun remove(held: android.window.SplashScreenView) {
            try {
                held.remove()
            } catch (_: Exception) {
                // The activity window is already gone.
            }
        }
    }
}
