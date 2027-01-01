package com.example.firetvlauncher

import android.app.Activity
import android.app.ActivityManager
import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.ComponentCallbacks2
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.opengl.GLSurfaceView
import android.os.Bundle
import android.os.Build
import android.os.Handler
import android.os.Looper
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
import java.util.concurrent.Executors
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

class GLSurfaceViewActivity : Activity(), GLSurfaceView.Renderer {
    init {
        System.loadLibrary("fire_tv_launcher")
    }

    private external fun nativeSetApps(apps: List<AppInfo>)
    private external fun nativeOnResize(width: Int, height: Int)
    private external fun nativeOnDpad(direction: Int, pressed: Boolean): String?
    private external fun nativeRenderFrame(): Int
    private external fun nativeSetClock(value: String)
    private external fun nativeOnSurfaceCreated()
    private external fun nativeSetHidden(value: String)
    private external fun nativeSetDnd(enabled: Boolean)
    private external fun nativeNextArtwork(): String?
    private external fun nativeSetArtwork(
        packageName: String, bytes: ByteArray?, width: Int, height: Int,
        titleBytes: ByteArray?, titleWidth: Int, titleHeight: Int
    )
    private external fun nativeClearArtwork()
    private external fun nativeInvalidateArtwork(packageName: String)
    private external fun nativeSetArtworkLimit(limit: Int)

    private lateinit var glView: GLSurfaceView
    private val handler = Handler(Looper.getMainLooper())
    private val appLoader = Executors.newSingleThreadExecutor()
    private val appSnapshot = AtomicReference<List<AppInfo>?>(null)
    private data class ArtworkResult(val packageName: String, val label: String, val updatedAt: Long, val artwork: AppArtwork?, val generation: Int)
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
    // Accessed only by the GL thread. App metadata does not contain image pixels.
    private var renderedApps: List<AppInfo>? = null
    private val preferences by lazy { getSharedPreferences(FireTvSettings.PREFS, MODE_PRIVATE) }
    private val retryWake = Runnable {
        retryWakePending.set(false)
        if (!destroyed) glView.requestRender()
    }

