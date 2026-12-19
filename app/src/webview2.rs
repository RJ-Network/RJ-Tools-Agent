//! The few WebView2 calls Tauri does not expose. All COM and `unsafe` code of the app lives here
//! (the single-instance check in main.rs is the only other `unsafe`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
use tauri::webview::PlatformWebview;
use rj_core::policy::same_file;
use tauri::{Url, Webview};

/// A panel as the rest of the app holds it. Off Windows it is the Android panel plugin's view.
pub type View = Webview;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler, DevToolsProtocolEventReceivedEventHandler, DownloadStartingEventHandler, LaunchingExternalUriSchemeEventHandler, NavigationStartingEventHandler,
    PermissionRequestedEventHandler, SaveFileSecurityCheckStartingEventHandler, ScreenCaptureStartingEventHandler, StateChangedEventHandler,
    TrySuspendCompletedHandler,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::{BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOSIZE, SWP_NOZORDER};
use windows::Win32::System::Com::{CoTaskMemFree, IStream, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup, SHCreateMemStream, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY};
use windows_core::{Interface, HSTRING, IUnknown, PWSTR};

type R<T> = Result<T, String>;

/// Where Windows says this user's and all users' Startup folders are now, redirected ones included.
/// `KF_FLAG_DONT_VERIFY`: only the answer; nothing is created or opened. `None` if either is unknown.
pub fn startup_folders() -> Option<Vec<PathBuf>> {
    [FOLDERID_Startup, FOLDERID_CommonStartup]
        .iter()
        // SAFETY: the returned string is read once and then freed with the allocator Windows asks for.
        .map(|id| unsafe {
            let found = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()?;
            let path = found.to_string().ok();
            CoTaskMemFree(Some(found.0 as *const _));
            path.map(PathBuf::from)
        })
        .collect()
}

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn wait<T>(rx: Receiver<R<T>>, what: &str) -> R<T> {
    rx.recv_timeout(Duration::from_secs(10)).map_err(|_| format!("{what}: tidak ada jawaban dari mesin web"))?
}

/// Run on the UI thread and wait. Never call this from the UI thread or while holding a lock a UI callback needs.
pub fn on_ui<T: Send + 'static>(w: &Webview, f: impl FnOnce(PlatformWebview) -> windows_core::Result<T> + Send + 'static) -> R<T> {
    let (tx, rx) = channel();
    w.with_webview(move |p| {
        let _ = tx.send(f(p).map_err(text));
    })
    .map_err(text)?;
    wait(rx, "mesin web")
}

/// A frame may not load the app's origins, a local file or an app-internal scheme.
fn frame_may_load(uri: &str) -> bool {
    match Url::parse(uri) {
        Ok(url) if matches!(url.scheme(), "http" | "https" | "blob") => rj_core::policy::panel_may_navigate(&url),
        Ok(url) => matches!(url.scheme(), "about" | "data"),
        Err(_) => false,
    }
}

