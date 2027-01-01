package com.example.firetvlauncher

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.text.TextPaint
import android.text.TextUtils
import android.util.Log
import kotlin.math.ceil

// App lists contain only metadata. Artwork is loaded separately for visible apps.
data class AppInfo(val packageName: String, val label: String, val updatedAt: Long)
data class AppArtwork(
    val packageName: String, val rgbaBytes: ByteArray, val width: Int, val height: Int,
    val titleBytes: ByteArray?, val titleWidth: Int, val titleHeight: Int
)

object AppQuery {
    fun getApps(context: Context): List<AppInfo> {
        val pm = context.packageManager
        val seen = linkedSetOf<String>()
        val result = mutableListOf<AppInfo>()
        val categories = listOf(Intent.CATEGORY_LEANBACK_LAUNCHER, Intent.CATEGORY_LAUNCHER)
        for (category in categories) {
            val intent = Intent(Intent.ACTION_MAIN).addCategory(category)
            for (info in pm.queryIntentActivities(intent, 0)) {
                try {
                    val pkg = info.activityInfo.packageName
                    if (pkg == context.packageName || pkg in seen) continue
                    val ai = info.activityInfo.applicationInfo ?: continue
                    if (!ai.enabled) continue
                    val label = info.loadLabel(pm)?.toString() ?: pkg
                    val updatedAt = try { pm.getPackageInfo(pkg, 0).lastUpdateTime } catch (_: Exception) { 0L }
                    result.add(AppInfo(pkg, label, updatedAt))
                    seen.add(pkg)
                } catch (e: RuntimeException) {
                    Log.w("FireTvLauncher", "Skipping an unavailable app", e)
                }
            }
        }
        return result.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.label })
    }

    fun getArtwork(context: Context, packageName: String, label: String, compact: Boolean): AppArtwork? {
        val pm = context.packageManager
        return try {
            val activity = pm.getLeanbackLaunchIntentForPackage(packageName)?.component
            val banner = try {
                if (activity == null) null else pm.getActivityBanner(activity)
            } catch (_: Exception) { null } ?: try {
                pm.getApplicationBanner(packageName)
            } catch (_: Exception) { null }
            val icon = if (banner == null) try {
                if (activity == null) pm.getApplicationIcon(packageName) else pm.getActivityIcon(activity)
            } catch (_: Exception) {
                pm.getApplicationIcon(packageName)
            } else null
            render(packageName, banner ?: icon, banner != null, label, compact)
        } catch (e: Exception) {
            Log.w("FireTvLauncher", "Unable to load artwork for $packageName", e)
            // A load failure may be temporary. A genuinely missing drawable is
            // rendered as a placeholder by render(), but failures are retried.
            null
        }
    }

    private fun rgba(bitmap: Bitmap): ByteArray {
        // Convert in strips so the staging array is at most eight rows.
        val pixels = IntArray(bitmap.width * 8)
        val rgba = ByteArray(bitmap.width * bitmap.height * 4)
        var dst = 0
        for (y in 0 until bitmap.height step 8) {
            val rows = minOf(8, bitmap.height - y)
            bitmap.getPixels(pixels, 0, bitmap.width, 0, y, bitmap.width, rows)
            for (i in 0 until bitmap.width * rows) {
                val color = pixels[i]
                rgba[dst++] = (color shr 16).toByte()
                rgba[dst++] = (color shr 8).toByte()
                rgba[dst++] = color.toByte()
                rgba[dst++] = (color ushr 24).toByte()
            }
        }
        return rgba
    }

    private fun title(label: String): Triple<ByteArray?, Int, Int> {
        val supportedPunctuation = " :.,-/' +()%?#&=\""
        if (label.length <= 35 && label.all {
                it in 'A'..'Z' || it in 'a'..'z' || it in '0'..'9' || it in supportedPunctuation
            }) return Triple(null, 0, 0)
        val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = 40f
            typeface = Typeface.create("sans-serif", Typeface.NORMAL)
        }
        val text = TextUtils.ellipsize(label, paint, 760f, TextUtils.TruncateAt.END).toString()
        val width = (ceil(paint.measureText(text)).toInt() + 8).coerceIn(1, 768)
        val height = 56
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        try {
            val baseline = (height - paint.fontMetrics.ascent - paint.fontMetrics.descent) / 2f
            Canvas(bitmap).drawText(text, 4f, baseline, paint)
            return Triple(rgba(bitmap), width, height)
        } finally {
            bitmap.recycle()
        }
    }

    private fun render(packageName: String, drawable: Drawable?, isBanner: Boolean, label: String, compact: Boolean): AppArtwork {
        val width = if (compact) 192 else 256
        val height = if (compact) 108 else 144
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        try {
            val canvas = Canvas(bitmap)
            canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), Paint().apply { color = Color.rgb(22, 27, 38) })
            if (drawable != null) {
                val sourceWidth = drawable.intrinsicWidth.coerceAtLeast(1)
                val sourceHeight = drawable.intrinsicHeight.coerceAtLeast(1)
                val scale = minOf(width.toFloat() / sourceWidth, height.toFloat() / sourceHeight)
                val drawWidth = if (isBanner) width else (sourceWidth * scale).toInt().coerceAtLeast(1)
                val drawHeight = if (isBanner) height else (sourceHeight * scale).toInt().coerceAtLeast(1)
                val left = (width - drawWidth) / 2
                val top = (height - drawHeight) / 2
                drawable.setBounds(left, top, left + drawWidth, top + drawHeight)
                drawable.draw(canvas)
            }
            val iconPixels = rgba(bitmap)
            val (titlePixels, titleWidth, titleHeight) = title(label)
            return AppArtwork(packageName, iconPixels, width, height, titlePixels, titleWidth, titleHeight)
        } finally {
            bitmap.recycle()
        }
    }
}
