package com.example.firetvlauncher

import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.graphics.Bitmap
import android.graphics.Bitmap.Config
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.drawable.Drawable
import android.util.DisplayMetrics
import java.nio.ByteBuffer
import java.nio.ByteOrder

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
        val intents = listOf(
            Intent(Intent.ACTION_LEANBACK_LAUNCHER),
            Intent(Intent.ACTION_MAIN).apply { addCategory(Intent.CATEGORY_LAUNCHER) }
        )
        val packageNames = mutableSetOf<String>()
        for (intent in intents) {
            for (pkg in pm.getInstalledPackages(intent, null)) {
                packageNames.add(pkg.packageName)
            }
        }
        return packageNames.mapNotNull { pkgName ->
            val pkgInfo = pm.getPackageInfo(pkgName, 0)
            val ai = pkgInfo.applicationInfo ?: return@mapNotNull null
            if (!ai.enabled) return@mapNotNull null
            val hasLauncher = ai.activities?.any { it.action != null } ?: false
            if (!hasLauncher) return@mapNotNull null
            val banner = loadDrawableBitmap(ai.bannerResourceId)
            val icon = loadDrawableBitmap(ai.iconResourceId)
            val (rgba, w, h) = renderToTexture(icon, banner, 256, 144)
            AppInfo(pkgInfo.packageName, ai.name ?: pkgInfo.packageName, rgba, w, h)
        }.distinctBy { it.packageName }
    }

    private fun loadDrawableBitmap(resId: Int): Bitmap? {
        if (resId == 0) return null
        return try {
            val drawable = android.content.res.Resources.getSystem().getDrawable(resId)
            val bitmap = Bitmap.createBitmap(drawable.intrinsicWidth, drawable.intrinsicHeight, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            canvas.drawDrawable(drawable, 0, 0)
            bitmap
        } catch (e: Exception) {
            null
        }
    }

    private fun renderToTexture(icon: Bitmap?, banner: Bitmap?, width: Int, height: Int): (ByteArray, Int, Int) {
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        // Dark slate background
        val paint = Paint().apply { color = Color.parseColor("#161B26") }
        canvas.drawRect(0, 0, width, height, paint)
        if (banner != null) {
            val scaled = Bitmap.createScaledBitmap(banner, width, height, true, true)
            canvas.drawBitmap(scaled, 0, 0, null)
        } else if (icon != null) {
            val s = minOf(width / icon.width, height / icon.height)
            val w = icon.width * s
            val h = icon.height * s
            val x = (width - w) / 2
            val y = (height - h) / 2
            canvas.drawBitmap(icon, x, y, null)
        }
        // Copy pixels to ByteBuffer (ARGB_8888 row order)
        val buffer = ByteBuffer.allocate(bitmap.rowBytes * bitmap.height).order(ByteOrder.nativeOrder())
        bitmap.copyPixelsTo(buffer)
        return (buffer.array(), width, height)
    }
}