/// Engine settings for every webview. `site_panel` adds the rules for untrusted web content.
/// Must succeed before a panel is allowed to load a site.
pub fn harden(w: &Webview, site_panel: bool) -> R<()> {
    on_ui(w, move |p| unsafe {
        let core = p.controller().CoreWebView2()?;
        let settings = core.Settings()?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        let s4: ICoreWebView2Settings4 = settings.cast()?;
        s4.SetIsPasswordAutosaveEnabled(false)?;
        s4.SetIsGeneralAutofillEnabled(false)?;
        if !site_panel {
            return Ok(());
        }
        // No message channel from page script to the app, and no native objects.
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        let mut token = 0i64;
        // Camera, microphone, location, notifications, clipboard read and everything else: denied.
        // One exception: further downloads. The engine does not report them as user-initiated even after a
        // click, so they are allowed here and rate-limited per panel in panels.rs.
        core.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                    args.PermissionKind(&mut kind)?;
                    let download = kind == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS;
                    args.SetState(if download { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })?;
                    if let Ok(args3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                        args3.SetSavesInProfile(false)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        core.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    if !frame_may_load(&webview2_com::take_pwstr(uri)) {
                        args.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        // Screen sharing does not go through PermissionRequested.
        core.cast::<ICoreWebView2_27>()?.add_ScreenCaptureStarting(
            &ScreenCaptureStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    args.SetCancel(true)?;
                    args.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        // A site must not start another program on this PC (mailto:, ms-settings:, custom protocols).
        core.cast::<ICoreWebView2_18>()?.add_LaunchingExternalUriScheme(
            &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    args.SetCancel(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        Ok(())
    })
}

/// A running download: its engine operations (the last one is current), the entry it fills, its file, and
/// whether any file type is allowed for it.
type Tracked = (Vec<ICoreWebView2DownloadOperation>, u64, String, bool);

/// What the app decided about a new download: the entry, the file to write, and `any_type` for the one
/// download of an agent's `download` call.
pub struct Accepted {
    pub id: u64,
    pub file: PathBuf,
    pub any_type: bool,
}

/// The downloads of one panel. Lives on the UI thread only.
struct Watch {
    running: RefCell<Vec<Tracked>>,
    /// Ends an entry: id, success, and a reason for the user.
    end: Box<dyn Fn(u64, bool, Option<&'static str>)>,
    /// Set by `stop_downloads`: the panel is closing and starts nothing new.
    closed: Cell<bool>,
}

thread_local! {
    /// Watched panels by webview label, so `stop_downloads` can reach them.
    static WATCHES: RefCell<HashMap<String, Rc<Watch>>> = RefCell::default();
}

/// Why retries of one URL were stopped. Shown after the account name.
const UNCLEAR_RETRY: &str =
    "beberapa unduhan dari alamat yang sama terputus dan dibatalkan, agar isi file tidak tertukar. Unduh ulang satu per satu.";

/// Downloads of a panel. Tauri's download events are not used: when a connection breaks, the engine retries
/// with a *new* operation and raises DownloadStarting again, while the old operation stays "in progress"
/// forever without an event. Tauri reports each retry as a new download and only the last one ever ends.
/// Here a retry continues its entry in the same file, and each entry ends by its own operation, not by URL.
/// `start` gets the URL and the engine's suggested path and returns what to do, or `None` to cancel.
pub fn watch_downloads(
    w: &Webview,
    start: impl Fn(&str, &Path) -> Option<Accepted> + Send + 'static,
    end: impl Fn(u64, bool, Option<&'static str>) + Send + 'static,
) -> R<()> {
    let label = w.label().to_string();
    on_ui(w, move |p| unsafe {
        // Every operation of an entry stays alive until the entry ends: once an interrupted one is released,
        // the engine no longer reports the end of its retries either (observed with a breaking test server).
        let watch = Rc::new(Watch { running: RefCell::default(), end: Box::new(end), closed: Cell::new(false) });
        let mut token = 0i64;
        let starting = watch.clone();
        p.controller().CoreWebView2()?.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let watch = &starting;
                if watch.closed.get() {
                    return args.SetCancel(true);
                }
                let op = args.DownloadOperation()?;
                let uri = uri_of(&op)?;
                let same = if interrupted(&op)? { same_url(&watch.running.borrow(), &uri)? } else { vec![] };
                let retried = match same[..] {
                    [i] if broken(&watch.running.borrow()[i])? => Some(i),
                    [] | [_] => None,
                    _ => {
                        // The engine does not say which download a retry continues: its suggested path is the
                        // engine's default, not the entry's file. A guess mixes files, so stop them all.
                        let stopped = {
                            let mut list = watch.running.borrow_mut();
                            same.iter().rev().map(|&i| list.remove(i)).collect()
                        };
                        args.SetCancel(true)?;
                        return stop(watch, stopped, Some(UNCLEAR_RETRY));
                    }
                };
                let (id, file) = match retried {
                    Some(i) => {
                        let mut list = watch.running.borrow_mut();
                        list[i].0.push(op.clone()); // the older ones never report again
                        (list[i].1, list[i].2.clone())
                    }
                    None => {
                        let mut suggested = PWSTR::null();
                        args.ResultFilePath(&mut suggested)?;
                        let Some(Accepted { id, file, any_type }) = start(&uri, Path::new(&webview2_com::take_pwstr(suggested))) else {
                            return args.SetCancel(true);
                        };
                        let file = file.to_string_lossy().into_owned();
                        watch.running.borrow_mut().push((vec![op.clone()], id, file.clone(), any_type));
                        (id, file)
                    }
                };
                args.SetResultFilePath(&HSTRING::from(file.as_str()))?;
                args.SetHandled(true)?;
                let watch = watch.clone();
                op.add_StateChanged(
                    &StateChangedEventHandler::create(Box::new(move |sender, _| {
                        let Some(sender) = sender else { return Ok(()) };
                        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                        sender.State(&mut state)?;
                        if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                            return Ok(());
                        }
                        // Only the operation that now carries the entry may end it.
                        let sender: IUnknown = sender.cast()?;
                        let mut list = watch.running.borrow_mut();
                        let current = |ops: &[ICoreWebView2DownloadOperation]| ops.last().and_then(|o| o.cast::<IUnknown>().ok()).is_some_and(|o| o == sender);
                        let Some(i) = list.iter().position(|(ops, i, ..)| *i == id && current(ops)) else { return Ok(()) };
                        list.remove(i);
                        drop(list);
                        (watch.end)(id, state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, None);
                        Ok(())
                    })),
                    &mut 0i64,
                )?;
                Ok(())
            })),
            &mut token,
        )?;
        // The engine holds file types that can run until its download UI confirms them, and the app hides
        // that UI. For the entry of an agent's `download` call the user allows every type, so the check is
        // lifted for exactly that file; the user's own downloads keep the engine's rule. The file is only
        // saved: nothing here opens or runs it.
        // shortcut: an engine without this event keeps holding such a file; the agent's call then times out
        // and cancels it. Upgrade: require a newer WebView2 runtime.
        if let Ok(core) = p.controller().CoreWebView2()?.cast::<ICoreWebView2_26>() {
            let checking = watch.clone();
            core.add_SaveFileSecurityCheckStarting(
                &SaveFileSecurityCheckStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut path = PWSTR::null();
                    args.FilePath(&mut path)?;
                    let path = PathBuf::from(webview2_com::take_pwstr(path));
                    let lifted = checking.running.borrow().iter().any(|(_, _, file, any_type)| *any_type && same_file(Path::new(file), &path));
                    if lifted {
                        args.SetSuppressDefaultPolicy(true)?;
                    }
                    Ok(())
                })),
                &mut 0i64,
            )?;
        }
        WATCHES.with(|m| m.borrow_mut().insert(label, watch));
        Ok(())
    })
}

