package com.example.firetvlauncher

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import android.util.Log
import kotlin.math.ceil
import java.nio.ByteBuffer

// App lists contain only metadata. Artwork is loaded separately for visible apps.
data class AppInfo(
    val packageName: String, val label: String, val updatedAt: Long,
    val activityName: String? = null, val leanback: Boolean = false
)
data class AppArtwork(
    val rgba: ByteBuffer, val width: Int, val height: Int,
    val title: ByteBuffer?, val titleWidth: Int, val titleHeight: Int
)

// One staging pair for the dedicated worker. The GL thread finishes
// reading it before it permits the next artwork request.
internal class ArtworkStaging(compact: Boolean) {
    val width = if (compact) 192 else 256
    val height = if (compact) 108 else 144
    val icon: ByteBuffer = ByteBuffer.allocateDirect(width * height * 4)
    val title: ByteBuffer = ByteBuffer.allocateDirect(336 * 56)
    val strip = IntArray(400 * 8)
}

object AppQuery {
    // 96 advances followed by a 16 x 6 grid of 32px alpha cells.
    // Shape once on the existing worker; reuse the buffer across EGL resets.
    internal fun uiFont(): ByteBuffer {
        val bitmap = Bitmap.createBitmap(512, 192, Bitmap.Config.ALPHA_8)
        try {
            val pixels = ByteBuffer.allocateDirect(96 + bitmap.byteCount)
            val canvas = Canvas(bitmap)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = Color.WHITE
                typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
                textSize = 26f
            }
            for (i in 0 until 96) {
                val glyph = (32 + i).toChar().toString()
                pixels.put(ceil(paint.measureText(glyph)).toInt().coerceIn(1, 30).toByte())
                canvas.drawText(glyph, (i % 16) * 32f + 2f, (i / 16) * 32f + 24f, paint)
            }
            bitmap.copyPixelsToBuffer(pixels)
            pixels.flip()
            return pixels
        } finally {
            bitmap.recycle()
        }
    }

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
                    if (!AppLibrary.validPackage(pkg) || pkg == context.packageName || pkg in seen || !info.activityInfo.enabled || !info.activityInfo.exported) continue
                    val ai = info.activityInfo.applicationInfo ?: continue
                    if (!ai.enabled) continue
                    val label = info.loadLabel(pm)?.toString() ?: pkg
                    val updatedAt = try { pm.getPackageInfo(pkg, 0).lastUpdateTime } catch (_: Exception) { 0L }
                    result.add(AppInfo(pkg, label, updatedAt, info.activityInfo.name, category == Intent.CATEGORY_LEANBACK_LAUNCHER))
                    seen.add(pkg)
                } catch (e: RuntimeException) {
                    Log.w("FireTvLauncher", "Skipping an unavailable app", e)
                }
            }
        }
        return result.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.label })
    }

    internal fun getArtwork(context: Context, app: AppInfo, staging: ArtworkStaging): AppArtwork? {
        val packageName = app.packageName
        val label = app.label
        val pm = context.packageManager
        return try {
            CustomArtwork.read(context, packageName)?.let { custom ->
                try {
                    return render(android.graphics.drawable.BitmapDrawable(context.resources, custom), true, label, staging)
                } finally {
                    custom.recycle()
                }
            }
            val activity = app.activityName?.takeIf { app.leanback }?.let {
                android.content.ComponentName(packageName, it)
            }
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
            render(banner ?: icon, banner != null, label, staging)
        } catch (e: Exception) {
            Log.w("FireTvLauncher", "Unable to load artwork for $packageName", e)
            // A load failure may be temporary. A genuinely missing drawable is
            // rendered as a placeholder by render(), but failures are retried.
            null
        }
    }

    internal fun rgba(bitmap: Bitmap, pixels: IntArray, destination: ByteBuffer) {
        destination.clear()
        for (y in 0 until bitmap.height step 8) {
            val rows = minOf(8, bitmap.height - y)
            bitmap.getPixels(pixels, 0, bitmap.width, 0, y, bitmap.width, rows)
            // Android getPixels returns ARGB. Direct buffers are big endian.
            for (i in 0 until bitmap.width * rows) destination.putInt(Integer.rotateLeft(pixels[i], 8))
        }
        destination.flip()
    }

    @Suppress("DEPRECATION") // StaticLayout.Builder requires API 23; Fire OS 5 is API 22.
    private fun title(label: String, staging: ArtworkStaging): Triple<ByteBuffer?, Int, Int> {
        val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = 44f
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        }
        val text = TextUtils.ellipsize(label, paint, 328f, TextUtils.TruncateAt.END).toString()
        val width = (ceil(paint.measureText(text)).toInt() + 8).coerceIn(8, 336)
        val height = 56
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        try {
            val baseline = (height - paint.fontMetrics.ascent - paint.fontMetrics.descent) / 2f
            // Android lays out the complete line, including mixed direction runs.
            val layout = StaticLayout(text, paint, (width - 8).coerceAtLeast(1), Layout.Alignment.ALIGN_NORMAL, 1f, 0f, false)
            Canvas(bitmap).apply {
                translate(4f, baseline - layout.getLineBaseline(0))
                layout.draw(this)
            }
            staging.title.clear()
            for (y in 0 until height step 8) {
                bitmap.getPixels(staging.strip, 0, width, 0, y, width, 8)
                for (i in 0 until width * 8) staging.title.put((staging.strip[i] ushr 24).toByte())
            }
            staging.title.flip()
            return Triple(staging.title.slice(), width, height)
        } finally {
            bitmap.recycle()
        }
    }

    private fun render(drawable: Drawable?, isBanner: Boolean, label: String, staging: ArtworkStaging): AppArtwork {
        val width = staging.width
        val height = staging.height
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        try {
            val canvas = Canvas(bitmap)
            canvas.drawColor(Color.rgb(22, 27, 38))
            if (drawable != null) {
                val sourceWidth = drawable.intrinsicWidth.coerceAtLeast(1)
                val sourceHeight = drawable.intrinsicHeight.coerceAtLeast(1)
                drawable.setBounds(ArtworkGeometry.bounds(sourceWidth, sourceHeight, width, height, crop = isBanner))
                drawable.draw(canvas)
            }
            rgba(bitmap, staging.strip, staging.icon)
        } finally {
            bitmap.recycle()
        }
        // Only the pixels in the staging buffer are needed to upload the icon.
        // Release its temporary bitmap before allocating the title bitmap.
        val (title, titleWidth, titleHeight) = title(label, staging)
        return AppArtwork(staging.icon.slice(), width, height, title, titleWidth, titleHeight)
    }
}
