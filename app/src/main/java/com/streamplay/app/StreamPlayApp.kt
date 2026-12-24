package com.streamplay.app

import android.app.Application
import com.streamplay.app.stream.DownloadEndpointSession
import java.io.File

class StreamPlayApp : Application() {
    override fun onCreate() {
        super.onCreate()
        // Always purge ephemeral stream buffer files on startup so storage stays clean
        DownloadEndpointSession.purgeStaleCacheFiles(File(cacheDir, "stream_cache"))
    }
}
