package com.example.firetvlauncher

import android.app.Activity
import android.app.NotificationManager
import android.content.ComponentName
import android.content.Intent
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
import org.json.JSONArray
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors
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
    private external fun nativeRenderFrame()
    private external fun nativeSetClock(value: String)
    private external fun nativeOnSurfaceCreated()
    private external fun nativeSetHidden(value: String)
    private external fun nativeSetDnd(enabled: Boolean)

    private lateinit var glView: GLSurfaceView
    private val handler = Handler(Looper.getMainLooper())
    private val appLoader = Executors.newSingleThreadExecutor()
    private val appSnapshot = AtomicReference<List<AppInfo>?>(null)
    // Accessed only by the GL thread. The snapshot retains pixels for context recovery.
    private var renderedApps: List<AppInfo>? = null
    private val preferences by lazy { getSharedPreferences("launcher", MODE_PRIVATE) }

    private fun syncHiddenApps() {
        nativeSetHidden(JSONArray(preferences.getStringSet("hidden", emptySet()).orEmpty().toList()).toString())
    }

    private fun syncDnd() {
        val enabled = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
            val filter = nm.currentInterruptionFilter
            filter != NotificationManager.INTERRUPTION_FILTER_ALL && filter != NotificationManager.INTERRUPTION_FILTER_UNKNOWN
        } else false
        nativeSetDnd(enabled)
    }

    private val clockTick = object : Runnable {
        override fun run() {
            try {
                val fmt = SimpleDateFormat("h:mm a", Locale.US)
                nativeSetClock(fmt.format(Date()).uppercase(Locale.US))
            } catch (ignored: Exception) {
            }
            handler.postDelayed(this, 20000)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        syncHiddenApps()
        glView = GLSurfaceView(this)
        glView.setEGLContextClientVersion(2)
        glView.setRenderer(this)
        glView.renderMode = GLSurfaceView.RENDERMODE_CONTINUOUSLY
        glView.isFocusable = true
        glView.isFocusableInTouchMode = true
        setContentView(glView)
        glView.requestFocus()
        try {
            nativeSetClock(SimpleDateFormat("h:mm a", Locale.US).format(Date()).uppercase(Locale.US))
        } catch (ignored: Exception) {
        }
        handler.post(clockTick)
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        setIntent(intent)
        try {
            nativeOnDpad(8, true)
        } catch (ignored: Exception) {
        }
        glView.requestFocus()
    }

    override fun onDestroy() {
        handler.removeCallbacks(clockTick)
        appLoader.shutdownNow()
        super.onDestroy()
    }

    override fun onResume() {
        super.onResume()
        glView.onResume()
        syncDnd()
        appLoader.execute {
            try {
                appSnapshot.set(AppQuery.getApps(applicationContext))
            } catch (e: Exception) {
                Log.e("FireTvLauncher", "Unable to load apps", e)
            }
        }
    }

    override fun onPause() {
        glView.onPause()
        super.onPause()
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
        if (apps != null && apps !== renderedApps) {
            nativeSetApps(apps)
            renderedApps = apps
        }
        nativeRenderFrame()
    }

    private fun launchPackage(pkg: String) {
        val pm = packageManager
        val intent = pm.getLeanbackLaunchIntentForPackage(pkg) ?: pm.getLaunchIntentForPackage(pkg)
        if (intent != null) {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                startActivity(intent)
                return
            } catch (ignored: Exception) {
            }
        }
        Toast.makeText(this, pkg, Toast.LENGTH_SHORT).show()
    }

    private fun openFireSettings() {
        try {
            val intent = Intent()
            intent.component = ComponentName("com.amazon.tv.launcher", "com.amazon.tv.launcher.ui.MainSettingsActivity")
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            startActivity(intent)
            return
        } catch (ignored: Exception) {
        }
        try {
            val intent = Intent(Settings.ACTION_SETTINGS)
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            startActivity(intent)
        } catch (ignored: Exception) {
            Toast.makeText(this, "Settings unavailable", Toast.LENGTH_SHORT).show()
        }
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
            "__wifi__" -> {
                try {
                    val intent = Intent(Settings.ACTION_WIFI_SETTINGS)
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    startActivity(intent)
                } catch (ignored: Exception) {
                    openFireSettings()
                }
            }
            "__dnd__" -> {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                    val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
                    try {
                        if (!nm.isNotificationPolicyAccessGranted) {
                            startActivity(Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS))
                        } else {
                            val on = nm.currentInterruptionFilter == NotificationManager.INTERRUPTION_FILTER_ALL
                            nm.setInterruptionFilter(if (on) NotificationManager.INTERRUPTION_FILTER_NONE else NotificationManager.INTERRUPTION_FILTER_ALL)
                        }
                    } catch (e: Exception) {
                        Toast.makeText(this, "Do Not Disturb unavailable", Toast.LENGTH_SHORT).show()
                    } finally {
                        syncDnd()
                    }
                } else Toast.makeText(this, "Do Not Disturb unavailable", Toast.LENGTH_SHORT).show()
            }
            "__audio__", "__settings__" -> openFireSettings()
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
            "__show_all__" -> preferences.edit().remove("hidden").apply()
            "__hide__", "__close__" -> Unit
            else -> if (result.startsWith("__hide__:")) {
                val hidden = preferences.getStringSet("hidden", emptySet()).orEmpty().toMutableSet()
                hidden.add(result.removePrefix("__hide__:"))
                preferences.edit().putStringSet("hidden", hidden).apply()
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
        val result = nativeOnDpad(direction, true)
        handleResult(result)
        return true
    }
}
