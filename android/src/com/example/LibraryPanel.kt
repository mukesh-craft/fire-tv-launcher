package com.example.firetvlauncher

import android.app.Dialog
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.StateListDrawable
import android.text.Editable
import android.text.InputFilter
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.view.inputmethod.EditorInfo
import android.widget.ArrayAdapter
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import kotlin.math.roundToInt

/** A single remote-friendly sheet. ListView recycles rows even for a large library. */
internal class LibraryPanel(private val host: GLSurfaceViewActivity) {
    private var current: Dialog? = null
    private val metrics = host.resources.displayMetrics
    private fun px(n: Int) = (n * minOf(metrics.widthPixels / 1280f, metrics.heightPixels / 720f)).roundToInt()
    private fun surface(color: Int) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = px(14).toFloat()
    }

    fun close() {
        current?.dismiss()
        current = null
    }

    fun show(
        heading: String, items: List<String>, input: String? = null,
        filter: ((String) -> List<String>)? = null,
        selection: Int = -1, back: (() -> Unit)? = null,
        choose: (Int, String) -> Unit
    ) {
        close()
        val dialog = Dialog(host, android.R.style.Theme_Material_Dialog_NoActionBar)
        current = dialog
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
        val body = LinearLayout(host).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(px(22), px(20), px(22), px(20))
            background = GradientDrawable(GradientDrawable.Orientation.TL_BR,
                LauncherTheme.backdrop()).apply {
                cornerRadius = px(24).toFloat()
            }
        }
        body.addView(TextView(host).apply {
            text = heading
            typeface = LauncherTheme.medium
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_PX, px(28).toFloat())
            maxLines = 2
            ellipsize = android.text.TextUtils.TruncateAt.END
            setPadding(px(12), 0, px(12), px(12))
        })
        val field = input?.let {
            EditText(host).apply {
                setSingleLine(true)
                setTextColor(Color.WHITE)
                setHintTextColor(LauncherTheme.SECONDARY)
                setTextSize(TypedValue.COMPLEX_UNIT_PX, px(21).toFloat())
                filters = arrayOf(InputFilter.LengthFilter(if (filter == null) 48 else 64))
                hint = if (filter == null) "Clear to reset" else "Name or package"
                setText(it)
                setSelection(length())
                imeOptions = EditorInfo.IME_ACTION_DONE
                body.addView(this)
            }
        }
        val rows = object : ArrayAdapter<String>(host, android.R.layout.simple_list_item_1, items.toMutableList()) {
            override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                val row = super.getView(position, convertView, parent) as TextView
                if (convertView == null) {
                    row.typeface = LauncherTheme.medium
                    row.setTextSize(TypedValue.COMPLEX_UNIT_PX, px(20).toFloat())
                    row.setPadding(px(18), 0, px(18), 0)
                    row.setSingleLine(true)
                    row.ellipsize = android.text.TextUtils.TruncateAt.END
                    row.layoutParams = android.widget.AbsListView.LayoutParams(-1, px(54))
                    val selected = intArrayOf(android.R.attr.state_selected)
                    row.background = StateListDrawable().apply {
                        addState(selected, surface(LauncherTheme.FOCUS))
                        addState(intArrayOf(), surface(LauncherTheme.ROW))
                    }
                    row.setTextColor(ColorStateList(arrayOf(selected, intArrayOf()), intArrayOf(LauncherTheme.FOCUS_INK, Color.WHITE)))
                }
                return row
            }
        }
        val empty = TextView(host).apply {
            text = if (filter == null) "No apps here yet" else "No matching apps"
            setTextColor(Color.WHITE)
            setPadding(px(14), px(20), 0, px(20))
            body.addView(this)
        }
        val list = ListView(host).apply {
            dividerHeight = px(5)
            setSelector(android.R.color.transparent)
            emptyView = empty
            this.adapter = rows
            setOnItemClickListener { _, _, index, _ ->
                close()
                choose(index, field?.text?.toString().orEmpty())
            }
        }
        body.addView(list, LinearLayout.LayoutParams(-1, -2))
        field?.setOnEditorActionListener { _, action, _ ->
            if (action != EditorInfo.IME_ACTION_DONE) false else {
                list.requestFocus()
                false // let the IME dismiss
            }
        }
        if (filter != null) field?.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
            override fun afterTextChanged(s: Editable?) {
                rows.setNotifyOnChange(false)
                rows.clear()
                rows.addAll(filter(s.toString()))
                rows.notifyDataSetChanged()
                list.setSelection(0)
            }
        })
        dialog.setOnCancelListener {
            if (current === dialog) {
                current = null
                back?.invoke()
            }
        }
        dialog.setOnDismissListener { if (current === dialog) current = null }
        dialog.setContentView(body)
        dialog.window?.setBackgroundDrawableResource(android.R.color.transparent)
        dialog.show()
        dialog.window?.setLayout(px(610), ViewGroup.LayoutParams.WRAP_CONTENT)
        if (selection >= 0 && rows.count > 0) {
            list.requestFocus()
            list.setSelection(selection.coerceAtMost(rows.count - 1))
        } else {
            (field ?: list).requestFocus()
        }
    }
}
