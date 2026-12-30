package io.github.twinighted.rustifymobile

/**
 * Native callbacks used by the media notification and lock-screen controls.
 * The Rust side exports these two JNI functions.
 *
 * Actions: 0 play, 1 pause, 2 toggle, 3 next, 4 previous, 5 stop.
 */
object RustifyNative {
    @JvmStatic
    external fun onMediaAction(action: Int)

    @JvmStatic
    external fun onMediaSeek(positionMs: Long)
}
