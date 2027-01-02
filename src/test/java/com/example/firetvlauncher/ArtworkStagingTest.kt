package com.example.firetvlauncher

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ArtworkStagingTest {
    @Test fun compactModeRetainsArtworkResolutionAndOnlyReservesItsOwnPixels() {
        val compact = ArtworkStaging(compact = true)
        val standard = ArtworkStaging(compact = false)

        assertEquals(192 to 108, compact.width to compact.height)
        assertEquals(256 to 144, standard.width to standard.height)
        for (staging in listOf(compact, standard)) {
            assertTrue(staging.icon.isDirect)
            assertEquals(staging.width * staging.height * 4, staging.icon.capacity())
        }
    }
}
