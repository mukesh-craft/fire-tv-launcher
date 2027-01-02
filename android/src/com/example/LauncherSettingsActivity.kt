package com.example.firetvlauncher

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.StateListDrawable
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.util.TypedValue
import android.view.KeyEvent
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import kotlin.math.roundToInt

class LauncherSettingsActivity : Activity() {
    internal enum class Page(val title: String, val description: String) {
        NETWORK("Network", "Wi-Fi and connection settings"),
        DISPLAY("Display", "Picture, resolution and screen settings"),
        AUDIO("Sound", "Media volume and audio output"),
        APPS("Applications", "Installed apps and app settings"),
        REMOTES("Remotes & Bluetooth", "Controllers, headphones and accessories"),
        EQUIPMENT("Equipment Control", "TV, receiver and soundbar controls"),
        LIVE("Live TV", "Channels, sources and the program guide"),
        ACCOUNT("Account & Profiles", "Amazon account, profiles and parental controls"),
        PREFERENCES("Preferences", "Language, date, time and keyboard"),
        NOTIFICATIONS("Notifications", "Do Not Disturb and notification settings"),
        ACCESSIBILITY("Accessibility", "Captions and accessibility features"),
        DEVICE("My Fire TV", "Device information, storage and updates"),
        LAUNCHER("Launcher", "Home screen preferences"),
        SYSTEM("Fire TV Settings", "Browse all settings available on this device"),
    }

