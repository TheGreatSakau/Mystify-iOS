package com.mystify.android

object MystifyBridge {
    @Volatile
    var loadError: String? = null
        private set

    @Volatile
    private var loaded: Boolean = false

    fun ensureLoaded(): Boolean {
        if (loaded) return true
        return try {
            System.loadLibrary("mystify_android")
            loaded = true
            loadError = null
            true
        } catch (t: Throwable) {
            loadError = t.message ?: t.toString()
            false
        }
    }

    external fun nativeInit(dataDir: String): Boolean
    external fun nativeStartLogin(): String
    external fun nativePollLogin(deviceCode: String): String
    external fun nativeLogout()
    external fun nativeSearch(query: String): String
    external fun nativePlayTrackJson(trackJson: String): Boolean
    external fun nativeTogglePause()
    external fun nativeNext()
    external fun nativePrevious()
    external fun nativeSeekMs(ms: Long)
    external fun nativeSetVolume(vol: Float)
    external fun nativePlayerState(): String
}
