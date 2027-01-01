package com.example.firetvlauncher

import android.app.Activity
import android.content.Intent
import android.opengl.GLSurfaceView
import android.os.Bundle
import android.view.KeyEvent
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

    private lateinit var glView: GLSurfaceView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        glView = GLSurfaceView(this)
        glView.setEGLContextClientVersion(2)
        glView.setRenderer(this)
        glView.renderMode = GLSurfaceView.RENDERMODE_CONTINUOUSLY
        setContentView(glView)
        Thread {
            try {
                val apps = AppQuery.getApps(this)
                nativeSetApps(apps)
            } catch (ignored: Exception) {
            }
        }.start()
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

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val direction = when (keyCode) {
            KeyEvent.KEYCODE_DPAD_UP -> 0
            KeyEvent.KEYCODE_DPAD_DOWN -> 1
            KeyEvent.KEYCODE_DPAD_LEFT -> 2
            KeyEvent.KEYCODE_DPAD_RIGHT -> 3
            KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> 4
            else -> return super.onKeyDown(keyCode, event)
        }
        val pressed = event.action == KeyEvent.ACTION_DOWN
        val pkg = nativeOnDpad(direction, pressed)
        if (pressed && pkg != null) {
            packageManager.getLaunchIntentForPackage(pkg)?.let { intent ->
                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                startActivity(intent)
            }
        }
        return true
    }
}
