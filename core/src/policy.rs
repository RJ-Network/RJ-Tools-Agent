//! Rules for what a site panel may load and where a download may land.

use std::path::{Path, PathBuf};
use url::{Host, Url};

/// Hosts the app itself serves on (`tauri.localhost`, `ipc.localhost`, `asset.localhost`, ...).
fn is_app_host(host: &str) -> bool {
    host.trim_end_matches('.').to_ascii_lowercase().ends_with(".localhost")
}

pub(crate) fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Top-level navigation allowed inside a site panel: web pages only, never the app's own origins,
/// never `file:` or another scheme that could start a local program.
pub fn panel_may_navigate(url: &Url) -> bool {
    match url.scheme() {
        "http" | "https" => url.host_str().is_some_and(|h| !is_app_host(h)),
        "about" => matches!(url.path(), "blank" | "srcdoc"),
        "blob" => Url::parse(url.path()).is_ok_and(|inner| inner.scheme() != "blob" && panel_may_navigate(&inner)),
        _ => false,
    }
}

/// Origin only (scheme, host, port). Paths and queries can carry tokens, so they are never stored or shown.
pub fn origin(url: &Url) -> String {
    if url.scheme() == "blob" {
        if let Ok(inner) = Url::parse(url.path()) {
            return origin(&inner);
        }
    }
    match (url.host_str(), url.port()) {
        (Some(h), Some(p)) => format!("{}://{h}:{p}", url.scheme()),
        (Some(h), None) => format!("{}://{h}", url.scheme()),
        _ => format!("{}:", url.scheme()),
    }
}

/// Validate an address typed by the user. HTTPS only (plain HTTP just for this PC), no embedded
/// credentials, and query and fragment are dropped so no token ends up in the app's files.
pub fn parse_start_url(input: &str) -> Result<Url, String> {
    let text = input.trim();
    if text.is_empty() || text.len() > 2000 {
        return Err("Alamat situs wajib diisi.".into());
    }
    // A "://" further on, in the path or query, is not a scheme.
    let has_scheme = text.find("://").is_some_and(|at| !text[..at].contains(['/', '?', '#']));
    let with_scheme = if has_scheme { text.to_string() } else { format!("https://{text}") };
    let mut url = Url::parse(&with_scheme).map_err(|_| "Alamat situs tidak valid.".to_string())?;
    if url.host_str().is_none() || !panel_may_navigate(&url) || !matches!(url.scheme(), "http" | "https") {
        return Err("Alamat situs tidak diizinkan.".into());
    }
    if url.scheme() == "http" && !is_loopback(&url) {
        return Err("Gunakan alamat https://.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Alamat tidak boleh memuat nama pengguna atau password.".into());
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// Domain list typed by the user, separated by commas or spaces. Empty means "the start address only".
pub fn parse_domains(input: &str, start: &Url) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = vec![];
    for raw in input.split([',', ' ', '\n', '\r', '\t', ';']).filter(|s| !s.is_empty()) {
        let host = Host::parse(raw).map_err(|_| format!("Domain tidak valid: {raw}"))?.to_string();
        if is_app_host(&host) {
            return Err(format!("Domain tidak diizinkan: {raw}"));
        }
        if !out.contains(&host) {
            out.push(host);
        }
    }
    if out.is_empty() {
        out.extend(start.host_str().map(str::to_string));
    }
    if out.len() > 50 {
        return Err("Paling banyak 50 domain.".into());
    }
    Ok(out)
}

/// A file name that is safe to create on Windows, derived from a name a web page suggested.
pub fn safe_filename(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last
        .chars()
        // Bidirectional and zero-width controls can disguise an extension (for example "gpj.exe").
        .filter(|c| !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'))
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim_matches([' ', '.']);
    if trimmed.is_empty() {
        return "unduhan".into();
    }
    let (stem, ext) = match trimmed.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.chars().count() <= 16 => (s, format!(".{e}")),
        _ => (trimmed, String::new()),
    };
    let mut stem: String = stem.chars().take(100).collect();
    let device = stem.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |p: &str| device.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()));
    if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT") {
        stem = format!("_{stem}");
    }
    format!("{stem}{ext}")
}