/// Stop the panel's downloads before it closes. Without this the engine finishes them in the background,
/// also after a logout, and their end never reaches the app.
pub fn stop_downloads(w: &Webview) -> R<()> {
    let label = w.label().to_string();
    on_ui(w, move |_| unsafe {
        let Some(watch) = WATCHES.with(|m| m.borrow_mut().remove(&label)) else { return Ok(()) };
        watch.closed.set(true);
        let all = watch.running.take();
        let result = stop(&watch, all, None);
        if result.is_err() {
            // The panel stays open: it keeps working, and the next close tries again.
            watch.closed.set(false);
            WATCHES.with(|m| m.borrow_mut().insert(label, watch));
        }
        result
    })
}

/// Cancel one download of a panel and end it as failed. `pick` names it and runs on the UI thread, where
/// downloads also start, so none can begin between that decision and the cancel. A finished one is left alone.
pub fn cancel_download(w: &Webview, pick: impl FnOnce() -> Option<u64> + Send + 'static) -> R<()> {
    let label = w.label().to_string();
    on_ui(w, move |_| unsafe {
        let Some(id) = pick() else { return Ok(()) };
        let Some(watch) = WATCHES.with(|m| m.borrow().get(&label).cloned()) else { return Ok(()) };
        let entry = {
            let mut list = watch.running.borrow_mut();
            list.iter().position(|(_, i, ..)| *i == id).map(|i| list.remove(i))
        };
        stop(&watch, entry.into_iter().collect(), None)
    })
}

