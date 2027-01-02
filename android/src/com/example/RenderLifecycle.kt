package com.example.firetvlauncher

import java.nio.ByteBuffer

/** GL-thread state; decoded pixels may arrive after any frame. */
internal class WallpaperUpload {
    var retryAt = 0L
        private set
    private var uploaded = false
    private var failures = 0

    fun reset() {
        uploaded = false
        retryAt = 0L
        failures = 0
    }

    /** True when the caller can release the upload buffer. Retry once after a driver failure. */
    inline fun attempt(pixels: ByteBuffer?, now: Long, upload: (ByteBuffer) -> Boolean): Boolean {
        if (uploaded || failures >= 2) return true
        if (pixels == null || now < retryAt) return false
        uploaded = upload(pixels)
        if (!uploaded) failures++
        retryAt = if (uploaded || failures >= 2) 0L else now + 5_000L
        return uploaded || failures >= 2
    }
}

