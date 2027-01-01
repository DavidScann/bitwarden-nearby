package local.nearby.approve

import android.app.Activity
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** A heading, some text and a column of buttons. */
class Screen(private val activity: Activity) {
    private val content = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER_VERTICAL
    }
    val root = ScrollView(activity).apply {
        isFillViewport = true
        addView(content)
        setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            val edge = dp(24)
            view.setPadding(bars.left + edge, bars.top + edge, bars.right + edge, bars.bottom + edge)
            insets
        }
    }

    private fun dp(n: Int) = (n * activity.resources.displayMetrics.density).toInt()

    private fun text(content: String, size: Float) = TextView(activity).apply {
        text = content
        textSize = size
        setPadding(0, 0, 0, dp(16))
    }

    fun show(title: String, detail: String, vararg buttons: Pair<String, () -> Unit>) {
        content.removeAllViews()
        content.addView(text(title, 26f).apply { isAccessibilityHeading = true })
        content.addView(text(detail, 16f))
        for ((label, action) in buttons) {
            content.addView(
                Button(activity).apply {
                    text = label
                    isAllCaps = false
                    minHeight = dp(56)
                    setOnClickListener { action() }
                },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                    .apply { topMargin = dp(8) },
            )
        }
    }

    fun note(message: String) {
        content.addView(text(message, 16f).apply { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE })
    }
}
