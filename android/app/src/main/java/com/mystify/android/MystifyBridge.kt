package com.mystify.android

object MystifyBridge {
    init {
        System.loadLibrary("mystify_android")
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