    private val refreshAfterChanges = Runnable { if (!destroyed) refreshApps() }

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
        appLoader.execute {
            try {
                appSnapshot.set(AppQuery.getApps(applicationContext))
            } catch (e: Exception) {
                Log.e("FireTvLauncher", "Unable to load apps", e)
            } finally {
                if (!destroyed) {
                    if (fallbackActive.get()) runOnUiThread { showFallback() }
                    else glView.requestRender()
                }
            }
        }
    }

    private fun showFallback() {
        if (destroyed || isFinishing) return
        val hidden = preferences.getStringSet(FireTvSettings.HIDDEN_APPS, emptySet()).orEmpty()
        val apps = appSnapshot.get().orEmpty().filterNot { it.packageName in hidden }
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
        list.requestFocus()
    }

    private fun loadArtwork(packageName: String) {
        val generation = artworkGeneration.get()
        val app = appSnapshot.get()?.firstOrNull { it.packageName == packageName }
        val label = app?.label ?: packageName
        val updatedAt = app?.updatedAt ?: 0L
        try {
            appLoader.execute {
                val artwork = try {
                    AppQuery.getArtwork(applicationContext, packageName, label, compactArtwork)
                } catch (e: OutOfMemoryError) {
                    Log.e("FireTvLauncher", "Not enough memory for app artwork", e)
                    null
                } catch (e: Exception) {
                    Log.w("FireTvLauncher", "Unable to load app artwork", e)
                    null
                }
                if (!destroyed) {
                    pendingArtwork.set(ArtworkResult(packageName, label, updatedAt, artwork, generation))
                    glView.requestRender()
                }
            }
        } catch (_: RejectedExecutionException) {
            artworkLoading.set(false)
        }
    }

    private fun syncHiddenApps() {
        nativeSetHidden(JSONArray(preferences.getStringSet(FireTvSettings.HIDDEN_APPS, emptySet()).orEmpty().toList()).toString())
    }

    private fun syncDnd() {
        val filter = FireTvSettings.interruptionFilter(this)
        val enabled = filter != NotificationManager.INTERRUPTION_FILTER_ALL &&
            filter != NotificationManager.INTERRUPTION_FILTER_UNKNOWN
        nativeSetDnd(enabled)
    }

    private fun updateClock() {
        val pattern = if (preferences.getBoolean(FireTvSettings.CLOCK_24H, false)) "HH:mm" else "h:mm a"
        nativeSetClock(SimpleDateFormat(pattern, Locale.US).format(Date()).uppercase(Locale.US))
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

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        syncHiddenApps()
        glView = GLSurfaceView(this)
        glView.setEGLContextClientVersion(2)
        glView.setRenderer(this)
        glView.renderMode = GLSurfaceView.RENDERMODE_WHEN_DIRTY
        glView.isFocusable = true
        glView.isFocusableInTouchMode = true
        setContentView(glView)
        glView.requestFocus()
        glView.requestRender()
        try {
            updateClock()
        } catch (ignored: Exception) {
        }
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        setIntent(intent)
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
        handler.removeCallbacks(clockTick)
        handler.removeCallbacks(retryWake)
        appLoader.shutdownNow()
        super.onDestroy()
    }

    override fun onResume() {
        super.onResume()
        glView.onResume()
        handler.removeCallbacks(clockTick)
        handler.post(clockTick)
        nativeSetArtworkLimit(30)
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
        refreshApps()
        glView.requestRender()
    }

    override fun onPause() {
        handler.removeCallbacks(clockTick)
        handler.removeCallbacks(refreshAfterChanges)
        if (receiverRegistered) {
            unregisterReceiver(packageReceiver)
            receiverRegistered = false
        }
        glView.onPause()
        handler.removeCallbacks(retryWake)
        retryWakePending.set(false)
        super.onPause()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            nativeSetArtworkLimit(16)
            if (::glView.isInitialized) glView.requestRender()
        }
    }

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        nativeOnSurfaceCreated()
        renderedApps = null
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        nativeOnResize(width, height)
    }

    override fun onDrawFrame(gl: GL10?) {
        val apps = appSnapshot.get()
        if (apps != null && apps != renderedApps) {
            nativeSetApps(apps)
            renderedApps = apps
        }
        if (invalidateArtwork.getAndSet(false)) {
            nativeClearArtwork()
            invalidatedPackages.clear()
        } else {
            while (true) nativeInvalidateArtwork(invalidatedPackages.poll() ?: break)
        }
        pendingArtwork.getAndSet(null)?.let { result ->
            val art = result.artwork
            val currentApp = appSnapshot.get()?.firstOrNull { it.packageName == result.packageName }
            if (currentApp != null && result.generation == artworkGeneration.get() && result.label == currentApp.label && result.updatedAt == currentApp.updatedAt) {
                nativeSetArtwork(
                    result.packageName, art?.rgbaBytes, art?.width ?: 0, art?.height ?: 0,
                    art?.titleBytes, art?.titleWidth ?: 0, art?.titleHeight ?: 0
                )
            }
            artworkLoading.set(false)
        }
        val frame = nativeRenderFrame()
        if (frame < 0) {
            if (fallbackActive.compareAndSet(false, true)) runOnUiThread { showFallback() }
            return
        }
        if (frame > 0) glView.requestRender()
        // Completion always requests a frame. Avoid duplicating JNI cache
        // scans and package string creation while the worker is busy.
        if (artworkLoading.get()) return
        val packageName = nativeNextArtwork()
        if (packageName?.startsWith("__retry__:") == true) {
            val delay = packageName.substringAfter(':').toLongOrNull()?.coerceIn(1L, 1000L) ?: 500L
            if (retryWakePending.compareAndSet(false, true) && !handler.postDelayed(retryWake, delay)) {
                retryWakePending.set(false)
            }
        } else if (packageName != null && artworkLoading.compareAndSet(false, true)) {
            loadArtwork(packageName)
        }
    }

    private fun launchPackage(pkg: String) {
        val pm = packageManager
        for (leanback in listOf(true, false)) {
            try {
                val intent = (if (leanback) pm.getLeanbackLaunchIntentForPackage(pkg)
                    else pm.getLaunchIntentForPackage(pkg)) ?: continue
                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                startActivity(intent)
                return
            } catch (ignored: Exception) {
            }
        }
        Toast.makeText(this, pkg, Toast.LENGTH_SHORT).show()
    }

    private fun handleResult(result: String?) {
        if (result == null) {
            return
        }
        when (result) {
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
            else -> if (result.startsWith("__hide__:")) {
                val hidden = preferences.getStringSet(FireTvSettings.HIDDEN_APPS, emptySet()).orEmpty().toMutableSet()
                hidden.add(result.removePrefix("__hide__:"))
                preferences.edit().putStringSet(FireTvSettings.HIDDEN_APPS, hidden).apply()
            } else launchPackage(result)
        }
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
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
            KeyEvent.KEYCODE_SETTINGS,
            KeyEvent.KEYCODE_SEARCH -> 6
            KeyEvent.KEYCODE_HOME -> 8
            else -> return super.onKeyDown(keyCode, event)
        }
        if (event.repeatCount > 0 && direction !in 0..3) return true
        val result = nativeOnDpad(direction, true)
        handleResult(result)
        glView.requestRender()
        return true
    }
}