    private val audio by lazy { getSystemService(Context.AUDIO_SERVICE) as AudioManager }
    private val preferences by lazy { getSharedPreferences(FireTvSettings.PREFS, MODE_PRIVATE) }
    private val categories = mutableListOf<Button>()
    private val actions = mutableListOf<Button>()
    private lateinit var detailScroll: ScrollView
    private lateinit var detail: LinearLayout
    private var scale = 1f
    private var page = Page.NETWORK
    private var liveText: TextView? = null
    private var liveValue: (() -> String)? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN, WindowManager.LayoutParams.FLAG_FULLSCREEN)
        window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or
            View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_FULLSCREEN
        volumeControlStream = AudioManager.STREAM_MUSIC
        scale = minOf(resources.displayMetrics.widthPixels / 1280f, resources.displayMetrics.heightPixels / 720f)
        val initial = savedInstanceState?.getString("page") ?: intent.getStringExtra(EXTRA_PAGE)
        page = Page.entries.firstOrNull { it.name == initial } ?: Page.NETWORK

        val root = column().apply {
            setPadding(px(54), px(40), px(54), px(40))
            background = GradientDrawable(
                GradientDrawable.Orientation.TL_BR, LauncherTheme.backdrop()
            )
        }
        root.addView(text("Settings", 38, bold = true))
        val panes = LinearLayout(this)
        root.addView(panes, LinearLayout.LayoutParams(-1, 0, 1f).apply { topMargin = px(16) })
        val sidebar = scroll()
        val list = column().apply { setPadding(px(6), px(6), px(6), px(6)) }
        sidebar.addView(list)
        panes.addView(sidebar, LinearLayout.LayoutParams(px(340), -1).apply { marginEnd = px(20) })
        detailScroll = scroll().apply { background = surface(LauncherTheme.PANEL, 24) }
        detail = column().apply { setPadding(px(26), px(20), px(26), px(20)) }
        detailScroll.addView(detail)
        panes.addView(detailScroll, LinearLayout.LayoutParams(0, -1, 1f))
        root.addView(text("Right or Select: Open   •   Left: Categories   •   Back: Launcher", 15, secondary = true).apply {
            setPadding(0, px(12), 0, 0)
        })
        for (entry in Page.entries) {
            categories += button(list, entry.title) { select(entry, enter = true) }
        }
        setContentView(root)
        select(page)
        val restoredAction = savedInstanceState?.getInt("action", -1) ?: -1
        (actions.getOrNull(restoredAction) ?: categories[page.ordinal]).requestFocus()
    }

    override fun onResume() {
        super.onResume()
        refreshValue()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString("page", page.name)
        outState.putInt("action", focusIndex(actions))
    }

    private fun focusIndex(rows: List<Button>) =
        (currentFocus as? Button)?.let { rows.indexOf(it) } ?: -1

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val category = focusIndex(categories)
        val action = focusIndex(actions)
        when (event.keyCode) {
            KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN -> {
                val rows = if (category >= 0) categories else actions
                val index = if (category >= 0) category else action
                if (index < 0) return super.dispatchKeyEvent(event)
                if (event.action == KeyEvent.ACTION_DOWN) {
                    val step = if (event.keyCode == KeyEvent.KEYCODE_DPAD_DOWN) 1 else -1
                    rows.getOrNull(index + step)?.requestFocus()
                }
                return true
            }
            KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT -> {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                    if (event.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT && category >= 0) {
                        select(Page.entries[category], enter = true)
                    } else if (event.keyCode == KeyEvent.KEYCODE_DPAD_LEFT && action >= 0) {
                        categories[page.ordinal].requestFocus()
                    }
                }
                return true
            }
            KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER, KeyEvent.KEYCODE_BUTTON_A -> {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                    currentFocus?.performClick()
                }
                return true
            }
            KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_SETTINGS, KeyEvent.KEYCODE_SEARCH -> {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) finish()
                return true
            }
            KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_VOLUME_MUTE -> {
                val handled = super.dispatchKeyEvent(event)
                if (event.action == KeyEvent.ACTION_UP && page == Page.AUDIO) refreshValue()
                return handled
            }
        }
        return super.dispatchKeyEvent(event)
    }

    private fun select(entry: Page, enter: Boolean = false) {
        page = entry
        categories.forEachIndexed { index, button -> button.isActivated = index == page.ordinal }
        actions.clear()
        liveText = null
        liveValue = null
        detail.removeAllViews()
        detailScroll.scrollTo(0, 0)
        detail.addView(text(entry.title, 29, bold = true))
        detail.addView(text(entry.description, 17, secondary = true).apply { setPadding(0, px(5), 0, px(12)) })

        when (entry) {
            Page.NETWORK -> systemRow("Wi-Fi settings", Settings.ACTION_WIFI_SETTINGS, "Network")
            Page.DISPLAY -> systemRow("Display settings", Settings.ACTION_DISPLAY_SETTINGS, "Display & Sounds")
            Page.AUDIO -> {
                status {
                    if (audio.isVolumeFixed) "Media volume is controlled by the TV or receiver"
                    else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && audio.isStreamMute(AudioManager.STREAM_MUSIC)) {
                        "Media volume: Muted"
                    } else "Media volume: ${audio.getStreamVolume(AudioManager.STREAM_MUSIC)} / ${audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC)}"
                }
                if (!audio.isVolumeFixed) {
                    row("Increase media volume") { adjustVolume(AudioManager.ADJUST_RAISE) }
                    row("Decrease media volume") { adjustVolume(AudioManager.ADJUST_LOWER) }
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                        row("Mute or unmute media") { adjustVolume(AudioManager.ADJUST_TOGGLE_MUTE) }
                    }
                }
                systemRow("System sound settings", Settings.ACTION_SOUND_SETTINGS, "Display & Sounds")
            }
            Page.APPS -> systemRow("Manage installed applications", Settings.ACTION_MANAGE_APPLICATIONS_SETTINGS, "Applications")
            Page.REMOTES -> systemRow("Pair and manage accessories", Settings.ACTION_BLUETOOTH_SETTINGS, "Controllers & Bluetooth Devices")
            Page.EQUIPMENT -> systemRow("Equipment setup and HDMI-CEC", section = "Equipment Control or Display & Sounds")
            Page.LIVE -> systemRow("Live TV settings", section = "Live TV")
            Page.ACCOUNT -> {
                systemRow("Amazon account and profiles", section = "Account & Profile Settings")
                systemRow("Parental controls", section = "Preferences")
            }
            Page.PREFERENCES -> {
                systemRow("Language", Settings.ACTION_LOCALE_SETTINGS, "Preferences")
                systemRow("Date, time and time zone", Settings.ACTION_DATE_SETTINGS, "Preferences")
                systemRow("Keyboard and input methods", Settings.ACTION_INPUT_METHOD_SETTINGS, "Preferences")
                systemRow("Other Fire TV preferences", section = "Preferences")
            }
            Page.NOTIFICATIONS -> {
                status {
                    when (FireTvSettings.dndState(this)) {
                        FireTvSettings.DndState.OFF -> "Do Not Disturb: Off"
                        FireTvSettings.DndState.UNAVAILABLE -> "Do Not Disturb: Unavailable"
                        FireTvSettings.DndState.ON -> "Do Not Disturb: On"
                    }
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                    row("Toggle Do Not Disturb") { FireTvSettings.toggleDnd(this) }
                }
                systemRow("System notification preferences", section = "Preferences")
            }
            Page.ACCESSIBILITY -> {
                systemRow("Accessibility settings", Settings.ACTION_ACCESSIBILITY_SETTINGS, "Accessibility")
                systemRow("Captions", Settings.ACTION_CAPTIONING_SETTINGS, "Accessibility")
            }
            Page.DEVICE -> {
                systemRow("About this device", Settings.ACTION_DEVICE_INFO_SETTINGS, "My Fire TV")
                systemRow("Internal storage", Settings.ACTION_INTERNAL_STORAGE_SETTINGS, "My Fire TV")
                systemRow("Updates, restart and reset", section = "My Fire TV")
            }
            Page.LAUNCHER -> {
                status {
                    val clock = if (preferences.getBoolean(FireTvSettings.CLOCK_24H, false)) "24-hour" else "12-hour"
                    val surface = if (preferences.getBoolean(FireTvSettings.REDUCE_TRANSPARENCY, false)) "Opaque" else "Liquid"
                    "Home clock: $clock  •  Launcher material: $surface"
                }
                row("Toggle reduced transparency") {
                    val current = preferences.getBoolean(FireTvSettings.REDUCE_TRANSPARENCY, false)
                    preferences.edit().putBoolean(FireTvSettings.REDUCE_TRANSPARENCY, !current).apply()
                }
                row("Switch Home clock format") {
                    val current = preferences.getBoolean(FireTvSettings.CLOCK_24H, false)
                    preferences.edit().putBoolean(FireTvSettings.CLOCK_24H, !current).apply()
                }
                row("Restore hidden apps") {
                    val hadHidden = !preferences.getStringSet(FireTvSettings.HIDDEN_APPS, emptySet()).isNullOrEmpty()
                    preferences.edit().remove(FireTvSettings.HIDDEN_APPS).apply()
                    notify(if (hadHidden) "Hidden apps restored" else "No hidden apps to restore")
                }
            }
            Page.SYSTEM -> systemRow("Open Fire TV Settings")
        }
        if (enter) actions.firstOrNull()?.requestFocus()
    }

    private fun adjustVolume(direction: Int) {
        try {
            audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, direction, 0)
        } catch (_: SecurityException) {
            notify("This device or audio output controls media volume")
        }
    }

    private fun notify(message: String) = Toast.makeText(this, message, Toast.LENGTH_SHORT).show()

    private fun status(value: () -> String) {
        liveValue = value
        liveText = text(value(), 17, bold = true).also { detail.addView(it) }
    }

    private fun refreshValue() {
        liveText?.text = liveValue?.invoke()
    }

    private fun systemRow(label: String, action: String? = null, section: String? = null) {
        row("$label  ›") { FireTvSettings.open(this, action, section) }
    }

    private fun row(label: String, click: () -> Unit) {
        actions += button(detail, label) {
            click()
            refreshValue()
        }
    }

    private fun button(parent: LinearLayout, label: String, click: () -> Unit): Button = Button(this).apply {
        text = label
        setAllCaps(false)
        typeface = LauncherTheme.medium
        textAlignment = View.TEXT_ALIGNMENT_VIEW_START
        gravity = android.view.Gravity.CENTER_VERTICAL or android.view.Gravity.START
        setTextSize(TypedValue.COMPLEX_UNIT_PX, px(19).toFloat())
        setTextColor(ColorStateList(
            arrayOf(intArrayOf(android.R.attr.state_focused), intArrayOf()),
            intArrayOf(LauncherTheme.FOCUS_INK, Color.WHITE)
        ))
        background = StateListDrawable().apply {
            addState(intArrayOf(android.R.attr.state_focused), surface(LauncherTheme.FOCUS, 13))
            addState(intArrayOf(android.R.attr.state_activated), surface(LauncherTheme.ACTIVE, 13))
            addState(intArrayOf(), surface(LauncherTheme.ROW, 13))
        }
        setPadding(px(16), px(8), px(16), px(8))
        minHeight = px(48)
        minimumHeight = px(48)
        stateListAnimator = null
        setOnFocusChangeListener { view, focused ->
            val scale = if (focused) 1.018f else 1f
            view.animate().scaleX(scale).scaleY(scale).setDuration(130).start()
        }
        setOnClickListener { click() }
        parent.addView(this, LinearLayout.LayoutParams(-1, -2).apply { topMargin = px(6) })
    }

    private fun text(value: String, size: Int, bold: Boolean = false, secondary: Boolean = false) =
        TextView(this).apply {
            text = value
            setTextSize(TypedValue.COMPLEX_UNIT_PX, px(size).toFloat())
            setTextColor(if (secondary) LauncherTheme.SECONDARY else Color.WHITE)
            typeface = Typeface.create("sans-serif", if (bold) Typeface.BOLD else Typeface.NORMAL)
        }

    private fun column() = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
    private fun scroll() = ScrollView(this).apply {
        isFocusable = false
        descendantFocusability = ScrollView.FOCUS_AFTER_DESCENDANTS
    }
    private fun surface(color: Int, radius: Int) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = px(radius).toFloat()
    }
    private fun px(value: Int) = (value * scale).roundToInt()

    companion object {
        private const val EXTRA_PAGE = "settings_page"
        internal fun open(from: Activity, page: Page = Page.NETWORK) {
            from.startActivity(Intent(from, LauncherSettingsActivity::class.java).putExtra(EXTRA_PAGE, page.name))
        }
    }
}
