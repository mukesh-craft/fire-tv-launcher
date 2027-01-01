package com.example.firetvlauncher

import android.app.Activity
import android.content.Intent
import android.graphics.Canvas
import android.opengl.GLSurfaceView
import android.view.KeyEvent
import android.view.View
import android.view.Window
import android.view.WindowManager
import javax.microedition.khronos.egl.EGL
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.egl.EGLContext
import javax.microedition.khronos.egl.EGLDisplay
import javax.microedition.khronos.egl.EGLSurface
import java.lang.Class
import java.lang.reflect.Method

class GLSurfaceViewActivity : Activity() {
    private var glView: GLSurfaceView? = null
    private var eglContext: EGLContext? = null
    private var surfaceChanged = false

    companion object {
        private var glSurfaceView: GLSurfaceView? = null
        private var eglCtx: EGLContext? = null

        fun loadApp(context: android.content.Context) {
            // Load Rust library "fire_tv_launcher"
            System.loadLibrary("fire_tv_launcher")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val view = GLSurfaceView(this)
        view.setZOrderMediaOverlay(true)
        view.setZOrderOnTop(true)
        view.setShowWhenLocked(true)
        glView = view
        // Initialize EGL
        val eglDisplay = eglGetDisplay()
        if (eglDisplay != EGL_NO_DISPLAY) {
            val eglConfig = eglChooseConfig(eglDisplay, eglCreateConfig(), 1, IntArray(1), 0, 0)
            if (eglConfig != null) {
                eglCtx = eglCreateContext(eglDisplay, eglConfig, null, 0, 0)
            }
        }
        // Load apps on a background thread
        Thread {
            val apps = AppQuery.getApps(this)
            // Pass to nativeSetApps via JNI
            val env = getSystemService(android.content.Context.JNIEnv) as android.os.IBinder
            // Placeholder: call nativeSetApps through JNI
            // Real code would use JNIEnv to invoke Java_com_example_GLSurfaceViewActivity_nativeSetApps
        }.start()
    }

    override fun onSurfaceChanged(holder: SurfaceHolder?, format: Int, width: Int, height: Int) {
        val surface = holder?.surfaceView?.holder?.surface ?: return
        if (eglCtx != null) {
            glViewport(0, 0, width, height)
            // Call nativeOnResize via JNI
        }
    }

    override fun onDrawFrame(l: Double) {
        // Call nativeRenderFrame via JNI
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        // Handle D-pad keys via nativeOnDpad
        return false
    }
}