/// Extensions Windows runs, installs, mounts or follows when such a file is opened, plus the Office types
/// whose name says they carry macros or add-ins. Not complete: older Office formats that can also hold
/// macros (for example .doc and .xls), OneNote, disk image .wim, archives and web pages are not listed.
/// Android's packages are here too: on a phone one tap on such a file starts installing it.
const RUNS_WHEN_OPENED: &[&str] = &[
    "exe", "com", "scr", "pif", "cpl", "dll", "sys", "drv", "ocx", "msi", "msp", "mst", "msu", "msix", "msixbundle", "appx", "appxbundle",
    "appinstaller", "application", "appref-ms", "gadget", "vsix", "xbap", "diagcab", "bat", "cmd", "ps1", "ps1xml", "ps2", "ps2xml", "psc1",
    "psc2", "psm1", "psd1", "pssc", "cdxml", "msh", "msh1", "msh2", "mshxml", "msh1xml", "msh2xml", "vb", "vbs", "vbe", "js", "jse", "ws",
    "wsf", "wsc", "wsh", "sct", "msc", "hta", "jar", "jnlp", "py", "pyw", "pyz", "pyzw", "pl", "rb", "sh", "lnk", "url", "website", "scf",
    "shb", "shs", "library-ms", "search-ms", "searchconnector-ms", "settingcontent-ms", "theme", "themepack", "deskthemepack", "inf", "ins",
    "isp", "reg", "crt", "cer", "der", "chm", "hlp", "iso", "img", "vhd", "vhdx", "docm", "dotm", "xlsm", "xltm", "xlam", "xll", "wll", "xla",
    "pptm", "potm", "ppam", "ppsm", "sldm", "mde", "ade", "adp", "accde", "mda", "mdb", "apk", "apks", "xapk", "apkm",
];

/// May opening a file of this name run something? Used to refuse the user's panel downloads (not the agent's `download` call). Windows ignores
/// trailing dots and spaces, and reads a colon as the start of a stream name, so each part is checked.
pub fn runs_when_opened(name: &str) -> bool {
    name.split(':').any(|part| {
        let part = part.trim_end_matches([' ', '.']).to_lowercase();
        part == "desktop.ini" || part.rsplit_once('.').is_some_and(|(_, ext)| RUNS_WHEN_OPENED.contains(&ext))
    })
}

// ---------- agent paths: this PC only ----------
// Opening a path on a server (\\host\share, WebDAV \\host@SSL\x, a mapped drive) sends the Windows login
// hash there, or a file off this PC. So everything here is decided before anything on the path is opened.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathRefusal {
    NotFull,
    /// Not on a local drive letter: a network or device path, or a link that leads to one.
    NotLocal,
    /// A part of the path cannot be looked at, so it cannot be shown to be local.
    Unreadable,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}

/// Asks Windows' drive table; nothing on the drive is opened.
#[cfg(windows)]
fn drive_is_remote(letter: u8) -> bool {
    const DRIVE_REMOTE: u32 = 4;
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: a zero-terminated buffer that lives through the call.
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
}

/// Off Windows there is no drive table: no drive counts as local, so every path is refused.
#[cfg(not(windows))]
fn drive_is_remote(_letter: u8) -> bool {
    true
}

/// `X:\…` on a drive that is not a network drive. Looks at the text and the drive table only.
fn on_local_drive(path: &Path, remote: &dyn Fn(u8) -> bool) -> bool {
    use std::path::{Component, Prefix};
    let prefix = match path.components().next() {
        Some(Component::Prefix(p)) => p.kind(),
        _ => return false,
    };
    path.has_root() && matches!(prefix, Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) if !remote(letter))
}

