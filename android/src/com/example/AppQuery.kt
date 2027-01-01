package com.example.firetvlauncher

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.Drawable

class AppInfo(
    val packageName: String,
    val label: String,
    val rgbaBytes: ByteArray,
    val width: Int,
    val height: Int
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
                val pkg = info.activityInfo.packageName
                if (pkg == context.packageName) continue
                if (!seen.add(pkg)) continue
                val ai = info.activityInfo.applicationInfo ?: continue
                if (!ai.enabled) continue
                val label = info.loadLabel(pm)?.toString() ?: pkg
                val banner = try { pm.getApplicationBanner(ai) } catch (e: Exception) { null }
                val icon = try { info.loadIcon(pm) } catch (e: Exception) { null }
                val (rgba, w, h) = render(icon, banner)
                result.add(AppInfo(pkg, label, rgba, w, h))
            }
        }
        return result.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.label })
    }

    private fun drawableBitmap(drawable: Drawable?): Bitmap? {
        if (drawable == null || drawable.intrinsicWidth <= 0 || drawable.intrinsicHeight <= 0) return null
        val bitmap = Bitmap.createBitmap(drawable.intrinsicWidth, drawable.intrinsicHeight, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        drawable.setBounds(0, 0, bitmap.width, bitmap.height)
        drawable.draw(canvas)
        return bitmap
    }

    private fun render(icon: Drawable?, banner: Drawable?): Triple<ByteArray, Int, Int> {
        val width = 256
        val height = 144
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val paint = Paint().apply { color = Color.parseColor("#161B26") }
        canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), paint)
        val source = drawableBitmap(banner ?: icon)
        if (source != null) {
            if (banner != null) {
                val scaled = Bitmap.createScaledBitmap(source, width, height, true)
                canvas.drawBitmap(scaled, 0f, 0f, null)
                if (scaled !== source) scaled.recycle()
            } else {
                val scale = minOf(width.toFloat() / source.width, height.toFloat() / source.height)
                val w = (source.width * scale).toInt().coerceAtLeast(1)
                val h = (source.height * scale).toInt().coerceAtLeast(1)
                val scaled = Bitmap.createScaledBitmap(source, w, h, true)
                canvas.drawBitmap(scaled, ((width - w) / 2).toFloat(), ((height - h) / 2).toFloat(), null)
                if (scaled !== source) scaled.recycle()
            }
            source.recycle()
        }
        // getPixels supplies color integers in a documented ARGB representation.
        // Convert explicitly so the OpenGL texture always receives RGBA bytes.
        val pixels = IntArray(width * height)
        bitmap.getPixels(pixels, 0, width, 0, 0, width, height)
        val rgba = ByteArray(pixels.size * 4)
        for (i in pixels.indices) {
            val color = pixels[i]
            rgba[i * 4] = (color shr 16).toByte()
            rgba[i * 4 + 1] = (color shr 8).toByte()
            rgba[i * 4 + 2] = color.toByte()
            rgba[i * 4 + 3] = (color ushr 24).toByte()
        }
        bitmap.recycle()
        return Triple(rgba, width, height)
    }
}
