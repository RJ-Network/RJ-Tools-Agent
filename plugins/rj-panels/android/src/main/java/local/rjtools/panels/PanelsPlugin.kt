package local.rjtools.panels

import android.annotation.SuppressLint
import android.app.Activity
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import kotlin.math.roundToInt

@InvokeArg class OpenArgs { lateinit var label: String; lateinit var profile: String; lateinit var url: String }
@InvokeArg class LabelArgs { lateinit var label: String }
@InvokeArg class MoveArgs { lateinit var label: String; var x: Double = 0.0; var y: Double = 0.0 }
@InvokeArg class SizeArgs { lateinit var label: String; var w: Double = 1.0; var h: Double = 1.0 }
@InvokeArg class UrlArgs { lateinit var label: String; lateinit var url: String }
@InvokeArg class EvalArgs { lateinit var label: String; lateinit var js: String }
@InvokeArg class ProfileArgs { lateinit var profile: String }

/** One WebView per account over the app's own view. Rust decides; this only does what it is told. */
@TauriPlugin
class PanelsPlugin(private val activity: Activity) : Plugin(activity) {
    private val panels = HashMap<String, WebView>()
    /** Panels Rust has shown: hidden while the app is in the background, shown again when it returns. */
    private val shown = HashSet<String>()
    private var ui: WebView? = null

    override fun load(webView: WebView) { ui = webView }

    // Commands arrive on Rust's thread; views may only be touched on the UI thread.
    private fun onUi(invoke: Invoke, work: () -> JSObject?) = activity.runOnUiThread {
        try { invoke.resolve(work()) } catch (e: Exception) { Log.w("rj-panels", e); invoke.reject(e.message ?: e.toString()) }
    }

    private fun panel(label: String) = panels[label] ?: throw IllegalStateException("Panel tidak ada.")
    private fun content(): ViewGroup = activity.findViewById(android.R.id.content)
    private fun multi() = WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)

    @SuppressLint("SetJavaScriptEnabled")
    @Command
    fun open(invoke: Invoke) {
        val a = invoke.parseArgs(OpenArgs::class.java)
        onUi(invoke) {
            if (panels.containsKey(a.label)) return@onUi null
            val view = WebView(activity)
            if (multi()) {
                // The profile must be set before the view does anything else.
                ProfileStore.getInstance().getOrCreateProfile(a.profile)
                WebViewCompat.setProfile(view, a.profile)
            }
            view.settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                allowFileAccess = false
                allowContentAccess = false
                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            }
            view.webViewClient = WebViewClient()
            view.visibility = View.GONE
            content().addView(view, FrameLayout.LayoutParams(1, 1))
            panels[a.label] = view
            view.loadUrl(a.url)
            null
        }
    }

    /** Where Rust put each panel, in CSS pixels of the app's page: x, y, width, height. */
    private val boxes = HashMap<String, DoubleArray>()

    private fun place(label: String) {
        val view = panel(label)
        val b = boxes.getOrPut(label) { doubleArrayOf(0.0, 0.0, 1.0, 1.0) }
        // The page starts where the app's WebView does; a CSS pixel is `density` device pixels.
        val d = activity.resources.displayMetrics.density
        val page = IntArray(2)
        val base = IntArray(2)
        (ui ?: content()).getLocationInWindow(page)
        content().getLocationInWindow(base)
        val box = FrameLayout.LayoutParams((b[2] * d).roundToInt(), (b[3] * d).roundToInt())
        box.leftMargin = page[0] - base[0] + (b[0] * d).roundToInt()
        box.topMargin = page[1] - base[1] + (b[1] * d).roundToInt()
        view.layoutParams = box
    }

    @Command
    fun move(invoke: Invoke) {
        val a = invoke.parseArgs(MoveArgs::class.java)
        onUi(invoke) {
            val b = boxes.getOrPut(a.label) { doubleArrayOf(0.0, 0.0, 1.0, 1.0) }
            b[0] = a.x; b[1] = a.y
            place(a.label)
            null
        }
    }

    @Command
    fun resize(invoke: Invoke) {
        val a = invoke.parseArgs(SizeArgs::class.java)
        onUi(invoke) {
            val b = boxes.getOrPut(a.label) { doubleArrayOf(0.0, 0.0, 1.0, 1.0) }
            b[2] = a.w; b[3] = a.h
            place(a.label)
            null
        }
    }

    @Command
    fun show(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) { panel(a.label).visibility = View.VISIBLE; shown.add(a.label); null }
    }

    @Command
    fun hide(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) { panel(a.label).visibility = View.GONE; shown.remove(a.label); null }
    }

    @Command
    fun close(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) {
            panels.remove(a.label)?.let { content().removeView(it); it.destroy() }
            shown.remove(a.label)
            boxes.remove(a.label)
            null
        }
    }

    @Command
    fun navigate(invoke: Invoke) {
        val a = invoke.parseArgs(UrlArgs::class.java)
        onUi(invoke) { panel(a.label).loadUrl(a.url); null }
    }

    @Command
    fun reload(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) { panel(a.label).reload(); null }
    }

    @Command
    fun pause(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) { panel(a.label).onPause(); null }
    }

    @Command
    fun resume(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) { panel(a.label).onResume(); null }
    }

    @Command
    fun evaluate(invoke: Invoke) {
        val a = invoke.parseArgs(EvalArgs::class.java)
        activity.runOnUiThread {
            try {
                panel(a.label).evaluateJavascript(a.js) { r -> invoke.resolve(JSObject().apply { put("value", r ?: "null") }) }
            } catch (e: Exception) {
                invoke.reject(e.message ?: e.toString())
            }
        }
    }

    /**
     * Deletes a profile when the WebView lets it go. One that was loaded in this run stays "in use" until the
     * app restarts, so its cookies and web storage are wiped now and `deleted: false` keeps it queued.
     */
    @Command
    fun removeProfile(invoke: Invoke) {
        val a = invoke.parseArgs(ProfileArgs::class.java)
        onUi(invoke) {
            var deleted = true
            if (multi()) {
                val store = ProfileStore.getInstance()
                // Not getProfile first: that loads the profile, and a loaded one counts as in use.
                if (store.allProfileNames.contains(a.profile)) {
                    try {
                        store.deleteProfile(a.profile)
                    } catch (e: IllegalStateException) {
                        val profile = store.getProfile(a.profile)!!
                        profile.cookieManager.removeAllCookies(null)
                        profile.webStorage.deleteAllData()
                        deleted = false
                    }
                }
            } else {
                // shortcut: without profiles the one panel shares the default store; only its cookies are cleared,
                // because wiping web storage would wipe the app's own page too. Upgrade: none, phones get MULTI_PROFILE.
                CookieManager.getInstance().removeAllCookies(null)
            }
            JSObject().apply { put("value", deleted) }
        }
    }

    @Command
    fun multiProfile(invoke: Invoke) {
        onUi(invoke) { JSObject().apply { put("value", multi()) } }
    }

    @Command
    fun pickFiles(invoke: Invoke) {
        invoke.reject("Belum tersedia di Android.")
    }

    override fun onPause() {
        activity.runOnUiThread { shown.forEach { panels[it]?.visibility = View.GONE } }
    }

    override fun onResume() {
        activity.runOnUiThread { shown.forEach { panels[it]?.visibility = View.VISIBLE } }
    }
}
