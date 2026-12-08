// The Android library is a Gradle project the app's build includes; nothing else needs building here.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("android");
        println!("cargo:android_library_path={}", dir.display());
    }
}