/// Where a link that lies in `folder` leads, refused unless that is on a local drive too.
fn link_target(folder: &Path, target: &Path, remote: &dyn Fn(u8) -> bool) -> Result<PathBuf, PathRefusal> {
    let raw = target.to_string_lossy();
    let text = match raw.strip_prefix(r"\\?\").or_else(|| raw.strip_prefix(r"\??\")) {
        // After such a prefix only a drive letter is accepted, not "UNC\…" or "Volume{…}".
        Some(rest) if on_local_drive(Path::new(rest), remote) => rest,
        Some(_) => return Err(PathRefusal::NotLocal),
        None if starts_with_two_separators(&raw) => return Err(PathRefusal::NotLocal),
        None => &raw,
    };
    let full = folder.join(text); // a full or rooted target replaces the folder
    if on_local_drive(&full, remote) {
        Ok(full)
    } else {
        Err(PathRefusal::NotLocal)
    }
}

fn starts_with_two_separators(text: &str) -> bool {
    let mut start = text.chars();
    matches!((start.next(), start.next()), (Some('\\' | '/'), Some('\\' | '/')))
}

/// Did resolving still end on this PC? A second look at what the file system itself returned.
pub fn resolved_is_local(path: &Path) -> bool {
    on_local_drive(path, &drive_is_remote)
}

/// A full path on a drive of this PC, with every link (symlink, junction) followed by hand: each target is
/// checked before anything behind it is opened. The result holds no link. Parts that do not exist yet stay.
/// shortcut: a link swapped in after this check is followed by whoever opens the path. Only a program that
/// already runs on this PC can do that; upgrade by opening the file here and handing over the handle, which
/// neither the engine's upload nor its download accepts today.
pub fn local_path(text: &str) -> Result<PathBuf, PathRefusal> {
    use std::path::Component;
    if starts_with_two_separators(text) {
        return Err(PathRefusal::NotLocal);
    }
    let mut path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(PathRefusal::NotFull);
    }
    if !resolved_is_local(&path) {
        return Err(PathRefusal::NotLocal);
    }
    'links: for _ in 0..32 {
        // ".." is taken away in the text, as Windows does before it opens a path.
        let mut parts: Vec<Component> = vec![];
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    if matches!(parts.last(), Some(Component::Normal(_))) {
                        parts.pop();
                    }
                }
                part => parts.push(part),
            }
        }
        let mut walked = PathBuf::new();
        let mut missing = false;
        for (index, part) in parts.iter().enumerate() {
            walked.push(part);
            if missing || !matches!(part, Component::Normal(_)) {
                continue;
            }
            match std::fs::symlink_metadata(&walked) {
                Ok(found) if found.file_type().is_symlink() => {
                    let target = std::fs::read_link(&walked).map_err(|_| PathRefusal::Unreadable)?;
                    let folder = walked.parent().ok_or(PathRefusal::Unreadable)?;
                    let mut next = link_target(folder, &target, &drive_is_remote)?;
                    next.extend(&parts[index + 1..]);
                    path = next;
                    continue 'links;
                }
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => missing = true,
                Err(_) => return Err(PathRefusal::Unreadable),
            }
        }
        return Ok(walked);
    }
    Err(PathRefusal::Unreadable) // links that lead in a circle
}

/// A path in the form two paths are compared in. The part that exists is named by the file system itself
/// (long names instead of 8.3 ones, junctions, symlinks and `subst` drives followed); a part that does not
/// exist yet is taken as written, without the trailing dots and spaces Windows drops. All lower case.
fn real_parts(path: &Path) -> Option<Vec<String>> {
    let mut existing = path.to_path_buf();
    let mut missing = vec![];
    let real = loop {
        match std::fs::canonicalize(&existing) {
            Ok(real) => break real,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let name = existing.file_name()?.to_string_lossy().trim_end_matches([' ', '.']).to_lowercase();
                if name.is_empty() || !existing.pop() {
                    return None;
                }
                missing.push(name);
            }
            Err(_) => return None,
        }
    };
    Some(real.components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).chain(missing.into_iter().rev()).collect())
}

/// Is `path` one of `folders` or inside one? Also true whenever that cannot be ruled out: a path or a folder
/// that cannot be resolved, or a ":" in a name (`folder::$INDEX_ALLOCATION` is the folder itself).
pub fn may_lie_in(path: &Path, folders: &[PathBuf]) -> bool {
    use std::path::Component;
    if path.components().any(|part| matches!(part, Component::Normal(name) if name.to_string_lossy().contains(':'))) {
        return true;
    }
    let Some(path) = real_parts(path) else { return true };
    folders.iter().any(|folder| real_parts(folder).is_none_or(|folder| path.starts_with(&folder)))
}

