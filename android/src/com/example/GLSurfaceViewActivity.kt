package com.example.firetvlauncher

import android.app.Activity
import android.app.NotificationManager
import android.content.ComponentName
import android.content.Intent
import android.net.Uri
import android.opengl.GLSurfaceView
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.KeyEvent
import android.widget.Toast
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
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

    private lateinit var glView: GLSurfaceView
    private val handler = Handler(Looper.getMainLooper())
    private var dndOn = false
    private var sleepOn = false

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
        Thread {
            try {
                val apps = AppQuery.getApps(this)
                // Texture upload must happen on the GL thread.
                glView.queueEvent { nativeSetApps(apps) }
            } catch (ignored: Exception) {
            }
        }.start()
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
        super.onDestroy()
    }

    override fun onResume() {
        super.onResume()
        glView.onResume()
    }

    override fun onPause() {
        glView.onPause()
        super.onPause()
    }

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) = Unit

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        nativeOnResize(width, height)
    }

    override fun onDrawFrame(gl: GL10?) {
        nativeRenderFrame()
    }

    private fun launchPackage(pkg: String) {
        val pm = packageManager
        var intent = pm.getLaunchIntentForPackage(pkg)
        if (intent == null) {
            intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LEANBACK_LAUNCHER).setPackage(pkg)
        }
        if (intent == null) {
            intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setPackage(pkg)
        }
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
                dndOn = !dndOn
                try {
                    val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
                    nm.setInterruptionFilter(
                        if (dndOn) NotificationManager.INTERRUPTION_FILTER_NONE else NotificationManager.INTERRUPTION_FILTER_ALL
                    )
                    Toast.makeText(this, if (dndOn) "Do Not Disturb on" else "Do Not Disturb off", Toast.LENGTH_SHORT).show()
                } catch (ignored: Exception) {
                    Toast.makeText(this, "Allow notification policy access in Settings", Toast.LENGTH_LONG).show()
                }
            }
            "__audio__", "__settings__" -> openFireSettings()
            "__sleep__" -> {
                sleepOn = !sleepOn
                Toast.makeText(this, if (sleepOn) "Sleep timer on" else "Sleep timer off", Toast.LENGTH_SHORT).show()
            }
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
            "__hide__", "__close__" -> Unit
            else -> launchPackage(result)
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
