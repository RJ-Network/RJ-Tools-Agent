package local.rjtools.panels

import android.annotation.SuppressLint
import android.app.Activity
import android.app.DownloadManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.graphics.Bitmap
import android.os.Message
import android.provider.OpenableColumns
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResult
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.ByteArrayInputStream
import java.io.File
import org.json.JSONArray
import kotlin.math.roundToInt

@InvokeArg class OpenArgs { lateinit var label: String; lateinit var profile: String; lateinit var url: String }
@InvokeArg class LabelArgs { lateinit var label: String }
@InvokeArg class MoveArgs { lateinit var label: String; var x: Double = 0.0; var y: Double = 0.0 }
@InvokeArg class SizeArgs { lateinit var label: String; var w: Double = 1.0; var h: Double = 1.0 }
@InvokeArg class UrlArgs { lateinit var label: String; lateinit var url: String }
@InvokeArg class EvalArgs { lateinit var label: String; lateinit var js: String }
@InvokeArg class ProfileArgs { lateinit var profile: String }
@InvokeArg class PickArgs { lateinit var dir: String }

/** One WebView per account over the app's own view. Rust decides; this only does what it is told. */
@TauriPlugin
class PanelsPlugin(private val activity: Activity) : Plugin(activity) {
    private val panels = HashMap<String, WebView>()
    /** Panels Rust has shown: hidden while the app is in the background, shown again when it returns. */
    private val shown = HashSet<String>()
    private var ui: WebView? = null
    private val profiles = HashMap<String, String>()
    /** Running downloads: the download manager's id to Rust's. Touched on the UI thread only. */
    private val downloads = HashMap<Long, Long>()

