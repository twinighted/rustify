package io.github.twinighted.rustifymobile

import android.app.Activity
import android.app.AlertDialog
import android.app.Dialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import android.view.KeyEvent
import android.view.ViewGroup
import android.view.Window
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.io.FileOutputStream
import java.nio.charset.StandardCharsets

/**
 * Small, static bridge called from Rust over JNI. Everything that touches the
 * UI is posted to the main thread and guarded, so a failure here can never take
 * the native thread down. Methods called from Rust carry @JvmStatic so the
 * class exposes them as real static methods.
 */
internal object Shell {
    private const val TAG = "Rustify"
    private const val LOG_CAP = 512 * 1024
    private val MAIN = Handler(Looper.getMainLooper())

    @Volatile
    private var activity: RustifyActivity? = null

    /** The application context outlives the activity, so the playback service
     *  can still be stopped and the crash log still written after onDestroy. */
    @Volatile
    private var appContext: Context? = null

    @Volatile
    private var rotated = false

    fun attach(a: RustifyActivity) {
        activity = a
        try {
            appContext = a.applicationContext
        } catch (_: Throwable) {
        }
        if (!rotated) {
            rotated = true
            rotateLogs(a)
        }
    }

    fun detach(a: RustifyActivity) {
        if (activity === a) activity = null
    }

    /** `Android/data/io.github.twinighted.rustifymobile/files`, readable without root. */
    private fun externalDir(context: Context): File? = try {
        context.getExternalFilesDir(null)
    } catch (_: Throwable) {
        null
    }

    /** Keeps the previous launch's log as `last-crash.old.txt`, in both copies. */
    private fun rotateLogs(context: Context) {
        val dirs = listOfNotNull(
            try { context.filesDir } catch (_: Throwable) { null },
            externalDir(context)
        )
        for (dir in dirs) {
            try {
                val log = File(dir, "last-crash.txt")
                if (log.exists()) {
                    val old = File(dir, "last-crash.old.txt")
                    old.delete()
                    log.renameTo(old)
                }
            } catch (_: Throwable) {
            }
        }
    }

    private fun appendLog(f: File, line: String) {
        try {
            if (f.length() > LOG_CAP) return
            FileOutputStream(f, true).use { out ->
                out.write(line.toByteArray(StandardCharsets.UTF_8))
            }
        } catch (_: Throwable) {
        }
    }

    /** Java-side crumbs go to the same log as the native ones, and both get a
     *  copy in the app's shared Android/data folder. */
    @JvmStatic
    fun crumb(text: String) {
        try {
            val ctx = appContext ?: return
            val line = "[J ${SystemClock.elapsedRealtime()}] $text\n"
            appendLog(File(ctx.filesDir, "last-crash.txt"), line)
            externalDir(ctx)?.let { appendLog(File(it, "last-crash.txt"), line) }
        } catch (_: Throwable) {
        }
    }

    private fun reportText(): String {
        val ctx = appContext ?: return "No report is available."
        val files = listOfNotNull(
            try { File(ctx.filesDir, "last-crash.txt") } catch (_: Throwable) { null },
            externalDir(ctx)?.let { File(it, "last-crash.txt") }
        )
        for (f in files) {
            try {
                if (!f.exists()) continue
                val buf = f.readBytes()
                if (buf.isEmpty()) continue
                val start = maxOf(0, buf.size - 48 * 1024)
                return String(buf, start, buf.size - start, StandardCharsets.UTF_8).trim()
            } catch (_: Throwable) {
            }
        }
        return "No startup log was written yet."
    }

