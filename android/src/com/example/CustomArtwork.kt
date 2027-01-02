package com.example.firetvlauncher

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.net.Uri
import android.util.AtomicFile
import android.util.Log
import java.io.File
import java.io.IOException

internal object CustomArtwork {
    private fun file(context: Context, pkg: String): AtomicFile {
        require(AppLibrary.validPackage(pkg))
        return AtomicFile(File(File(File(context.filesDir, "covers"), pkg), "tile.png"))
    }

    fun exists(context: Context, pkg: String): Boolean {
        val path = file(context, pkg).baseFile
        return path.isFile || File(path.path + ".bak").isFile
    }

    fun read(context: Context, pkg: String): Bitmap? {
        if (!exists(context, pkg)) return null
        return try {
            file(context, pkg).openRead().use { BitmapFactory.decodeStream(it) ?: throw IOException("Invalid cover") }
        } catch (e: IOException) {
            Log.w("FireTvLauncher", "Falling back to installed artwork for $pkg", e)
            null
        }
    }

    // Called only by the serial artwork worker. Copy a sampled, normalized
    // image while the picker grant is valid; no storage permission or URI retention.
    fun replace(context: Context, pkg: String, uri: Uri?) {
        val target = file(context, pkg)
        if (uri == null) {
            target.delete()
            check(!exists(context, pkg))
            return
        }
        require(uri.scheme == "content")
        val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        fun decode() = context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, opts) }
        decode()
        require(opts.outWidth in 1..16384 && opts.outHeight in 1..16384)
        while (maxOf(opts.outWidth, opts.outHeight) / opts.inSampleSize.coerceAtLeast(1) > 512) {
            opts.inSampleSize = opts.inSampleSize.coerceAtLeast(1) * 2
        }
        opts.inJustDecodeBounds = false
        val source = decode() ?: throw IOException("Cannot decode image")
        try {
            val tile = Bitmap.createBitmap(256, 144, Bitmap.Config.ARGB_8888)
            try {
                val scale = minOf(256f / source.width, 144f / source.height)
                val dx = (256 - source.width * scale) / 2
                val dy = (144 - source.height * scale) / 2
                Canvas(tile).apply {
                    drawColor(0xff161b26.toInt())
                    drawBitmap(source, null, RectF(dx, dy, 256 - dx, 144 - dy), Paint(Paint.FILTER_BITMAP_FLAG))
                }
                val directory = requireNotNull(target.baseFile.parentFile)
                check(directory.isDirectory || directory.mkdirs())
                val stream = target.startWrite()
                try {
                    if (!tile.compress(Bitmap.CompressFormat.PNG, 100, stream)) throw IOException("Cannot save cover")
                    target.finishWrite(stream)
                } catch (failure: Throwable) {
                    target.failWrite(stream)
                    throw failure
                }
            } finally {
                tile.recycle()
            }
        } finally {
            source.recycle()
        }
    }
}
