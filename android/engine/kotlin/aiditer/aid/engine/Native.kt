package aiditer.aid.engine

/** engine.cpp */
internal object Native {
    external fun load(fd: Int, words: Int, threads: Int, threadsToRead: Int, repack: Boolean): String
    external fun thinks(): Boolean
    external fun ask(roles: IntArray, texts: Array<ByteArray>, think: Boolean, most: Int, heat: Float, heard: Listener): String
    external fun measure(threads: Int, read: Int, write: Int): FloatArray
    external fun halt()
    external fun close()

    interface Listener { fun heard(thinking: ByteArray, text: ByteArray) }
}
