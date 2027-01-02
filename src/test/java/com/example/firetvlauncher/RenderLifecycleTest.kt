package com.example.firetvlauncher

import java.nio.ByteBuffer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.assertFalse
import org.junit.Test

class RenderLifecycleTest {
    @Test fun wallpaperCanArriveLateRetryAndUploadAfterContextLoss() {
        val state = WallpaperUpload()
        val pixels = ByteBuffer.allocateDirect(4)
        var attempts = 0
        val upload: (ByteBuffer) -> Boolean = { ++attempts > 1 }
        state.attempt(null, 10, upload) // first frame before the worker has completed
        assertEquals(0, attempts)
        state.attempt(pixels, 20, upload)
        assertEquals(5_020L, state.retryAt)
        state.attempt(pixels, 21, upload)
        assertEquals(1, attempts)
        state.attempt(pixels, 5_020, upload)
        state.attempt(pixels, 5_021, upload)
        assertEquals(2, attempts)
        state.reset()
        state.attempt(pixels, 5_022, upload)
        assertEquals(3, attempts)
    }

    @Test fun aFailedDriverUploadReleasesTheStagedBufferAfterOneRetry() {
        val state = WallpaperUpload()
        val pixels = ByteBuffer.allocateDirect(4)
        assertFalse(state.attempt(pixels, 5) { false })
        assertTrue(state.attempt(pixels, 5_005) { false })
        assertEquals(0L, state.retryAt)
        assertTrue(state.attempt(pixels, 10_000) { error("Upload was not stopped") })
    }
}
