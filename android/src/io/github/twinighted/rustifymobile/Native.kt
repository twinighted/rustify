package io.github.twinighted.rustifymobile

/**
 * The native library. Loading it here, in a class with no Android framework
 * dependencies, means the library is always ready before the activity or the
 * playback service calls into it.
 */
internal object Native {
    init {
        System.loadLibrary("rustify")
    }

    /** Forces this class (and the library load) without calling anything native. */
    fun load() {}

    // Implemented by rust-glass.
    external fun insets(left: Int, top: Int, right: Int, bottom: Int)

    external fun foreground(visible: Boolean)

    external fun back()

    external fun uri(uri: String)

    external fun hostAgeMs(): Long

    /** The soft keyboard committed text, deleted characters, or pressed Enter. */
    external fun imeVisible(visible: Boolean)

    external fun imeText(text: String)

    external fun imeDelete(count: Int)

    external fun imeEnter()

    /** The activity is being destroyed for good: end the event loop and close. */
    external fun destroyed()

    // Implemented by rustify.
    external fun mediaAction(action: String)

    external fun mediaSeek(positionMs: Long)
}