/// Windows file names ignore case: `Laporan.txt` and `laporan.txt` are the same file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// First path in `dir` for `name` that neither exists nor is reserved by a running download.
pub fn free_path(dir: &Path, name: &str, reserved: &dyn Fn(&Path) -> bool) -> PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    let mut candidate = dir.join(name);
    let mut n = 2;
    // Not `exists()`: a link with a missing target is taken too, writing to its name would write where it leads.
    while candidate.symlink_metadata().is_ok() || reserved(&candidate) {
        candidate = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    candidate
}

/// Android: a full path to an existing file inside the app's own storage `root`. No drive table there,
/// so instead of `local_path` the file system itself resolves `..` and links, then the result must lie in `root`.
pub fn local_path_in(text: &str, root: &Path) -> Result<PathBuf, PathRefusal> {
    let path = Path::new(text);
    if !path.is_absolute() {
        return Err(PathRefusal::NotFull);
    }
    let real = std::fs::canonicalize(path).map_err(|_| PathRefusal::Unreadable)?;
    let root = std::fs::canonicalize(root).map_err(|_| PathRefusal::Unreadable)?;
    if real.starts_with(&root) { Ok(real) } else { Err(PathRefusal::NotLocal) }
}

/// Live panels a phone keeps at once (§5.7); the oldest one sleeps to make room.
pub const PHONE_LIVE_MAX: usize = 4;

/// Which of `live` (account id, last shown) must sleep so at most `max` stay live, oldest first.
pub fn oldest_to_sleep(live: &[(String, u64)], max: usize) -> Vec<String> {
    let mut by_age: Vec<&(String, u64)> = live.iter().collect();
    by_age.sort_by_key(|(_, shown)| *shown);
    by_age.iter().take(live.len().saturating_sub(max)).map(|(id, _)| id.clone()).collect()
}

/// Choices for "Tidurkan tab tersembunyi", in minutes; 0 is off.
pub const SLEEP_AFTER_CHOICES: [u32; 5] = [0, 1, 5, 15, 30];
pub const SLEEP_AFTER_DEFAULT: u32 = 5;

/// What the background timer knows of one live panel. Agent holds and leases are checked by the gate's reservation.
pub struct Idle {
    pub ready: bool,
    pub asleep: bool,
    pub visible: bool,
    /// Milliseconds since the panel was last on screen.
    pub shown_ago: u64,
    /// Milliseconds since an agent command last started there; `None`: never.
    pub used_ago: Option<u64>,
    /// A download of its account runs.
    pub transferring: bool,
}

/// May a hidden tab fall asleep after `after_min` minutes (0: never)?
pub fn may_sleep(p: &Idle, after_min: u32) -> bool {
    let window = u64::from(after_min) * 60_000;
    after_min > 0
        && p.ready
        && !p.asleep
        && !p.visible
        && !p.transferring
        && p.shown_ago >= window
        && p.used_ago.is_none_or(|ago| ago >= window)
}

/// Without WebView profiles every panel shares one cookie store. It belongs to the profile that used it first
/// (`owner`, empty if none) until that profile is deleted; closing the panel or restarting does not free it.
pub fn shared_store_refusal(multi_profile: bool, owner: &str, profile: &str) -> Option<&'static str> {
    (!multi_profile && !owner.is_empty() && owner != profile).then_some(
        "WebView di HP ini belum mendukung profil terpisah, jadi panel hanya untuk satu akun sampai akun itu keluar atau dihapus. Perbarui Android System WebView.",
    )
}

/// Logical size of a panel parked off the screen (desktop): its own, so the page an agent reads does not follow
/// the user's grid cell. A panel on screen keeps its cell's size.
pub const PARKED_SIZE: (f64, f64) = (1366.0, 900.0);