/// Cancel every operation of these entries and end them as failed. An entry whose cancel fails is not
/// reported as stopped: it stays running and its own StateChanged ends it. Call this without a borrow of the
/// list: `Cancel` may raise StateChanged at once.
unsafe fn stop(watch: &Watch, entries: Vec<Tracked>, why: Option<&'static str>) -> windows_core::Result<()> {
    let mut result = Ok(());
    for (ops, id, file, any_type) in entries {
        // Only the last operation still carries the entry; the older ones are dead attempts of a retry.
        let mut current = Ok(());
        for op in &ops {
            current = cancel(op);
        }
        match current {
            Ok(()) => (watch.end)(id, false, why),
            Err(err) => {
                watch.running.borrow_mut().push((ops, id, file, any_type));
                result = Err(err);
            }
        }
    }
    result
}

unsafe fn cancel(op: &ICoreWebView2DownloadOperation) -> windows_core::Result<()> {
    // Test build only: the real `Cancel` cannot be made to fail, so the transfer is left running instead.
    #[cfg(feature = "e2e")]
    if std::env::var_os("RJTOOLS_FAIL_CANCEL").is_some() {
        return Err(windows::Win32::Foundation::E_FAIL.into());
    }
    op.Cancel()
}

unsafe fn uri_of(op: &ICoreWebView2DownloadOperation) -> windows_core::Result<String> {
    let mut uri = PWSTR::null();
    op.Uri(&mut uri)?;
    Ok(webview2_com::take_pwstr(uri))
}

/// A new operation that already carries an interrupt reason is the engine's retry of a broken download.
unsafe fn interrupted(op: &ICoreWebView2DownloadOperation) -> windows_core::Result<bool> {
    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
    op.InterruptReason(&mut reason)?;
    Ok(reason != COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE)
}

/// The running entries a retry of `uri` may continue. A healthy retry carries an interrupt reason too, so
/// with more than one entry of that URL nothing proves which one is broken.
/// shortcut: two downloads of one URL that break are both stopped, even a healthy retry among them. Upgrade if
/// the engine exposes which operation it retries.
unsafe fn same_url(running: &[Tracked], uri: &str) -> windows_core::Result<Vec<usize>> {
    let mut found = vec![];
    for (i, op) in running.iter().enumerate().filter_map(|(i, (ops, ..))| Some((i, ops.last()?))) {
        if uri_of(op)? == uri {
            found.push(i);
        }
    }
    Ok(found)
}

/// The entry's current operation broke and still waits "in progress" for the engine's retry.
unsafe fn broken((ops, ..): &Tracked) -> windows_core::Result<bool> {
    let Some(op) = ops.last() else { return Ok(false) };
    let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
    op.State(&mut state)?;
    Ok(state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && interrupted(op)?)
}

/// One DevTools protocol call made inside this process: no debugging port is opened. Only the app's own
/// code chooses the method (agent actions, and the test build's harness).
pub fn devtools(w: &Webview, method: &'static str, params: serde_json::Value) -> R<serde_json::Value> {
    let (tx, rx) = channel::<R<String>>();
    let params = params.to_string();
    w.with_webview(move |p| unsafe {
        let done = tx.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, out: String| {
            let _ = done.send(hr.map(|_| out).map_err(text));
            Ok(())
        }));
        if let Err(err) = p.controller().CoreWebView2().and_then(|c| c.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &handler)) {
            let _ = tx.send(Err(text(err)));
        }
    })
    .map_err(text)?;
    serde_json::from_str(&rx.recv_timeout(Duration::from_secs(20)).map_err(|_| format!("{method}: waktu habis"))??).map_err(text)
}

/// Forward one DevTools protocol event of this webview, in process. Lasts as long as the webview. `f` runs on
/// the UI thread: it must not call into a webview.
pub fn on_devtools_event(w: &Webview, event: &'static str, f: impl Fn(serde_json::Value) + Send + 'static) -> R<()> {
    on_ui(w, move |p| unsafe {
        let receiver = p.controller().CoreWebView2()?.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?;
        let mut token = 0i64;
        receiver.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut raw = PWSTR::null();
                    args.ParameterObjectAsJson(&mut raw)?;
                    if let Ok(value) = serde_json::from_str(&webview2_com::take_pwstr(raw)) {
                        f(value);
                    }
                }
                Ok(())
            })),
            &mut token,
        )
    })
}

