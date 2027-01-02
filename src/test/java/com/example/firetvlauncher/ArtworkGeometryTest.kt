package com.example.firetvlauncher

import org.junit.Assert.assertEquals
import org.junit.Test

class ArtworkGeometryTest {
    @Test fun cropFillsCanvasAndContainKeepsTheWholeSource() {
        val cases = listOf(
            400 to 300,
            320 to 320,
            300 to 600,
            1920 to 360,
        )
        val cropped = listOf(ArtworkGeometry.Fit(0, -90, 960, 720),
            ArtworkGeometry.Fit(0, -210, 960, 960), ArtworkGeometry.Fit(0, -690, 960, 1920),
            ArtworkGeometry.Fit(-960, 0, 2880, 540))
        val contained = listOf(ArtworkGeometry.Fit(120, 0, 720, 540),
            ArtworkGeometry.Fit(210, 0, 540, 540), ArtworkGeometry.Fit(345, 0, 270, 540),
            ArtworkGeometry.Fit(0, 180, 960, 180))
        cases.forEachIndexed { index, (width, height) ->
            assertEquals(cropped[index], ArtworkGeometry.fit(width, height, 960, 540, crop = true))
            assertEquals(contained[index], ArtworkGeometry.fit(width, height, 960, 540, crop = false))
        }
    }
}
