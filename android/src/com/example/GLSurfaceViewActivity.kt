package com.example.firetvlauncher

import android.app.Activity
import android.app.ActivityManager
import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.ComponentCallbacks2
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.net.Uri
import android.opengl.GLSurfaceView
import android.os.Bundle
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.view.KeyEvent
import android.util.Log
import android.widget.Toast
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import org.json.JSONArray
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.nio.ByteBuffer
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

class GLSurfaceViewActivity : Activity(), GLSurfaceView.Renderer {
    private companion object { const val PICK_ARTWORK = 42 }

    init {
        System.loadLibrary("fire_tv_launcher")
    }

    private external fun nativeSetApps(apps: List<AppInfo>): Boolean
    private external fun nativeOnResize(width: Int, height: Int)
    private external fun nativeOnDpad(direction: Int, pressed: Boolean): String?
    private external fun nativeRenderFrame(): Int
    private external fun nativeSetClock(value: String)
    private external fun nativeReduceTransparency(reduced: Boolean)
    private external fun nativeOnSurfaceCreated()
    private external fun nativeSetFont(buffer: ByteBuffer): Boolean
    @Volatile private var uiFont: ByteBuffer? = null
    private var fontAttempted = false
    private external fun nativeSetHidden(value: String)
    private external fun nativeSetDnd(enabled: Boolean)
    private external fun nativeNextArtwork(trim: Boolean): String?
    private external fun nativeSetArtwork(
        packageName: String, bytes: ByteBuffer?, width: Int, height: Int,
        titleBytes: ByteBuffer?, titleWidth: Int, titleHeight: Int
    )
    private external fun nativeClearArtwork()
    private external fun nativeInvalidateArtwork(packageName: String)
    private external fun nativeSetArtworkBudget(bytes: Int)
    private external fun nativeSetWallpaper(pixels: ByteBuffer, width: Int, height: Int): Boolean
    private data class WallpaperPixels(val buffer: ByteBuffer, val width: Int, val height: Int)
    private val wallpaperPixels = AtomicReference<WallpaperPixels?>(null)
    private val wallpaperLoading = AtomicBoolean(false)
    private var wallpaperRequested = false // GL thread, reset for each EGL context
    private var wallpaperCompact: Boolean? = null
    private val wallpaperUpload = WallpaperUpload()
    // Independent of the catalog and tile queue so decoding a photo cannot delay app discovery.
    private val wallpaperLoader = ThreadPoolExecutor(1, 1, 3L, TimeUnit.SECONDS, ArrayBlockingQueue(1)) { task ->
        Thread({
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND)
            task.run()
        }, "launcher-wallpaper")
    }.apply { allowCoreThreadTimeOut(true) }

    private lateinit var glView: GLSurfaceView
    private val handler = Handler(Looper.getMainLooper())
    private val appLoader = ThreadPoolExecutor(1, 1, 10L, TimeUnit.SECONDS, ArrayBlockingQueue(2)).apply {
        allowCoreThreadTimeOut(true)
    }
    private class Catalog(val installed: List<AppInfo>, library: AppLibrary) {
        val apps = library.arrange(installed)
        val byPackage = apps.associateBy { it.packageName }
    }
    private val panel by lazy { LibraryPanel(this) }
    private lateinit var library: AppLibrary
    private var savedLibrary: String? = null
    private var importingPackage: String? = null
    private val appSnapshot = AtomicReference<Catalog?>(null)
    private val refreshQueued = AtomicBoolean(false)
    private val refreshRequested = AtomicBoolean(false)
    // Single decoder owns the buffers until the GL thread consumes the result.
    private val staging = AtomicReference<ArtworkStaging?>(null)
    @Volatile private var resumed = false
    @Volatile private var trimArtwork = false
    private val trimPending = AtomicBoolean(false)
    private data class ArtworkResult(val app: AppInfo, val artwork: AppArtwork?, val generation: Int)
    private val pendingArtwork = AtomicReference<ArtworkResult?>(null)
    private val compactArtwork by lazy {
        val manager = getSystemService(ACTIVITY_SERVICE) as ActivityManager
        val memory = ActivityManager.MemoryInfo()
        manager.getMemoryInfo(memory)
        manager.isLowRamDevice || memory.totalMem <= 1024L * 1024 * 1024
    }
    private val artworkLoading = AtomicBoolean(false)
    private val retryWakePending = AtomicBoolean(false)
    private val invalidateArtwork = AtomicBoolean(false)
    private val invalidatedPackages = ConcurrentLinkedQueue<String>()
    private val artworkGeneration = AtomicInteger(0)
    private val fallbackActive = AtomicBoolean(false)
    private var fallbackList: ListView? = null
    @Volatile private var destroyed = false
    private var receiverRegistered = false
    private var dndReceiverRegistered = false
    // Accessed only by the GL thread. App metadata does not contain image pixels.
    private var renderedApps: List<AppInfo>? = null
    private val preferences by lazy { getSharedPreferences(FireTvSettings.PREFS, MODE_PRIVATE) }
    private val retryWake = Runnable {
        retryWakePending.set(false)
        if (!destroyed) glView.requestRender()
    }

    private val refreshAfterChanges = Runnable { if (!destroyed) refreshApps() }

    private val dndReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            syncDnd()
            if (!fallbackActive.get()) glView.requestRender()
        }
    }

    private val packageReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            artworkGeneration.incrementAndGet()
            val packageName = intent.data?.schemeSpecificPart
            if (packageName.isNullOrEmpty()) invalidateArtwork.set(true)
            else invalidatedPackages.add(packageName)
            // Package replacement can emit several broadcasts in one burst.
            handler.removeCallbacks(refreshAfterChanges)
            handler.postDelayed(refreshAfterChanges, 150)
        }
    }

    private fun refreshApps() {
        if (destroyed || !resumed) return
        refreshRequested.set(true)
        if (!refreshQueued.compareAndSet(false, true)) return
        try {
            appLoader.execute {
                refreshRequested.set(false)
                try {
                    if (!destroyed && resumed) {
                        val generation = artworkGeneration.get()
                        val apps = AppQuery.getApps(applicationContext)
                        if (generation == artworkGeneration.get() && resumed) {
                            handler.post {
                                if (!destroyed && resumed && generation == artworkGeneration.get()) {
                                    publish(apps)
                                } else if (resumed && !destroyed) refreshApps()
                            }
                        } else if (resumed) {
                            refreshRequested.set(true)
                        }
                    }
                } catch (e: Exception) {
                    Log.e("FireTvLauncher", "Unable to load apps", e)
                } finally {
                    refreshQueued.set(false)
                    if (!destroyed && resumed) {
                        if (refreshRequested.get()) handler.post(refreshAfterChanges)
                        if (appSnapshot.get() == null) glView.requestRender()
                    }
                }
            }
        } catch (e: RejectedExecutionException) {
            refreshQueued.set(false)
            if (!destroyed && resumed) {
                Log.w("FireTvLauncher", "App refresh queue busy; retrying", e)
                handler.removeCallbacks(refreshAfterChanges)
                handler.postDelayed(refreshAfterChanges, 150)
            }
        }
    }

    private fun showFallback() {
        if (destroyed || isFinishing) return
        val hidden = preferences.getStringSet(FireTvSettings.HIDDEN_APPS, emptySet()).orEmpty()
        val apps = appSnapshot.get()?.apps.orEmpty().filterNot { it.packageName in hidden }
        val list = fallbackList ?: ListView(this).also {
            fallbackList = it
            val layout = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                addView(TextView(this@GLSurfaceViewActivity).apply {
                    text = "Graphics unavailable. Select an app to open it."
                    textSize = 20f
                    setPadding(24, 24, 24, 16)
                })
                addView(Button(this@GLSurfaceViewActivity).apply {
                    text = "Show hidden apps"
                    setOnClickListener {
                        preferences.edit().remove(FireTvSettings.HIDDEN_APPS).apply()
                        syncHiddenApps()
                        showFallback()
                    }
                })
                addView(it, LinearLayout.LayoutParams(-1, 0, 1f))
            }
            setContentView(layout)
        }
        list.adapter = ArrayAdapter(this, android.R.layout.simple_list_item_1, apps.map { it.label })
        list.setOnItemClickListener { _, _, position, _ -> launchPackage(apps[position].packageName) }
        list.setOnItemLongClickListener { _, _, position, _ ->
            options(apps[position].packageName)
            true
        }
        list.requestFocus()
    }

    private fun loadArtwork(packageName: String) {
        val generation = artworkGeneration.get()
        val app = appSnapshot.get()?.byPackage?.get(packageName)
        if (app == null) {
            artworkLoading.set(false)
            return
        }
        try {
            appLoader.execute {
                val artwork = try {
                    if (destroyed || fallbackActive.get() || !resumed || generation != artworkGeneration.get()) null
                    else {
                        val buffers = staging.get() ?: ArtworkStaging(compactArtwork).also { staging.set(it) }
                        AppQuery.getArtwork(applicationContext, app, buffers)
                    }
                } catch (e: OutOfMemoryError) {
                    Log.e("FireTvLauncher", "Not enough memory for app artwork", e)
                    null
                } catch (e: Exception) {
                    Log.w("FireTvLauncher", "Unable to load app artwork", e)
                    null
                }
                // Serialize publication with pause, never decoding or GL work.
                synchronized(pendingArtwork) {
                    if (!destroyed && !fallbackActive.get() && resumed && generation == artworkGeneration.get()) {
                        pendingArtwork.set(ArtworkResult(app, artwork, generation))
                    } else {
                        if (!resumed || destroyed || fallbackActive.get()) staging.set(null)
                        artworkLoading.set(false)
                    }
                }
                if (!destroyed && resumed) glView.requestRender()
            }
        } catch (e: RejectedExecutionException) {
            artworkLoading.set(false)
            if (!destroyed && resumed) {
                    Log.w("FireTvLauncher", "Artwork queue busy; retrying", e)
                scheduleArtworkWake(150L)
            }
        }
    }

    private fun scheduleArtworkWake(delay: Long) {
        if (retryWakePending.compareAndSet(false, true) && !handler.postDelayed(retryWake, delay)) {
            retryWakePending.set(false)
        }
    }

    private fun syncHiddenApps() {
        nativeSetHidden(JSONArray(preferences.getStringSet(FireTvSettings.HIDDEN_APPS, emptySet()).orEmpty().toList()).toString())
    }

    private fun syncDnd() {
        nativeSetDnd(FireTvSettings.dndState(this) == FireTvSettings.DndState.ON)
    }

    private fun updateClock() {
        val pattern = if (preferences.getBoolean(FireTvSettings.CLOCK_24H, false)) "HH:mm" else "h:mm a"
        val date = Date()
        val time = SimpleDateFormat(pattern, Locale.US).format(date)
        val day = SimpleDateFormat("EEE, MMM d", Locale.US).format(date)
        nativeSetClock("$time|$day".uppercase(Locale.US))
    }

    private val wallpaperRetry = Runnable {
        if (resumed && !destroyed && !fallbackActive.get()) glView.requestRender()
    }

    private val clockTick = object : Runnable {
        override fun run() {
            try {
                updateClock()
                glView.requestRender()
            } catch (ignored: Exception) {
            }
            handler.postDelayed(this, 60_000L - System.currentTimeMillis() % 60_000L)
        }
    }

    private fun readCustomWallpaper(width: Int, height: Int): Bitmap? {
        val path = "/storage/emulated/0/Pictures/Glass/background.jpg"
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        if (bounds.outWidth !in 1..16384 || bounds.outHeight !in 1..16384) return null
        var sample = 1
        while (bounds.outWidth / sample > width || bounds.outHeight / sample > height) sample *= 2
        val options = BitmapFactory.Options().apply { inSampleSize = sample }
        return BitmapFactory.decodeFile(path, options)
    }

    private fun loadWallpaperPixels(compact: Boolean): WallpaperPixels? {
        val width = if (compact) 1280 else 1920
        val height = if (compact) 720 else 1080
        val custom = try {
            readCustomWallpaper(width, height)
        } catch (e: RuntimeException) {
            Log.w("FireTvLauncher", "Using the bundled wallpaper", e)
            null
        }
        val decoded = custom ?: BitmapFactory.decodeResource(resources,
            if (compact) R.drawable.night_lake_compact else R.drawable.night_lake,
            BitmapFactory.Options().apply { inPreferredConfig = Bitmap.Config.RGB_565; inScaled = false }
        ) ?: return null
        val target = try {
            if (decoded.width == width && decoded.height == height &&
                decoded.config == Bitmap.Config.RGB_565 && decoded.rowBytes == width * 2) {
                decoded
            } else {
                Bitmap.createBitmap(width, height, Bitmap.Config.RGB_565).also {
                    try {
                        Canvas(it).apply {
                            drawColor(Color.BLACK)
                            drawBitmap(decoded, null,
                                ArtworkGeometry.bounds(decoded.width, decoded.height, width, height, crop = true),
                                Paint(Paint.FILTER_BITMAP_FLAG or Paint.DITHER_FLAG))
                        }
                    } catch (failure: Throwable) {
                        it.recycle()
                        throw failure
                    }
                }
            }
        } catch (failure: Throwable) {
            decoded.recycle()
            throw failure
        }
        if (target !== decoded) decoded.recycle()
        try {
            if (target.rowBytes != width * 2) return null
            val buffer = ByteBuffer.allocateDirect(width * height * 2)
            target.copyPixelsToBuffer(buffer)
            buffer.flip()
            return WallpaperPixels(buffer, width, height)
        } finally {
            target.recycle()
        }
    }

    private fun requestWallpaper(compact: Boolean) {
        if (wallpaperRequested || destroyed) return
        if (wallpaperPixels.get() != null) {
            wallpaperRequested = true
            return
        }
        if (!wallpaperLoading.compareAndSet(false, true)) return
        wallpaperRequested = true
        try {
            wallpaperLoader.execute {
                try {
                    val pixels = loadWallpaperPixels(compact)
                    if (!destroyed && !fallbackActive.get()) {
                        wallpaperPixels.set(pixels)
                    }
                } catch (e: RuntimeException) {
                    Log.w("FireTvLauncher", "Wallpaper unavailable", e)
                } catch (e: OutOfMemoryError) {
                    Log.w("FireTvLauncher", "Wallpaper memory unavailable", e)
                } finally {
                    wallpaperLoading.set(false)
                    if (resumed && !destroyed && !fallbackActive.get()) glView.requestRender()
                }
            }
        } catch (_: RejectedExecutionException) {
            wallpaperLoading.set(false)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        importingPackage = savedInstanceState?.getString("importingPackage")
        val saved = preferences.getString(AppLibrary.KEY, null)
        val decoded = AppLibrary.decode(saved)
        savedLibrary = saved.takeIf { decoded != null }
        library = decoded ?: AppLibrary.restore(null, preferences.getString(AppLibrary.PREVIOUS, null))
        if (saved != null && decoded == null) message("Saved library damaged. Using recovery settings.")
        syncHiddenApps()
        glView = GLSurfaceView(this)
        glView.setEGLContextClientVersion(2)
        // This renderer draws in layer order; it needs neither depth nor stencil.
        glView.setEGLConfigChooser(8, 8, 8, 0, 0, 0)
        glView.setRenderer(this)
        glView.renderMode = GLSurfaceView.RENDERMODE_WHEN_DIRTY
        glView.isFocusable = true
        glView.isFocusableInTouchMode = true
        setContentView(glView)
        glView.requestFocus()
        glView.requestRender()
        appLoader.execute {
            try {
                uiFont = AppQuery.uiFont()
                if (resumed && !destroyed) glView.requestRender()
            } catch (e: RuntimeException) {
                Log.w("FireTvLauncher", "Using fallback font", e)
            } catch (e: OutOfMemoryError) {
                Log.w("FireTvLauncher", "Using fallback font under pressure", e)
            }

        }
        try {
            updateClock()
        } catch (ignored: Exception) {
        }
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        setIntent(intent)
        panel.close()
        try {
            nativeOnDpad(8, true)
        } catch (ignored: Exception) {
        }
        if (fallbackActive.get()) fallbackList?.requestFocus() else {
            glView.requestFocus()
            glView.requestRender()
        }
    }

    override fun onDestroy() {
        destroyed = true
        panel.close()
        handler.removeCallbacks(clockTick)
        handler.removeCallbacks(wallpaperRetry)
        handler.removeCallbacks(retryWake)
        handler.removeCallbacks(refreshAfterChanges)
        appLoader.shutdownNow()
        wallpaperLoader.shutdownNow()
        wallpaperPixels.set(null)
        super.onDestroy()
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        syncArtworkBudget()
        nativeReduceTransparency(preferences.getBoolean(FireTvSettings.REDUCE_TRANSPARENCY, false))
        glView.onResume()
        handler.removeCallbacks(clockTick)
        handler.post(clockTick)
        syncHiddenApps()
        syncDnd()
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_PACKAGE_ADDED)
            addAction(Intent.ACTION_PACKAGE_REMOVED)
            addAction(Intent.ACTION_PACKAGE_CHANGED)
            addAction(Intent.ACTION_PACKAGE_REPLACED)
            addDataScheme("package")
        }
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(packageReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        else registerReceiver(packageReceiver, filter)
        receiverRegistered = true
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            val dndFilter = IntentFilter(NotificationManager.ACTION_INTERRUPTION_FILTER_CHANGED)
            if (Build.VERSION.SDK_INT >= 33) registerReceiver(dndReceiver, dndFilter, Context.RECEIVER_NOT_EXPORTED)
            else registerReceiver(dndReceiver, dndFilter)
            dndReceiverRegistered = true
        }
        refreshApps()
        glView.requestRender()
    }

    override fun onPause() {
        resumed = false
        artworkGeneration.incrementAndGet()
        handler.removeCallbacks(clockTick)
        handler.removeCallbacks(refreshAfterChanges)
        if (receiverRegistered) {
            unregisterReceiver(packageReceiver)
            receiverRegistered = false
        }
        if (dndReceiverRegistered) {
            unregisterReceiver(dndReceiver)
            dndReceiverRegistered = false
        }
        glView.onPause()
        handler.removeCallbacks(wallpaperRetry)
        // The renderer has stopped reading. A decoder still running will see
        // the changed generation and release its own reservation on completion.
        synchronized(pendingArtwork) {
            if (pendingArtwork.getAndSet(null) != null) artworkLoading.set(false)
            staging.set(null)
        }
        handler.removeCallbacks(retryWake)
        retryWakePending.set(false)
        super.onPause()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND ||
            level in ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW until ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) {
            trimArtworkMemory()
        }
    }

    override fun onLowMemory() {
        super.onLowMemory()
        trimArtworkMemory()
    }

    private fun trimArtworkMemory() {
        staging.set(null)
        trimArtwork = true
        trimPending.set(true)
        syncArtworkBudget()
        if (::glView.isInitialized && resumed && !fallbackActive.get()) glView.requestRender()
    }

    private fun syncArtworkBudget() {
        val normalKiB = if (compactArtwork) minOf(BuildConfig.ARTWORK_BUDGET_KIB, 6144)
            else BuildConfig.ARTWORK_BUDGET_KIB
        // Keep the reduced budget until a new Activity is created. Resume by
        // itself does not tell us that the system is no longer under pressure.
        val kiB = if (trimArtwork) minOf(normalKiB, BuildConfig.TRIM_ARTWORK_BUDGET_KIB) else normalKiB
        nativeSetArtworkBudget(kiB * 1024)
    }

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        nativeOnSurfaceCreated()
        fontAttempted = false
        wallpaperUpload.reset()
        wallpaperRequested = false
        wallpaperCompact = null
        handler.removeCallbacks(wallpaperRetry)
        renderedApps = null
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        nativeOnResize(width, height)
        if (width > 0 && height > 0) wallpaperCompact = compactArtwork || height <= 720 || width <= 1280
    }

    private fun activateFallback() {
        if (fallbackActive.compareAndSet(false, true)) {
            synchronized(pendingArtwork) {
                pendingArtwork.set(null)
                staging.set(null)
            }
            runOnUiThread { showFallback() }
        }
    }

    override fun onDrawFrame(gl: GL10?) {
        if (!resumed || fallbackActive.get()) return
        val apps = appSnapshot.get()?.apps
        if (apps != null && apps !== renderedApps) {
            if (!nativeSetApps(apps)) {
                activateFallback()
                return
            }
            renderedApps = apps
        }
        if (invalidateArtwork.getAndSet(false)) {
            nativeClearArtwork()
        }
        while (true) {
            nativeInvalidateArtwork(invalidatedPackages.poll() ?: break)
        }
        pendingArtwork.getAndSet(null)?.let { result ->
            val art = result.artwork
            val currentApp = appSnapshot.get()?.byPackage?.get(result.app.packageName)
            if (result.generation == artworkGeneration.get() && result.app == currentApp) {
                nativeSetArtwork(
                    result.app.packageName, art?.rgba, art?.width ?: 0, art?.height ?: 0,
                    art?.title, art?.titleWidth ?: 0, art?.titleHeight ?: 0
                )
            }
            artworkLoading.set(false)
        }
        wallpaperCompact?.let(::requestWallpaper)
        val previousRetry = wallpaperUpload.retryAt
        wallpaperPixels.get()?.let { pixels ->
            if (wallpaperUpload.attempt(pixels.buffer, SystemClock.uptimeMillis()) {
                nativeSetWallpaper(it, pixels.width, pixels.height)
            }) wallpaperPixels.compareAndSet(pixels, null)
        }
        if (previousRetry != wallpaperUpload.retryAt) {
            handler.removeCallbacks(wallpaperRetry)
            if (wallpaperUpload.retryAt > 0L) handler.postAtTime(wallpaperRetry, wallpaperUpload.retryAt)
        }
        if (!fontAttempted) uiFont?.let {
            fontAttempted = true
            if (!nativeSetFont(it)) Log.w("FireTvLauncher", "Using fallback font texture")
        }
        val frame = nativeRenderFrame()
        if (frame < 0) {
            activateFallback()
            return
        }
        if (frame > 0) glView.requestRender()
        // Completion always requests a frame. Avoid duplicating JNI cache
        // scans and package string creation while the worker is busy.
        val trimming = trimPending.getAndSet(false)
        if (artworkLoading.get() && !trimming) return
        val packageName = nativeNextArtwork(trimming)
        if (artworkLoading.get()) return
        if (packageName?.startsWith("__retry__:") == true) {
            val delay = packageName.substringAfter(':').toLongOrNull()?.coerceIn(1L, 1000L) ?: 500L
            scheduleArtworkWake(delay)
        } else if (packageName != null && artworkLoading.compareAndSet(false, true)) {
            loadArtwork(packageName)
        }

    }

    private fun message(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

    private fun publish(installed: List<AppInfo>, reorganize: Boolean = false) {
        val previous = appSnapshot.get()
        if (!reorganize && previous?.installed == installed) {
            // A package broadcast can invalidate artwork without changing its metadata.
            if (!fallbackActive.get() && (invalidateArtwork.get() || invalidatedPackages.isNotEmpty())) glView.requestRender()
            return
        }
        val snapshot = Catalog(installed, library)
        if (previous?.apps != snapshot.apps) panel.close()
        appSnapshot.set(snapshot)
        redraw()
    }

    private fun redraw() {
        if (fallbackActive.get()) showFallback() else glView.requestRender()
    }

    private fun save(next: AppLibrary) {
        if (next == library) return
        val old = library
        preferences.edit().putString(AppLibrary.PREVIOUS, savedLibrary ?: old.encode())
            .putString(AppLibrary.KEY, next.encode().also { savedLibrary = it }).apply()
        library = next
        if (old.order != next.order || old.pinned != next.pinned || old.names != next.names) {
            appSnapshot.get()?.let { publish(it.installed, reorganize = true) }
        }
    }

    private fun hidden() = preferences.getStringSet(FireTvSettings.HIDDEN_APPS, emptySet()).orEmpty()
    private fun visibleApps(): List<AppInfo> {
        val excluded = hidden()
        return appSnapshot.get()?.apps.orEmpty().filterNot { it.packageName in excluded }
    }

    private fun setHidden(pkg: String, hide: Boolean) {
        val updated = if (hide) hidden() + pkg else hidden() - pkg
        preferences.edit().putStringSet(FireTvSettings.HIDDEN_APPS, updated).apply()
        syncHiddenApps()
        redraw()
    }

    private fun browse(
        title: String, apps: List<AppInfo>, restore: Boolean = false,
        selection: Int = 0, back: (() -> Unit)? = null
    ) {
        panel.show(title, apps.map { it.label }, selection = selection, back = back) { i, _ ->
            val pkg = apps[i].packageName
            if (restore) setHidden(pkg, false)
            else options(pkg) { browse(title, apps, selection = i, back = back) }
        }
    }

    private fun showLibrary(selection: Int = 0) {
        val visible = visibleApps()
        val excluded = hidden()
        val categories = visible.mapNotNull { library.categories[it.packageName] }.distinct().sorted()
        val entries = listOf("Search apps", "All apps", "Recently opened", "Pinned", "Restore a hidden app")
        panel.show("Library", entries + categories.map { "Category: $it" }, selection = selection) { i, _ ->
            val back = { showLibrary(i) }
            when (i) {
                0 -> search(back = back)
                1 -> browse("All apps", visible, back = back)
                2 -> browse("Recently opened", library.recentApps(visible), back = back)
                3 -> browse("Pinned", visible.filter { it.packageName in library.pinned }, back = back)
                4 -> browse("Select to restore", appSnapshot.get()?.apps.orEmpty().filter { it.packageName in excluded }, true, back = back)
                else -> {
                    val category = categories[i - entries.size]
                    browse(category, visible.filter { library.categories[it.packageName] == category }, back = back)
                }
            }
        }
    }

    private fun search(query: String = "", selection: Int = -1, back: (() -> Unit)? = null) {
        val visible = visibleApps()
        var results = AppLibrary.search(visible, query)
        panel.show("Search apps", results.map { it.label }, query, { text ->
            results = AppLibrary.search(visible, text)
            results.map { it.label }
        }, selection = selection, back = back) { index, text ->
            results.getOrNull(index)?.let { app ->
                options(app.packageName) { search(text, index, back) }
            }
        }
    }

    private fun editText(title: String, initial: String?, change: (String) -> AppLibrary) {
        panel.show(title, listOf("Save"), initial.orEmpty()) { _, text ->
            if (text.any { it.isISOControl() }) message("Enter a single line")
            else save(change(text))
        }
    }

    private fun options(pkg: String, back: (() -> Unit)? = null) {
        val app = appSnapshot.get()?.byPackage?.get(pkg)
        if (app == null || pkg in hidden()) {
            message("App no longer available")
            return
        }
        val pinned = pkg in library.pinned
        val group = visibleApps().filter { (it.packageName in library.pinned) == pinned }
        val actions = linkedMapOf<String, () -> Unit>()
        actions["Launch"] = { launchPackage(pkg) }
        actions[if (pinned) "Unpin" else "Pin to front"] = { save(library.togglePin(pkg)) }
        if (group.size > 1) actions["Move to position"] = {
            panel.show("Move to position", group.mapIndexed { i, item -> "${i + 1}   ${item.label}" }) { i, _ ->
                save(library.move(pkg, group[i].packageName, visibleApps()))
            }
        }
        actions["Rename"] = { editText("App name", library.names[pkg]) { library.rename(pkg, it) } }
        actions["Category"] = { editText("Category", library.categories[pkg]) { library.categorize(pkg, it) } }
        actions["Hide"] = { setHidden(pkg, true) }
        val details = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", pkg, null))
        if (details.resolveActivity(packageManager) != null) actions["App info"] = { openDetails(details) }
        val picker = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*")
        if (picker.resolveActivity(packageManager) != null) actions["Choose artwork"] = { pickArtwork(pkg, picker) }
        if (CustomArtwork.exists(this, pkg)) actions["Reset artwork"] = { updateArtwork(pkg, null) }
        panel.show(app.label, actions.keys.toList(), back = back) { index, _ -> actions.values.elementAt(index)() }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putString("importingPackage", importingPackage)
        super.onSaveInstanceState(outState)
    }

    private fun pickArtwork(pkg: String, picker: Intent) {
        importingPackage = pkg
        try {
            startActivityForResult(picker, PICK_ARTWORK)
        } catch (e: RuntimeException) {
            importingPackage = null
            Log.w("FireTvLauncher", "Artwork picker unavailable", e)
            message("Image picker unavailable")
        }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != PICK_ARTWORK) return
        val pkg = importingPackage
        importingPackage = null
        if (resultCode != RESULT_OK || pkg == null) return
        val uri = data?.data
        if (uri == null) message("No image returned") else updateArtwork(pkg, uri)
    }

    private fun updateArtwork(pkg: String, uri: Uri?) {
        try {
            appLoader.execute {
                try {
                    CustomArtwork.replace(applicationContext, pkg, uri)
                    artworkGeneration.incrementAndGet()
                    invalidatedPackages.add(pkg)
                    if (!destroyed && resumed && !fallbackActive.get()) glView.requestRender()
                } catch (e: Exception) {
                    artworkError(e)
                } catch (e: OutOfMemoryError) {
                    artworkError(e)
                }
            }
        } catch (e: RejectedExecutionException) {
            artworkError(e)
        }
    }

    private fun artworkError(error: Throwable) {
        Log.e("FireTvLauncher", "Unable to update artwork", error)
        handler.post { if (!destroyed) message("Could not update artwork. Try a smaller image.") }
    }

    private fun openDetails(intent: Intent) {
        try {
            startActivity(intent)
        } catch (e: RuntimeException) {
            Log.w("FireTvLauncher", "App details unavailable", e)
            message("App info unavailable")
        }
    }

    private fun launchPackage(pkg: String) {
        if (!AppLibrary.validPackage(pkg) || pkg == packageName) {
            message("Invalid application")
            return
        }
        val app = appSnapshot.get()?.byPackage?.get(pkg)
        // Use the explicit, exported launcher component discovered on the worker.
        // If the package changed, retry with fresh Fire OS launch intents.
        for (attempt in 0..2) {
            try {
                val intent = when (attempt) {
                    0 -> {
                        val activity = app?.activityName ?: continue
                        Intent(Intent.ACTION_MAIN)
                            .addCategory(if (app.leanback) Intent.CATEGORY_LEANBACK_LAUNCHER else Intent.CATEGORY_LAUNCHER)
                            .setClassName(pkg, activity)
                    }
                    1 -> packageManager.getLeanbackLaunchIntentForPackage(pkg)
                    else -> packageManager.getLaunchIntentForPackage(pkg)
                } ?: continue
                if (intent.component?.packageName != pkg) continue
                startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } catch (e: android.content.ActivityNotFoundException) {
                Log.w("FireTvLauncher", "App no longer available: $pkg", e)
                continue
            } catch (e: SecurityException) {
                Log.w("FireTvLauncher", "App launch rejected: $pkg", e)
                continue
            }
            if (app != null) save(library.launched(pkg))
            return
        }
        refreshApps()
        Toast.makeText(this, "Unable to open $pkg", Toast.LENGTH_SHORT).show()
    }

    private fun handleResult(result: String?) {
        if (result == null) {
            return
        }
        when (result) {
            "__library__" -> showLibrary()
            "__apps__" -> browse("All apps", visibleApps())
            "__search__" -> search()
            "__exit__" -> moveTaskToBack(true)
            "__power__" -> {
                try {
                    val intent = Intent("android.intent.action.ACTION_REQUEST_SHUTDOWN")
                    intent.putExtra("android.intent.extra.KEY_CONFIRM", false)
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    startActivity(intent)
                } catch (ignored: Exception) {
                    Toast.makeText(this, "Power off not available on this device", Toast.LENGTH_LONG).show()
                }
            }
            "__wifi__" -> FireTvSettings.open(this, Settings.ACTION_WIFI_SETTINGS, "Network")
            "__dnd__" -> {
                FireTvSettings.toggleDnd(this)
                syncDnd()
            }
            "__audio__" -> LauncherSettingsActivity.open(this, LauncherSettingsActivity.Page.AUDIO)
            "__settings__" -> LauncherSettingsActivity.open(this)
            "__firefox__" -> {
                val pm = packageManager
                if (pm.getLaunchIntentForPackage("org.mozilla.tv.firefox") != null) {
                    launchPackage("org.mozilla.tv.firefox")
                } else {
                    try {
                        val intent = Intent(Intent.ACTION_VIEW, Uri.parse("https://www.google.com"))
                        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        startActivity(intent)
                    } catch (ignored: Exception) {
                        Toast.makeText(this, "No browser found", Toast.LENGTH_SHORT).show()
                    }
                }
            }
            "__show_all__" -> preferences.edit().remove(FireTvSettings.HIDDEN_APPS).apply()
            "__hide__", "__close__" -> Unit
            else -> when {
                result.startsWith("__manage__:") -> options(result.substringAfter(':'))
                result.startsWith("__hide__:") -> setHidden(result.substringAfter(':'), true)
                else -> launchPackage(result)
            }
        }
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == KeyEvent.KEYCODE_SEARCH) {
            if (event.repeatCount == 0) {
                search()
            }
            return true
        }
        if (fallbackActive.get()) {
            return when (keyCode) {
                KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_SETTINGS -> {
                    if (event.repeatCount == 0) LauncherSettingsActivity.open(this)
                    true
                }
                else -> super.onKeyDown(keyCode, event)
            }
        }
        val direction = when (keyCode) {
            KeyEvent.KEYCODE_DPAD_UP -> 0
            KeyEvent.KEYCODE_DPAD_DOWN -> 1
            KeyEvent.KEYCODE_DPAD_LEFT -> 2
            KeyEvent.KEYCODE_DPAD_RIGHT -> 3
            KeyEvent.KEYCODE_DPAD_CENTER,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER,
            KeyEvent.KEYCODE_BUTTON_A -> 4
            KeyEvent.KEYCODE_BACK -> 5
            KeyEvent.KEYCODE_MENU,
            KeyEvent.KEYCODE_SETTINGS -> 6
            KeyEvent.KEYCODE_HOME -> 8
            else -> return super.onKeyDown(keyCode, event)
        }
        if (event.repeatCount > 0 && direction !in 0..3) return true
        val result = nativeOnDpad(direction, true)
        if (direction in 0..3 && result == null) return true
        if (!result.isNullOrEmpty()) handleResult(result)
        glView.requestRender()
        return true
    }
}