/// The one Windows "open file" box for a shared upload. `None`: the user cancelled, or it could not open.
pub fn open_files(owner: HWND, multiple: bool) -> Option<Vec<PathBuf>> {
    use windows::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let mut buffer = vec![0u16; 32 * 1024];
    let mut flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if multiple {
        flags |= OFN_ALLOWMULTISELECT;
    }
    let mut ask = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        Flags: flags,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut ask) }.as_bool() {
        return None;
    }
    // One file: "dir\file". Several: "dir", "a", "b" (each ended by a zero, the list by two).
    let parts: Vec<String> = buffer.split(|c| *c == 0).take_while(|part| !part.is_empty()).map(String::from_utf16_lossy).collect();
    match parts.as_slice() {
        [] => None,
        [one] => Some(vec![PathBuf::from(one)]),
        [dir, files @ ..] => Some(files.iter().map(|file| Path::new(dir).join(file)).collect()),
    }
}

/// Sleep a hidden panel. `Ok(false)` means the engine refused.
pub fn try_suspend(w: &Webview) -> R<bool> {
    let (tx, rx) = channel::<R<bool>>();
    w.with_webview(move |pw| unsafe {
        let done = tx.clone();
        let handler = TrySuspendCompletedHandler::create(Box::new(move |hr, ok| {
            let _ = done.send(hr.map(|_| ok).map_err(text));
            Ok(())
        }));
        let result = pw.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_3>()).and_then(|c| c.TrySuspend(&handler));
        if let Err(err) = result {
            let _ = tx.send(Err(text(err)));
        }
    })
    .map_err(text)?;
    wait(rx, "tidur")
}

/// Show only `part` (left, top, right, bottom in physical pixels of the panel's own window), or all of it.
/// A native panel is a child window and is not clipped by the shell page, so a panel that is scrolled
/// halfway out of the grid is cut here: the cut part also stops taking the mouse, so the wheel reaches the shell.
pub fn clip(w: &Webview, part: Option<[i32; 4]>) -> R<()> {
    on_ui(w, move |p| unsafe {
        let mut host = HWND::default();
        p.controller().ParentWindow(&mut host)?;
        // On success the system owns the region and frees it. `None` removes the cut.
        let region = part.map(|[l, t, r, b]| CreateRectRgn(l, t, r, b));
        if SetWindowRgn(host, region, true) == 0 {
            return Err(windows_core::Error::from_thread());
        }
        Ok(())
    })
}

/// The panel's own window, the one `clip` cuts and the engine moves. It lives as long as the panel.
pub fn host(w: &Webview) -> R<isize> {
    on_ui(w, |p| unsafe {
        let mut host = HWND::default();
        p.controller().ParentWindow(&mut host)?;
        Ok(host.0 as isize)
    })
}

/// A shown panel to move: its `host` window, where it goes in physical pixels of the main window, and its new cut
/// (`None`: the cut stays as it is, `Some(None)`: no cut).
pub struct Move {
    pub host: isize,
    pub x: i32,
    pub y: i32,
    pub part: Option<Option<[i32; 4]>>,
}

/// Moves and cuts shown panels in one trip to the UI thread, all in the same step. Scrolling sends this every
/// frame: one trip per panel per call made the panels lag behind the page.
pub fn move_all(app: &tauri::AppHandle, moves: Vec<Move>) -> R<()> {
    if moves.is_empty() {
        return Ok(());
    }
    let (tx, rx) = channel();
    app.run_on_main_thread(move || {
        let done = unsafe {
            (|| -> windows_core::Result<()> {
                // Cut first without drawing (drawing each cut cost about a millisecond per panel, six panels at the grid's edges are cut every frame), then move: the
                // move draws every panel once, already cut (all of it: a grown cut has no old picture to copy), so nothing
                // shows outside the grid in between.
                for m in &moves {
                    if let Some(part) = m.part {
                        // On success the system owns the region and frees it.
                        if SetWindowRgn(HWND(m.host as _), part.map(|[l, t, r, b]| CreateRectRgn(l, t, r, b)), false) == 0 {
                            return Err(windows_core::Error::from_thread());
                        }
                    }
                }
                let mut batch = BeginDeferWindowPos(moves.len() as i32)?;
                for m in &moves {
                    batch = DeferWindowPos(batch, HWND(m.host as _), None, m.x, m.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS)?;
                }
                EndDeferWindowPos(batch)?;
                Ok(())
            })()
        };
        let _ = tx.send(done.map_err(text));
    })
    .map_err(text)?;
    wait(rx, "mesin web")
}

