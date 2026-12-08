//! The panel plugin's questions to Rust, asked from Kotlin on the Android UI thread and answered at once.
//! Each answer uses the same rules as the PC (`panels::may_navigate` and the rest). None of them may call the
//! plugin back: it waits for that same UI thread.

use crate::panels::{self, lock, Shared};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager, Url};

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Called once the app's state is managed; before that every question gets the safe answer.
pub fn set_app(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// The app, the account that owns the panel `label`, and `url`; `None` when any is missing or unreadable.
fn ask(env: &mut JNIEnv, label: &JString, url: &JString) -> Option<(&'static AppHandle, String, Url)> {
    let app = APP.get()?;
    let label: String = env.get_string(label).ok()?.into();
    let url = Url::parse(&String::from(env.get_string(url).ok()?)).ok()?;
    let account = lock(&app.state::<Shared>().live).panels.iter().find(|(_, p)| p.label == label).map(|(id, _)| id.clone())?;
    Some((app, account, url))
}

#[no_mangle]
pub extern "system" fn Java_local_rjtools_panels_Native_mayNavigate(mut env: JNIEnv, _: JClass, label: JString, url: JString) -> jboolean {
    match ask(&mut env, &label, &url) {
        Some((app, account, url)) if panels::may_navigate(app, &account, &url) => JNI_TRUE,
        _ => JNI_FALSE, // fail closed: a panel the app does not know, or an address it cannot read
    }
}

#[no_mangle]
pub extern "system" fn Java_local_rjtools_panels_Native_pageLoaded(mut env: JNIEnv, _: JClass, label: JString, url: JString) {
    if let Some((app, account, url)) = ask(&mut env, &label, &url) {
        panels::page_loaded(app, &account, &url);
    }
}

#[no_mangle]
pub extern "system" fn Java_local_rjtools_panels_Native_popupAsked(mut env: JNIEnv, _: JClass, label: JString, url: JString) {
    if let Some((app, account, url)) = ask(&mut env, &label, &url) {
        panels::popup_asked(app, &account, &url);
    }
}
