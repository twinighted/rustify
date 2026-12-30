package io.github.twinighted.rustifymobile

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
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
    private val MAIN = Handler(Looper.getMainLooper())

    @Volatile
    private var activity: RustifyActivity? = null

    fun attach(a: RustifyActivity) {
        activity = a
    }

    fun detach(a: RustifyActivity) {
        if (activity === a) activity = null
    }

    /** Java-side crumbs go to the same log as the native ones. */
    @JvmStatic
    fun crumb(text: String) {
        try {
            val a = activity ?: return
            val f = File(a.filesDir, "last-crash.txt")
            if (f.length() > 96 * 1024) return
            val line = "[J ${SystemClock.elapsedRealtime()}] $text\n"
            FileOutputStream(f, true).use { out ->
                out.write(line.toByteArray(StandardCharsets.UTF_8))
            }
        } catch (_: Throwable) {
        }
    }

    private fun reportText(): String {
        val a = activity ?: return "No report is available."
        return try {
            val f = File(a.filesDir, "last-crash.txt")
            if (!f.exists()) return "No startup log was written yet."
            val buf = f.readBytes()
            val start = maxOf(0, buf.size - 48 * 1024)
            String(buf, start, buf.size - start, StandardCharsets.UTF_8).trim()
        } catch (t: Throwable) {
            "The log could not be read: $t"
        }
    }

    @JvmStatic
    fun showFatal(message: String) {
        val a = activity
        if (a == null) {
            Log.e(TAG, message)
            return
        }
        MAIN.post {
            try {
                AlertDialog.Builder(a)
                    .setTitle("Rustify couldn't start")
                    .setMessage(message)
                    .setCancelable(false)
                    .setPositiveButton("Share report") { _, _ -> shareReport() }
                    .setNegativeButton("Close") { _, _ -> a.finish() }
                    .show()
            } catch (t: Throwable) {
                Log.e(TAG, "fatal dialog", t)
            }
        }
    }

    /** Called by Rust when startup or the event loop failed. */
    @JvmStatic
    fun showError(message: String) {
        showFatal(message)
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
                    .setCancelable(true)
                    .setPositiveButton("Share report") { _, _ -> shareReport() }
                    .setNegativeButton("Wait") { _, _ -> }
                    .show()
            } catch (t: Throwable) {
                Log.e(TAG, "hang dialog", t)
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

    @JvmStatic
    fun mediaUpdate(
        playing: Boolean,
        title: String,
        artist: String,
        artUrl: String,
        durationMs: Long,
        positionMs: Long
    ) {
        val a = activity ?: return
        try {
            PlaybackService.update(
                a.applicationContext, playing, title, artist, artUrl, durationMs, positionMs
            )
        } catch (t: Throwable) {
            Log.w(TAG, "mediaUpdate", t)
        }
    }

    @JvmStatic
    fun mediaStop() {
        val a = activity ?: return
        try {
            PlaybackService.stop(a.applicationContext)
        } catch (t: Throwable) {
            Log.w(TAG, "mediaStop", t)
        }
    }
}
