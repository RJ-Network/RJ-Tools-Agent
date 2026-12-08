package local.rjtools.panels

/** Questions to the app's Rust code (`app/src/android_jni.rs`), which decides with the same rules as the PC. */
object Native {
    /** May the panel `label` go to `url`? A blocked address is told to the user. */
    @JvmStatic external fun mayNavigate(label: String, url: String): Boolean
    @JvmStatic external fun pageLoaded(label: String, url: String)
    /** The page asked for a popup; none opens, an http(s) one becomes an offer. */
    @JvmStatic external fun popupAsked(label: String, url: String)
}
