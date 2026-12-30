package io.github.twinighted.rustifymobile

import android.content.Context
import android.os.Build
import android.util.Log
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * The startup breadcrumb trail in `files/last-crash.txt`, also copied to
 * `Android/data/<package>/files/last-crash.txt` so a file manager or a computer can read it.
 *
 * Both sides write the same line form: `+<ms> [K] text` for Kotlin and `+<ms> [R] text`
 * for Rust. The milliseconds count from the start of each side (activity create for Kotlin,
 * entry of the native main for Rust, which happens right after the library loads), so the
 * two trails sit side by side in the order they happened. A crash report is appended after
 * them, so the file shows the last step that was reached even when logcat is not available.
 * Every step also goes to logcat under the tag `Rustify`.
 */
object CrashLog {
    private val lock = Any()
    private var file: File? = null
    private var copy: File? = null
    private var startedAt = 0L

    /** The last step line, shown on the error screen when the app never becomes ready. */
    @Volatile
    var lastStep: String = ""
        private set

    /** Starts a new trail for this start of the activity, with the device and build header. */
    fun begin(context: Context) {
        val dir = try {
            context.applicationContext.filesDir
        } catch (_: Throwable) {
            null
        } ?: return
        val f = File(dir, "last-crash.txt")
        synchronized(lock) {
            file = f
            copy = externalCopy(context)
            startedAt = System.currentTimeMillis()
            lastStep = ""
            val header = buildString {
                append("Rustify Mobile ").append(versionName(context)).append(" startup trail\n")
                append("started: ")
                    .append(SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date(startedAt)))
                    .append('\n')
                append("device: ").append(Build.MANUFACTURER).append(' ').append(Build.MODEL).append('\n')
                append("android: ").append(Build.VERSION.RELEASE)
                    .append(" (API ").append(Build.VERSION.SDK_INT).append(")\n")
                append("build: ").append(Build.DISPLAY).append('\n')
                append("abis: ").append(Build.SUPPORTED_ABIS.joinToString(", ")).append('\n')
                append("--- steps ---\n")
            }
            try {
                f.writeText(header)
            } catch (_: Throwable) {
                // Without a file the steps still go to logcat.
            }
            try {
                copy?.writeText(header)
            } catch (_: Throwable) {
                // The copy is a convenience only.
            }
        }
    }

    /** Uses the existing trail from a service or the crash logger, or opens one without a header. */
    fun attach(context: Context) {
        if (file != null) return
        val dir = try {
            context.applicationContext.filesDir
        } catch (_: Throwable) {
            null
        } ?: return
        synchronized(lock) {
            if (file == null) {
                file = File(dir, "last-crash.txt")
                copy = externalCopy(context)
                if (startedAt == 0L) startedAt = System.currentTimeMillis()
            }
        }
    }

    /** Adds one startup step to the trail and to logcat. */
    fun step(text: String) {
        Log.i(RustifyActivity.TAG, "startup: $text")
        lastStep = text
        synchronized(lock) {
            if (file == null) return
            val rel = (System.currentTimeMillis() - startedAt).coerceAtLeast(0L)
            appendBoth("+${rel}ms [K] $text\n")
        }
    }

    /** Appends a crash report or another multi-line block as it is, and logs it as an error. */
    fun block(text: String) {
        Log.e(RustifyActivity.TAG, text)
        synchronized(lock) {
            if (file == null) return
            appendBoth(text)
        }
    }

    /** The whole report as text, for the Share report button; empty when no trail exists. */
    fun report(): String = synchronized(lock) {
        val f = file
        try {
            if (f != null && f.isFile) return f.readText()
        } catch (_: Throwable) {
            // Try the copy below.
        }
        try {
            val c = copy
            if (c != null && c.isFile) return c.readText()
        } catch (_: Throwable) {
            // Nothing can be read.
        }
        ""
    }

    /** Appends to the internal trail and its external copy; the caller holds [lock]. */
    private fun appendBoth(text: String) {
        try {
            file?.appendText(text)
        } catch (_: Throwable) {
            // Nothing more can be written.
        }
        try {
            copy?.appendText(text)
        } catch (_: Throwable) {
            // The copy is a convenience only.
        }
    }

    /** `Android/data/<package>/files/last-crash.txt`, reachable from a file manager or a computer. */
    private fun externalCopy(context: Context): File? = try {
        context.applicationContext.getExternalFilesDir(null)?.let { File(it, "last-crash.txt") }
    } catch (_: Throwable) {
        null
    }

    private fun versionName(context: Context): String = try {
        val info = context.packageManager.getPackageInfo(context.packageName, 0)
        val code = if (Build.VERSION.SDK_INT >= 28) {
            info.longVersionCode
        } else {
            @Suppress("DEPRECATION")
            info.versionCode.toLong()
        }
        "${info.versionName} ($code)"
    } catch (_: Throwable) {
        "?"
    }
}
