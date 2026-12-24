package com.streamplay.app.stream

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import java.io.IOException

/**
 * Media3 [DataSource] backed by a shared [DownloadEndpointSession] so ExoPlayer & NextLib
 * stream directly from any HTTP/HTTPS download endpoint without downloading the file first.
 */
@UnstableApi
class DownloadEndpointDataSource(
    private val session: DownloadEndpointSession
) : BaseDataSource(/* isNetwork = */ true) {

    private var currentUri: Uri? = null
    private var readPosition: Long = 0L
    private var bytesRemaining: Long = C.LENGTH_UNSET.toLong()
    private var opened: Boolean = false

    @Throws(IOException::class)
    override fun open(dataSpec: DataSpec): Long {
        transferInitializing(dataSpec)
        currentUri = dataSpec.uri
        session.ensureInitialized()

        readPosition = dataSpec.position
        val total = session.totalLength
        bytesRemaining = when {
            dataSpec.length != C.LENGTH_UNSET.toLong() -> dataSpec.length
            total > 0L -> maxOf(0L, total - readPosition)
            else -> C.LENGTH_UNSET.toLong()
        }

        opened = true
        transferStarted(dataSpec)
        return bytesRemaining
    }

    @Throws(IOException::class)
    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (bytesRemaining == 0L) return C.RESULT_END_OF_INPUT

        val toRead = if (bytesRemaining == C.LENGTH_UNSET.toLong()) {
            length
        } else {
            minOf(length.toLong(), bytesRemaining).toInt()
        }

        val read = session.readAt(readPosition, buffer, offset, toRead)
        if (read <= 0) return C.RESULT_END_OF_INPUT

        readPosition += read
        if (bytesRemaining != C.LENGTH_UNSET.toLong()) {
            bytesRemaining -= read
        }
        bytesTransferred(read)
        return read
    }

    override fun getUri(): Uri? = currentUri ?: Uri.parse(session.resolvedUrl)

    override fun close() {
        currentUri = null
        if (opened) {
            opened = false
            transferEnded()
        }
    }

    class Factory(
        private val session: DownloadEndpointSession
    ) : DataSource.Factory {
        override fun createDataSource(): DataSource = DownloadEndpointDataSource(session)
    }
}