/// What happens to a live, awake panel that is not placed on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OffScreen {
    /// Hidden: the engine holds back its input and timers.
    Hide,
    /// Shown far outside the window at this logical size, so agents keep working in it.
    Park { w: f64, h: f64 },
}

/// `in_grid`: one of the grid's tabs. `agent_recent`: an agent or workflow holds it, or used it within the keep time.
pub fn off_screen(in_grid: bool, agent_recent: bool) -> OffScreen {
    if in_grid || agent_recent {
        OffScreen::Park { w: PARKED_SIZE.0, h: PARKED_SIZE.1 }
    } else {
        OffScreen::Hide
    }
}

/// The lowest off-screen spot that no other parked panel has, so no parked panel covers another.
pub fn free_spot(taken: &[usize]) -> usize {
    (0..).find(|n| !taken.contains(n)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_screen_parks_grid_and_agent_panels_at_their_own_size() {
        let park = OffScreen::Park { w: 1366.0, h: 900.0 };
        assert_eq!(off_screen(true, false), park);
        assert_eq!(off_screen(false, true), park);
        assert_eq!(off_screen(true, true), park);
        assert_eq!(off_screen(false, false), OffScreen::Hide);
    }

    #[test]
    fn free_spot_never_reuses_a_taken_spot() {
        assert_eq!(free_spot(&[]), 0);
        assert_eq!(free_spot(&[0, 1, 3]), 2);
        assert_eq!(free_spot(&[2, 0, 1]), 3);
    }

    #[test]
    fn private_path_inside_root_is_accepted() {
        let root = std::env::temp_dir().join("rj-root-in");
        std::fs::create_dir_all(root.join("bahan")).unwrap();
        let f = root.join("bahan/a.png");
        std::fs::write(&f, b"x").unwrap();
        assert!(local_path_in(f.to_str().unwrap(), &root).is_ok());
    }

    #[test]
    fn private_path_escaping_root_is_refused() {
        let root = std::env::temp_dir().join("rj-root-out");
        std::fs::create_dir_all(root.join("bahan")).unwrap();
        let out = std::env::temp_dir().join("rj-luar.png");
        std::fs::write(&out, b"x").unwrap();
        assert_eq!(local_path_in(out.to_str().unwrap(), &root), Err(PathRefusal::NotLocal));
        let up = format!("{}/bahan/../../rj-luar.png", root.display());
        assert_eq!(local_path_in(&up, &root), Err(PathRefusal::NotLocal));
        assert_eq!(local_path_in("bahan/a.png", &root), Err(PathRefusal::NotFull));
    }

    #[test]
    fn oldest_live_panels_sleep_first() {
        let live: Vec<(String, u64)> = [("a", 30), ("b", 10), ("c", 50), ("d", 20), ("e", 40)].iter().map(|(i, t)| (i.to_string(), *t)).collect();
        assert_eq!(oldest_to_sleep(&live, PHONE_LIVE_MAX), vec!["b"]);
        assert_eq!(oldest_to_sleep(&live, 2), vec!["b", "d", "a"]);
        assert!(oldest_to_sleep(&live, 5).is_empty());
    }

    #[test]
    fn only_a_hidden_idle_tab_may_sleep() {
        let idle = || Idle { ready: true, asleep: false, visible: false, shown_ago: 6 * 60_000, used_ago: None, transferring: false };
        assert!(may_sleep(&idle(), 5));
        assert!(!may_sleep(&idle(), 0), "Mati");
        assert!(!may_sleep(&idle(), 15), "not unseen long enough");
        assert!(!may_sleep(&Idle { ready: false, ..idle() }, 5));
        assert!(!may_sleep(&Idle { asleep: true, ..idle() }, 5));
        assert!(!may_sleep(&Idle { visible: true, ..idle() }, 5));
        assert!(!may_sleep(&Idle { transferring: true, ..idle() }, 5));
        assert!(!may_sleep(&Idle { used_ago: Some(60_000), ..idle() }, 5), "an agent used it a minute ago");
        assert!(may_sleep(&Idle { used_ago: Some(5 * 60_000), ..idle() }, 5));
    }

    #[test]
    fn shared_store_belongs_to_one_profile_until_it_is_deleted() {
        assert_eq!(shared_store_refusal(true, "a", "b"), None);
        assert_eq!(shared_store_refusal(false, "", "b"), None);
        assert_eq!(shared_store_refusal(false, "a", "a"), None);
        // A closed panel or a restart does not free the store: only deleting a's profile does.
        assert!(shared_store_refusal(false, "a", "b").unwrap().contains("profil terpisah"));
    }

    #[test]
    fn android_packages_count_as_programs() {
        for name in ["a.apk", "a.APKS", "a.xapk", "a.apkm"] {
            assert!(runs_when_opened(name), "{name}");
        }
        assert!(!runs_when_opened("apk.txt"));
    }
    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn panel_never_reaches_app_origins_or_local_schemes() {
        for bad in [
            "http://tauri.localhost/index.html", "https://TAURI.LOCALHOST./x", "http://ipc.localhost/cmd", "http://asset.localhost/c:/x",
            "tauri://localhost/", "ipc://localhost/x", "file:///c:/windows/win.ini", "ms-settings:privacy", "javascript:alert(1)",
            "data:text/html,x", "about:config", "blob:http://tauri.localhost/1234", "blob:blob:https://a.com/1",
        ] {
            assert!(!panel_may_navigate(&u(bad)), "{bad}");
        }
        for good in ["https://accounts.google.com/x?y=1", "http://127.0.0.1:8791/a", "http://localhost:3000/", "about:blank", "blob:https://example.com/abc"] {
            assert!(panel_may_navigate(&u(good)), "{good}");
        }
    }

    #[test]
    fn start_url_is_https_without_secrets() {
        assert_eq!(parse_start_url("example.com/a?token=SECRET#frag").unwrap().as_str(), "https://example.com/a");
        assert!(parse_start_url("http://127.0.0.1:8791/panel.html").is_ok());
        assert_eq!(parse_start_url("example.com/login?next=https://example.com/home").unwrap().as_str(), "https://example.com/login");
        for bad in ["", "http://example.com", "https://user:pw@example.com", "file:///c:/x", "http://tauri.localhost", "https://x.localhost", "ftp://a.com"] {
            assert!(parse_start_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn domains_default_to_start_host_and_reject_junk() {
        let start = u("https://example.com/");
        assert_eq!(parse_domains("  ", &start).unwrap(), ["example.com"]);
        assert_eq!(parse_domains("A.com, b.com a.com", &start).unwrap(), ["a.com", "b.com"]);
        assert!(parse_domains("a b/c", &start).is_err());
        assert!(parse_domains("tauri.localhost", &start).is_err());
    }

    #[test]
    fn origin_drops_path_and_query() {
        assert_eq!(origin(&u("https://a.com/secret?t=1")), "https://a.com");
        assert_eq!(origin(&u("blob:http://127.0.0.1:8791/uuid")), "http://127.0.0.1:8791");
    }

    #[test]
    fn file_names_cannot_escape_or_disguise() {
        assert_eq!(safe_filename("..\\..\\Windows\\evil.exe"), "evil.exe");
        assert_eq!(safe_filename("a/../../b.txt"), "b.txt");
        assert_eq!(safe_filename("foto\u{202e}gpj.exe"), "fotogpj.exe");
        assert_eq!(safe_filename("CON.txt"), "_CON.txt");
        assert_eq!(safe_filename("com1"), "_com1");
        assert_eq!(safe_filename("comet.txt"), "comet.txt");
        assert_eq!(safe_filename(" ... "), "unduhan");
        assert_eq!(safe_filename("a:b*c?.txt"), "a_b_c_.txt");
        assert!(safe_filename(&"x".repeat(500)).chars().count() <= 117);
    }

    #[test]
    fn files_that_run_when_opened_are_recognised_despite_name_tricks() {
        for bad in ["a.exe", "A.EXE", "x.Lnk", "s.ps1", "b.bat. . ", "c.cmd...", "n.txt:evil.exe", "e.exe:Zone.Identifier", "foto.jpg.scr", "m.xlsm", "Desktop.ini"] {
            assert!(runs_when_opened(bad), "{bad}");
        }
        // The name that is checked is the one that reaches the disk: cutting a long name can create ".exe".
        let cut = safe_filename(&format!("{}.exe{}", "a".repeat(96), "z".repeat(20)));
        assert!(cut.ends_with(".exe") && runs_when_opened(&cut), "{cut}");
        assert!(runs_when_opened(&safe_filename("pasang.bat. . ")));
        for good in ["laporan.txt", "data.csv", "foto.jpg", "exe", "catatan.exe.txt", "arsip.zip", "tanpa-ekstensi", "dok.pdf"] {
            assert!(!runs_when_opened(good), "{good}");
        }
    }

    /// Mapped drives and symlinks to a share cannot be made here without changing Windows (a network
    /// mapping) or admin rights, so the two decisions that stop them are checked on their inputs.
    #[cfg(windows)] // Windows paths and drives: nothing to check on another system
    #[test]
    fn a_mapped_drive_or_a_link_to_a_server_is_not_local() {
        let mapped = |letter: u8| letter == b'Z';
        for bad in [r"Z:\x", r"\\?\Z:\x", r"\\server\share\x", r"\\?\UNC\server\share", r"\\.\pipe\x", r"\tanpa-drive", r"C:relatif"] {
            assert!(!on_local_drive(Path::new(bad), &mapped), "{bad}");
        }
        assert!(on_local_drive(Path::new(r"C:\x"), &mapped) && on_local_drive(Path::new(r"\\?\C:\x"), &mapped));
        let folder = Path::new(r"C:\data");
        for bad in [r"\\server\share", r"\\?\UNC\server\share", r"\??\UNC\server\share", "//server/share", r"\\.\pipe\x", r"Z:\x", r"\??\Z:\x", r"\\?\Volume{0}\x"] {
            assert_eq!(link_target(folder, Path::new(bad), &mapped), Err(PathRefusal::NotLocal), "{bad}");
        }
        for (target, leads) in [(r"D:\lain", r"D:\lain"), (r"\??\C:\lain", r"C:\lain"), ("saudara", r"C:\data\saudara"), (r"\dari-akar", r"C:\dari-akar")] {
            assert_eq!(link_target(folder, Path::new(target), &mapped), Ok(PathBuf::from(leads)), "{target}");
        }
        #[cfg(windows)]
        assert!(!drive_is_remote(b'C'), "the system drive is local");
    }

    #[test]
    #[cfg(not(windows))]
    fn off_windows_no_path_is_local() {
        assert_eq!(local_path("/data/user/0/x/files/a.txt"), Err(PathRefusal::NotLocal));
    }

    #[test]
    fn running_downloads_are_reserved_regardless_of_case() {
        assert!(same_file(Path::new("C:\\D\\Laporan.TXT"), Path::new("c:\\d\\laporan.txt")));
        assert!(!same_file(Path::new("a.txt"), Path::new("b.txt")));
        let dir = Path::new("Z:\\tidak-ada");
        let running = dir.join("Laporan.txt");
        assert_eq!(free_path(dir, "laporan.txt", &|p| same_file(p, &running)), dir.join("laporan (2).txt"));
    }

    /// A link whose target is missing does not "exist", yet writing to its name writes where it leads.
    #[cfg(windows)] // Windows paths and drives: nothing to check on another system
    #[test]
    fn a_dangling_link_is_not_a_free_name() {
        let dir = std::env::temp_dir().join(format!("rj-core-dangling-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("tujuan")).unwrap();
        let link = dir.join("a.txt");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(dir.join("tujuan")).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        std::fs::remove_dir(dir.join("tujuan")).unwrap();
        assert!(!link.exists(), "precondition: dangling");
        let free = free_path(&dir, "a.txt", &|_| false);
        std::fs::remove_dir(&link).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        assert_eq!(free, dir.join("a (2).txt"));
    }

    #[test]
    fn free_path_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("rj-core-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let taken = dir.join("a (2).txt");
        assert_eq!(free_path(&dir, "a.txt", &|p| p == taken), dir.join("a (3).txt"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
