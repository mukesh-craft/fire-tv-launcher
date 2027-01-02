package com.example.firetvlauncher

import android.graphics.Typeface

internal object LauncherTheme {
    val FOCUS = 0xfff5faff.toInt()
    val FOCUS_INK = 0xff0c1929.toInt()
    val SECONDARY = 0xffd3e1f5.toInt()
    val ACTIVE = 0xff31465f.toInt()
    val PANEL = 0xff162133.toInt()
    val ROW = 0xff233149.toInt()
    val medium: Typeface by lazy { Typeface.create("sans-serif-medium", Typeface.NORMAL) }

    fun backdrop() = intArrayOf(0xff213744.toInt(), PANEL, 0xff070b14.toInt())
}
