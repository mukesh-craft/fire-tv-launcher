package com.example.firetvlauncher

import android.graphics.Rect
import kotlin.math.roundToInt

internal object ArtworkGeometry {
    data class Fit(val left: Int, val top: Int, val width: Int, val height: Int)

    fun bounds(sourceWidth: Int, sourceHeight: Int, width: Int, height: Int, crop: Boolean): Rect {
        val fit = fit(sourceWidth, sourceHeight, width, height, crop)
        return Rect(fit.left, fit.top, fit.left + fit.width, fit.top + fit.height)
    }

    fun fit(sourceWidth: Int, sourceHeight: Int, width: Int, height: Int, crop: Boolean): Fit {
        val sx = width.toDouble() / sourceWidth
        val sy = height.toDouble() / sourceHeight
        val scale = if (crop) maxOf(sx, sy) else minOf(sx, sy)
        val w = (sourceWidth * scale).roundToInt().coerceAtLeast(1)
        val h = (sourceHeight * scale).roundToInt().coerceAtLeast(1)
        val left = (width - w) / 2
        val top = (height - h) / 2
        return Fit(left, top, w, h)
    }
}