/// The page plays sound now: a hidden tab doing so is not put to sleep.
pub fn playing_audio(w: &Webview) -> R<bool> {
    on_ui(w, |p| unsafe {
        let mut value = windows_core::BOOL(0);
        p.controller().CoreWebView2()?.cast::<ICoreWebView2_8>()?.IsDocumentPlayingAudio(&mut value)?;
        Ok(value.as_bool())
    })
}

pub fn resume(w: &Webview) -> R<()> {
    on_ui(w, |p| unsafe { p.controller().CoreWebView2()?.cast::<ICoreWebView2_3>()?.Resume() })
}

#[cfg(feature = "e2e")]
pub fn is_suspended(w: &Webview) -> R<bool> {
    on_ui(w, |p| unsafe {
        let mut value = windows_core::BOOL(0);
        p.controller().CoreWebView2()?.cast::<ICoreWebView2_3>()?.IsSuspended(&mut value)?;
        Ok(value.as_bool())
    })
}

#[cfg(feature = "e2e")]
pub fn describe(w: &Webview) -> R<serde_json::Value> {
    use windows_core::BOOL;
    on_ui(w, |p| unsafe {
        let core = p.controller().CoreWebView2()?;
        let settings = core.Settings()?;
        let s4: ICoreWebView2Settings4 = settings.cast()?;
        let (mut visible, mut devtools, mut password, mut autofill, mut messages) = (BOOL(0), BOOL(1), BOOL(1), BOOL(1), BOOL(1));
        p.controller().IsVisible(&mut visible)?;
        settings.AreDevToolsEnabled(&mut devtools)?;
        s4.IsPasswordAutosaveEnabled(&mut password)?;
        s4.IsGeneralAutofillEnabled(&mut autofill)?;
        settings.IsWebMessageEnabled(&mut messages)?;
        let mut path = PWSTR::null();
        core.cast::<ICoreWebView2_13>()?.Profile()?.ProfilePath(&mut path)?;
        Ok(serde_json::json!({ "visible": visible.as_bool(), "devtools": devtools.as_bool(), "passwordAutosave": password.as_bool(),
            "autofill": autofill.as_bool(), "webMessage": messages.as_bool(), "profilePath": webview2_com::take_pwstr(path) }))
    })
}

/// PNG of a visible panel, kept in memory only (it may show a signed-in page).
pub fn capture_png(w: &Webview) -> R<Vec<u8>> {
    let (tx, rx) = channel::<R<Vec<u8>>>();
    w.with_webview(move |pw| unsafe {
        let start = || -> windows_core::Result<()> {
            let stream: IStream = SHCreateMemStream(None).ok_or_else(windows_core::Error::from_thread)?;
            let (done, output) = (tx.clone(), stream.clone());
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
                let _ = done.send(hr.and_then(|_| read_all(&output)).map_err(text));
                Ok(())
            }));
            pw.controller().CoreWebView2()?.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler)
        };
        if let Err(err) = start() {
            let _ = tx.send(Err(text(err)));
        }
    })
    .map_err(text)?;
    rx.recv_timeout(Duration::from_secs(3)).map_err(|_| "gambar panel: waktu habis".to_string())?
}

unsafe fn read_all(stream: &IStream) -> windows_core::Result<Vec<u8>> {
    stream.Seek(0, STREAM_SEEK_SET, None)?;
    let mut out = vec![];
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        stream.Read(chunk.as_mut_ptr().cast(), chunk.len() as u32, Some(&mut read)).ok()?;
        if read == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&chunk[..read as usize]);
    }
}

/// Show `file` selected in Explorer; never opens it.
pub fn reveal_file(_app: &tauri::AppHandle, file: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{file}\"")).spawn().map(drop).map_err(|e| e.to_string())
}