    override fun load(webView: WebView) {
        ui = webView
        val done = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val dm = intent.getLongExtra(DownloadManager.EXTRA_DOWNLOAD_ID, -1)
                val id = downloads.remove(dm) ?: return
                val ok = manager().query(DownloadManager.Query().setFilterById(dm)).use {
                    it.moveToFirst() && it.getInt(it.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS)) == DownloadManager.STATUS_SUCCESSFUL
                }
                Native.downloadEnd(id, ok)
            }
        }
        val filter = IntentFilter(DownloadManager.ACTION_DOWNLOAD_COMPLETE)
        // The system's download service sends this one, so it must be exported.
        if (Build.VERSION.SDK_INT >= 33) activity.registerReceiver(done, filter, Context.RECEIVER_EXPORTED)
        else activity.registerReceiver(done, filter)
    }

    private fun manager() = activity.getSystemService(DownloadManager::class.java)

    /** Rust picks the name and books the download; the system's download manager fetches it with the panel's cookies. */
    private fun download(label: String, view: WebView, url: String, disposition: String?, mime: String?) {
        // With a type, guessFileName swaps the page's own extension for the type's (a .txt sent as octet-stream
        // becomes .bin); the type only names a file that came without one.
        val plain = URLUtil.guessFileName(url, disposition, null)
        val suggested = if (plain.endsWith(".bin")) URLUtil.guessFileName(url, disposition, mime) else plain
        val answer = Native.downloadStart(label, url, suggested) ?: return
        val (id, path) = answer.split('\n', limit = 2)
        val cookies = (if (multi()) profiles[label]?.let { ProfileStore.getInstance().getProfile(it)?.cookieManager } else null)
            ?: CookieManager.getInstance()
        try {
            val request = DownloadManager.Request(Uri.parse(url))
                .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, "RJ Tools/" + File(path).name)
                .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                .addRequestHeader("User-Agent", view.settings.userAgentString)
            mime?.let { request.setMimeType(it) }
            cookies.getCookie(url)?.let { request.addRequestHeader("Cookie", it) }
            downloads[manager().enqueue(request)] = id.toLong()
        } catch (e: Exception) {
            Log.w("rj-panels", e)
            Native.downloadEnd(id.toLong(), false)
        }
    }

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
            view.settings.setSupportMultipleWindows(true) // so a popup comes to onCreateWindow instead of replacing the page
            view.webViewClient = Rules(a.label)
            view.webChromeClient = Popups(a.label, a.profile)
            view.setDownloadListener { url, _, disposition, mime, _ -> download(a.label, view, url, disposition, mime) }
            profiles[a.label] = a.profile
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

    /** Every top-level navigation, redirects included, is asked of Rust first. */
    private class Rules(private val label: String) : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
            request.isForMainFrame && !Native.mayNavigate(label, request.url.toString())

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) = Native.pageLoaded(label, url)
    }

    /**
     * A popup's address is only known once it loads, so it gets a hidden probe view in the same profile that
     * reports the first address to Rust and answers every request itself: nothing reaches the network.
     */
    private inner class Popups(private val label: String, private val profile: String) : WebChromeClient() {
        /** An upload field in the page: the same system picker; the page gets the picked files directly, no copy. */
        override fun onShowFileChooser(view: WebView, callback: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
            try {
                // parseResult reads one file only; several picked at once come in clipData.
                launch(params.createIntent()) { r -> callback.onReceiveValue(if (r.resultCode == Activity.RESULT_OK) picked(r.data).toTypedArray() else null) }
            } catch (e: Exception) {
                Log.w("rj-panels", e)
                callback.onReceiveValue(null) // or the page waits forever and never opens a picker again
            }
            return true
        }

        override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
            val probe = WebView(activity)
            if (multi()) WebViewCompat.setProfile(probe, profile)
            probe.webViewClient = object : WebViewClient() {
                private var told = false

                // Every request of the probe ends here, before the network: the first page address is the offer.
                override fun shouldInterceptRequest(p: WebView, r: WebResourceRequest): WebResourceResponse {
                    if (r.isForMainFrame && !told) {
                        told = true
                        Native.popupAsked(label, r.url.toString())
                        p.post { p.destroy() }
                    }
                    return WebResourceResponse("text/plain", "utf-8", ByteArrayInputStream(ByteArray(0)))
                }
            }
            probe.postDelayed({ probe.destroy() }, 10_000) // a popup that never navigates (written by script)
            (resultMsg.obj as WebView.WebViewTransport).webView = probe
            resultMsg.sendToTarget()
            return true
        }
    }

    @Command
    fun show(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) { panel(a.label).apply { onResume(); visibility = View.VISIBLE }; shown.add(a.label); null }
    }

    // GONE alone leaves the page drawing at full speed (and "visible" to itself); paused, it stops drawing.
    @Command
    fun hide(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) { panel(a.label).apply { visibility = View.GONE; onPause() }; shown.remove(a.label); null }
    }

    @Command
    fun close(invoke: Invoke) {
        val a = invoke.parseArgs(LabelArgs::class.java)
        onUi(invoke) {
            panels.remove(a.label)?.let { content().removeView(it); it.destroy() }
            shown.remove(a.label)
            boxes.remove(a.label)
            profiles.remove(a.label)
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
        onUi(invoke) { panel(a.label).onPause(); null } // with the view hidden: it stops drawing, timers slow, JS still runs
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
    fun openDownloads(invoke: Invoke) {
        onUi(invoke) { activity.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)); null }
    }

    @Command
    fun multiProfile(invoke: Invoke) {
        onUi(invoke) { JSObject().apply { put("value", multi()) } }
    }

    private var launches = 0

    /** Opens a system screen and hands its result to `done` once; unlike registerForActivityResult, works at any time. */
    private fun launch(intent: Intent, done: (ActivityResult) -> Unit) {
        var launcher: ActivityResultLauncher<Intent>? = null
        launcher = (activity as ComponentActivity).activityResultRegistry
            .register("rj-panels-${launches++}", ActivityResultContracts.StartActivityForResult()) { r -> launcher?.unregister(); done(r) }
        launcher.launch(intent)
    }

    /** The files a picker returned: several in clipData, one in data. */
    private fun picked(data: Intent?): List<Uri> {
        val clips = data?.clipData ?: return listOfNotNull(data?.data)
        return (0 until clips.itemCount).map { clips.getItemAt(it).uri }
    }

    /** A copy of `uri` in `dir`, under its shown name made safe and free. Other apps' files are only lent to us. */
    private fun copy(uri: Uri, dir: File): File {
        val shown = activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "berkas"
        val clean = shown.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_").trimStart('.').take(120).ifEmpty { "berkas" }
        val stem = clean.substringBeforeLast('.', clean)
        val ext = clean.substringAfterLast('.', "").let { if (it.isEmpty()) "" else ".$it" }
        var target = File(dir, clean)
        var n = 2
        while (target.exists()) target = File(dir, "$stem (${n++})$ext")
        activity.contentResolver.openInputStream(uri)!!.use { input -> target.outputStream().use { input.copyTo(it) } }
        return target
    }

    /** Impor in Bahan: the system picker, then copies in `dir`. Cancelled: an empty list. */
    @Command
    fun pickFiles(invoke: Invoke) {
        val a = invoke.parseArgs(PickArgs::class.java)
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        activity.runOnUiThread {
            try {
                launch(intent) { r ->
                    val uris = picked(r.data)
                    Thread { // a big file takes a while to copy
                        try {
                            invoke.resolve(JSObject().apply { put("value", JSONArray(uris.map { copy(it, File(a.dir)).absolutePath })) })
                        } catch (e: Exception) {
                            Log.w("rj-panels", e)
                            invoke.reject("Berkas tidak bisa disalin: ${e.message}")
                        }
                    }.start()
                }
            } catch (e: Exception) {
                invoke.reject(e.message ?: e.toString())
            }
        }
    }

    override fun onPause() {
        activity.runOnUiThread { shown.forEach { panels[it]?.visibility = View.GONE } }
    }

    override fun onResume() {
        activity.runOnUiThread { shown.forEach { panels[it]?.visibility = View.VISIBLE } }
    }
}
