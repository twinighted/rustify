package io.github.twinighted.rustifymobile

import android.util.Log

/**
 * Native callbacks used by the media notification and lock-screen controls.
 * The Rust side exports these two JNI functions.
 *
 * Actions: 0 play, 1 pause, 2 toggle, 3 next, 4 previous, 5 stop.
 */
object RustifyNative {
    init {
        // The playback service can run in a process where the activity never started; make
        // sure the library is registered for this class loader before a callback is used.
        try {
            System.loadLibrary("rustify")
        } catch (e: Throwable) {
            Log.e(RustifyActivity.TAG, "could not load librustify; media callbacks are unavailable", e)
        }
    }

    @JvmStatic
    external fun onMediaAction(action: Int)

    @JvmStatic
    external fun onMediaSeek(positionMs: Long)

    @Volatile
    private var missingLogged = false

    /** Sends a media action; a missing native symbol must never crash a system callback. */
    fun action(action: Int) = guard("onMediaAction") { onMediaAction(action) }

    /** Sends a seek; a missing native symbol must never crash a system callback. */
    fun seek(positionMs: Long) = guard("onMediaSeek") { onMediaSeek(positionMs) }

    private inline fun guard(name: String, call: () -> Unit) {
        try {
            call()
        } catch (e: UnsatisfiedLinkError) {
            missing(name, e)
        }
    }

    private fun missing(name: String, error: UnsatisfiedLinkError) {
        if (missingLogged) return
        missingLogged = true
        Log.e(RustifyActivity.TAG, "$name is not available in librustify", error)
    }
}