    /**
     * Full-screen English error screen with the reason and a Share report
     * button. It stays up until the user presses Close (which also releases
     * the native thread waiting on it).
     */
    private fun errorScreen(title: String, message: String) {
        val a = activity
        if (a == null) {
            Log.e(TAG, "$title: $message")
            return
        }
        MAIN.post {
            try {
                val d = Dialog(a)
                d.requestWindowFeature(Window.FEATURE_NO_TITLE)
                val gap = (24 * a.resources.displayMetrics.density).toInt()
                val root = LinearLayout(a)
                root.orientation = LinearLayout.VERTICAL
                root.setBackgroundColor(Color.BLACK)
                root.setPadding(gap, gap * 2, gap, gap)
                val heading = TextView(a)
                heading.text = title
                heading.textSize = 26f
                heading.setTextColor(Color.WHITE)
                heading.setTypeface(null, Typeface.BOLD)
                heading.setPadding(0, 0, 0, gap)
                val body = TextView(a)
                body.text = message
                body.textSize = 16f
                body.setTextColor(0xFFD8D8D8.toInt())
                body.setTextIsSelectable(true)
                body.setLineSpacing(0f, 1.2f)
                body.setPadding(0, 0, 0, gap)
                val scroll = ScrollView(a)
                scroll.addView(
                    body,
                    ViewGroup.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
                    )
                )
                root.addView(heading)
                root.addView(
                    scroll,
                    LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
                )
                val share = Button(a)
                share.text = "Share report"
                share.setOnClickListener {
                    try {
                        shareReport()
                    } catch (_: Throwable) {
                    }
                }
                root.addView(share)
                val close = Button(a)
                close.text = "Close"
                close.setOnClickListener {
                    try {
                        Native.destroyed()
                    } catch (_: Throwable) {
                    }
                    try {
                        d.dismiss()
                    } catch (_: Throwable) {
                    }
                    try {
                        a.finish()
                    } catch (_: Throwable) {
                    }
                }
                root.addView(close)
                d.setContentView(root)
                d.setCancelable(false)
                // Back must not dismiss the only explanation of the failure.
                d.setOnKeyListener { _, keyCode, event ->
                    keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP
                }
                val w = d.window
                if (w != null) {
                    w.setBackgroundDrawable(ColorDrawable(Color.BLACK))
                    w.setLayout(
                        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT
                    )
                    w.addFlags(WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN)
                    if (Build.VERSION.SDK_INT >= 28) {
                        val attrs = w.attributes
                        attrs.layoutInDisplayCutoutMode =
                            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                        w.attributes = attrs
                    }
                }
                d.show()
            } catch (t: Throwable) {
                Log.e(TAG, "error screen: $t")
                try {
                    a.finish()
                } catch (_: Throwable) {
                }
            }
        }
    }

    @JvmStatic
    fun showFatal(message: String) {
        errorScreen("Rustify couldn't start", message)
    }

    /** Called by Rust when startup or the event loop failed. */
    @JvmStatic
    fun showError(message: String) {
        errorScreen("Rustify stopped", message)
    }

    @JvmStatic
    fun showHang(message: String) {
        val a = activity
        if (a == null) {
            Log.e(TAG, message)
            return
        }
        MAIN.post {
            try {
                AlertDialog.Builder(a)
                    .setTitle("Rustify stopped responding")
                    .setMessage(message)
                    .setCancelable(false)
                    .setPositiveButton("Share report") { _, _ -> shareReport() }
                    .setNegativeButton("Wait") { _, _ -> }
                    .setNeutralButton("Close app") { _, _ ->
                        try {
                            Native.destroyed()
                        } catch (_: Throwable) {
                        }
                        try {
                            a.finish()
                        } catch (_: Throwable) {
                        }
                    }
                    .setOnDismissListener { a.clearHang() }
                    .show()
            } catch (t: Throwable) {
                Log.e(TAG, "hang dialog", t)
                a.clearHang()
            }
        }
    }

    @JvmStatic
    fun shareReport() {
        val a = activity ?: return
        MAIN.post {
            try {
                val send = Intent(Intent.ACTION_SEND)
                send.type = "text/plain"
                send.putExtra(Intent.EXTRA_SUBJECT, "Rustify Mobile report")
                send.putExtra(
                    Intent.EXTRA_TEXT,
                    "Rustify Mobile ${versionName(a)}\n" +
                        "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}\n\n" +
                        reportText()
                )
                val chooser = Intent.createChooser(send, "Share report")
                chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                a.startActivity(chooser)
            } catch (_: Throwable) {
                toast("No app to share the report with")
            }
        }
    }

    private fun versionName(a: Activity): String {
        return try {
            a.packageManager.getPackageInfo(a.packageName, 0).versionName ?: ""
        } catch (_: Throwable) {
            ""
        }
    }

    @JvmStatic
    fun toast(text: String) {
        val a = activity ?: return
        MAIN.post {
            try {
                Toast.makeText(a, text, Toast.LENGTH_SHORT).show()
            } catch (_: Throwable) {
            }
        }
    }

    @JvmStatic
    fun openUrl(url: String) {
        val a = activity ?: return
        MAIN.post {
            try {
                val i = Intent(Intent.ACTION_VIEW, Uri.parse(url))
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                a.startActivity(i)
            } catch (_: Throwable) {
                toast("No browser is available")
            }
        }
    }

    @JvmStatic
    fun copyText(text: String) {
        val a = activity ?: return
        MAIN.post {
            try {
                val cm = a.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newPlainText("Rustify", text))
            } catch (_: Throwable) {
            }
        }
    }

    @JvmStatic
    fun pasteText(): String? {
        val a = activity ?: return null
        return try {
            val cm = a.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
            if (!cm.hasPrimaryClip()) return null
            val clip: ClipData = cm.primaryClip ?: return null
            if (clip.itemCount == 0) return null
            val text: CharSequence = clip.getItemAt(0).coerceToText(a) ?: return null
            text.toString()
        } catch (_: Throwable) {
            null
        }
    }

    @JvmStatic
    fun moveToBack() {
        val a = activity ?: return
        MAIN.post {
            try {
                a.moveTaskToBack(true)
            } catch (_: Throwable) {
            }
        }
    }

    /** The phone's model, shown under the player's controls. */
    @JvmStatic
    fun deviceName(): String {
        val maker = Build.MANUFACTURER?.trim() ?: ""
        val model = Build.MODEL?.trim() ?: ""
        if (model.isEmpty()) return "This phone"
        if (maker.isNotEmpty() && !model.lowercase().startsWith(maker.lowercase())) {
            return "$maker $model"
        }
        return model
    }

    @JvmStatic
    fun openAppSettings() {
        val a = activity ?: return
        MAIN.post {
            try {
                val i = Intent(
                    Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.fromParts("package", a.packageName, null)
                )
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                a.startActivity(i)
            } catch (_: Throwable) {
                toast("Could not open the app settings")
            }
        }
    }

    @JvmStatic
    fun requestNotifications() {
        val a = activity ?: return
        if (Build.VERSION.SDK_INT < 33) return
        MAIN.post {
            try {
                if (a.checkSelfPermission("android.permission.POST_NOTIFICATIONS") !=
                    PackageManager.PERMISSION_GRANTED
                ) {
                    a.requestPermissions(arrayOf("android.permission.POST_NOTIFICATIONS"), 41)
                }
            } catch (_: Throwable) {
            }
        }
    }

    /** Returns true when the playback service accepted the update. */
    @JvmStatic
    fun mediaUpdate(
        playing: Boolean,
        title: String,
        artist: String,
        artUrl: String,
        durationMs: Long,
        positionMs: Long
    ): Boolean {
        val ctx = appContext ?: activity?.applicationContext ?: return false
        return try {
            PlaybackService.update(
                ctx, playing, title, artist, artUrl, durationMs, positionMs
            )
        } catch (t: Throwable) {
            Log.w(TAG, "mediaUpdate", t)
            false
        }
    }

    @JvmStatic
    fun mediaStop() {
        val ctx = appContext ?: activity?.applicationContext ?: return
        try {
            PlaybackService.stop(ctx)
        } catch (t: Throwable) {
            Log.w(TAG, "mediaStop", t)
        }
    }
}
