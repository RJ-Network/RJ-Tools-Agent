//! Cookie import is shell-only. Values stay in this module's short-lived Rust memory and never enter
//! serializable app state, notices, errors, or logs.

use rj_core::{policy, store::new_id};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::Url;

const MAX_TEXT_BYTES: usize = 1_048_576;
const MAX_COOKIES: usize = 500;
const MAX_COOKIE_BYTES: usize = 4096;
const PREVIEW_TTL: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Json,
    Header,
}

impl Format {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "json" => Ok(Self::Json),
            "header" => Ok(Self::Header),
            _ => Err("Pilih format JSON atau Cookie header.".into()),
        }
    }
}

pub(crate) struct Cookie {
    source_entry: usize,
    pub(crate) name: String,
    pub(crate) value: String,
    pub(crate) domain: String,
    pub(crate) host_only: bool,
    pub(crate) path: String,
    pub(crate) secure: bool,
    pub(crate) http_only: bool,
    pub(crate) same_site: Option<&'static str>,
    pub(crate) expires: Option<f64>,
}

#[derive(Serialize)]
pub(crate) struct CookieMeta {
    name: String,
    domain: String,
    path: String,
    expires: String,
    secure: bool,
    http_only: bool,
    same_site: String,
}

#[derive(Serialize)]
pub(crate) struct Skipped {
    entry: usize,
    reason: &'static str,
}

type Parsed = (
    Vec<Cookie>,
    Vec<Skipped>,
    Vec<CookieMeta>,
    Vec<&'static str>,
);

#[derive(Serialize)]
pub(crate) struct PreviewView {
    pub(crate) token: String,
    pub(crate) target: String,
    pub(crate) accepted: usize,
    pub(crate) skipped: Vec<Skipped>,
    pub(crate) cookies: Vec<CookieMeta>,
    pub(crate) defaults: Vec<&'static str>,
    pub(crate) has_session: bool,
    pub(crate) warning: &'static str,
}

struct Pending {
    token: String,
    cookies: Vec<Cookie>,
    start_url: Url,
    domains: Vec<String>,
    expires_at: Instant,
}

static PREVIEW: OnceLock<Mutex<Option<Pending>>> = OnceLock::new();

fn pending() -> &'static Mutex<Option<Pending>> {
    PREVIEW.get_or_init(|| Mutex::new(None))
}

pub fn discard() {
    *pending().lock().unwrap_or_else(|p| p.into_inner()) = None;
}

/// Called only by the explicit shell button. `read` is invoked once at most and never retried.
pub fn preview_with_source(
    format: &str,
    address: &str,
    origin: &str,
    domain_list: &str,
    read: impl FnOnce() -> Result<String, String>,
) -> Result<PreviewView, String> {
    discard();
    let format = Format::parse(format)?;
    let start_url = policy::parse_start_url(address)?;
    let domains = policy::parse_domains(domain_list, &start_url)
        .map_err(|_| "Daftar domain tidak valid.".to_string())?;
    let header_origin = if format == Format::Header {
        Some(parse_origin(origin)?)
    } else {
        None
    };
    if !allowed_domain(start_url.host_str().unwrap_or_default(), &domains) {
        return Err("Alamat awal tidak ada dalam daftar domain yang diizinkan.".into());
    }
    if header_origin
        .as_ref()
        .is_some_and(|url| url.host_str() != start_url.host_str())
    {
        return Err("Origin header harus sama dengan host alamat awal.".into());
    }
    let text = read()?;
    if text.is_empty() {
        return Err("Clipboard kosong atau tidak berisi teks.".into());
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err("Clipboard melebihi batas 1 MB.".into());
    }
    let (cookies, skipped, metas, defaults) = match format {
        Format::Json => parse_json(&text, &domains)?,
        Format::Header => parse_header(
            &text,
            header_origin.as_ref().expect("validated header origin"),
            &domains,
        )?,
    };
    if cookies.is_empty() {
        return Err("Tidak ada cookie yang lolos validasi.".into());
    }
    let token = new_id().map_err(|_| "Pratinjau tidak bisa disiapkan.".to_string())?;
    let target = policy::origin(header_origin.as_ref().unwrap_or(&start_url));
    let timer_token = token.clone();
    let view = PreviewView {
        token: token.clone(),
        target,
        accepted: cookies.len(),
        skipped,
        cookies: metas,
        defaults,
        has_session: cookies.iter().any(|c| c.expires.is_none()),
        warning: "Cookie setara kunci akun. Clipboard mungkin menyimpan riwayat atau sinkronisasi; RJ Tools tidak mengosongkannya.",
    };
    *pending().lock().unwrap_or_else(|p| p.into_inner()) = Some(Pending {
        token,
        cookies,
        start_url,
        domains,
        expires_at: Instant::now() + PREVIEW_TTL,
    });
    std::thread::spawn(move || {
        std::thread::sleep(PREVIEW_TTL);
        let mut staged = pending().lock().unwrap_or_else(|p| p.into_inner());
        if staged
            .as_ref()
            .is_some_and(|p| p.token == timer_token && Instant::now() >= p.expires_at)
        {
            *staged = None;
        }
    });
    Ok(view)
}

fn parse_origin(input: &str) -> Result<Url, String> {
    let url = Url::parse(input.trim())
        .map_err(|_| "Origin target harus berupa origin HTTPS.".to_string())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "Origin target harus berupa origin HTTPS tanpa path, query, atau kredensial.".into(),
        );
    }
    Ok(url)
}

fn parse_json(text: &str, allowed: &[String]) -> Result<Parsed, String> {
    let root: Value =
        serde_json::from_str(text).map_err(|_| "JSON cookie tidak valid.".to_string())?;
    let entries = root
        .as_array()
        .ok_or("JSON harus berupa satu array cookie.")?;
    if entries.is_empty() || entries.len() > MAX_COOKIES {
        return Err("JSON harus berisi 1 sampai 500 cookie.".into());
    }
    let mut cookies = Vec::new();
    let mut skipped = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let number = index + 1;
        let object = entry
            .as_object()
            .ok_or_else(|| format!("Entri {number} harus berupa objek."))?;
        let name = required_string(object, "name", number)?;
        let value = required_string(object, "value", number)?;
        let raw_domain = required_string(object, "domain", number)?;
        if has_controls(name) || has_controls(value) || has_controls(raw_domain) {
            return Err(format!("Entri {number} memuat karakter kontrol."));
        }
        let dotted = raw_domain.starts_with('.');
        let domain = canonical_domain(raw_domain)
            .ok_or_else(|| format!("Entri {number}: domain tidak valid."))?;
        let host_only = match object.get("hostOnly") {
            Some(Value::Bool(v)) if *v == !dotted => *v,
            Some(Value::Bool(_)) => {
                skipped.push(Skipped {
                    entry: number,
                    reason: "hostOnly bertentangan dengan domain",
                });
                continue;
            }
            Some(_) => {
                skipped.push(Skipped {
                    entry: number,
                    reason: "hostOnly bukan boolean",
                });
                continue;
            }
            None => !dotted,
        };
        let Some(path) = object
            .get("path")
            .and_then(Value::as_str)
            .filter(|v| v.starts_with('/') && !has_controls(v))
        else {
            skipped.push(Skipped {
                entry: number,
                reason: "path tidak ada atau tidak valid",
            });
            continue;
        };
        let Some(secure) = object.get("secure").and_then(Value::as_bool) else {
            skipped.push(Skipped {
                entry: number,
                reason: "secure tidak ada atau bukan boolean",
            });
            continue;
        };
        let Some(http_only) = object.get("httpOnly").and_then(Value::as_bool) else {
            skipped.push(Skipped {
                entry: number,
                reason: "httpOnly tidak ada atau bukan boolean",
            });
            continue;
        };
        let same_site = match object.get("sameSite") {
            None | Some(Value::Null) => None,
            Some(Value::String(v)) if v.is_empty() || v.eq_ignore_ascii_case("unspecified") => None,
            Some(Value::String(v)) if v.eq_ignore_ascii_case("lax") => Some("Lax"),
            Some(Value::String(v)) if v.eq_ignore_ascii_case("strict") => Some("Strict"),
            Some(Value::String(v))
                if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("no_restriction") =>
            {
                Some("None")
            }
            Some(_) => {
                skipped.push(Skipped {
                    entry: number,
                    reason: "sameSite tidak dikenal atau bukan teks",
                });
                continue;
            }
        };
        if object.contains_key("partitionKey") {
            skipped.push(Skipped {
                entry: number,
                reason: "cookie berpartisi tidak didukung",
            });
            continue;
        }
        let expires = match object
            .get("expirationDate")
            .or_else(|| object.get("expires"))
        {
            None | Some(Value::Null) => None,
            Some(Value::Number(v)) => match v.as_f64() {
                Some(value) => Some(value),
                None => {
                    skipped.push(Skipped {
                        entry: number,
                        reason: "masa berlaku tidak valid",
                    });
                    continue;
                }
            },
            _ => {
                skipped.push(Skipped {
                    entry: number,
                    reason: "masa berlaku bukan angka",
                });
                continue;
            }
        };
        let session = match object.get("session") {
            None => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => {
                skipped.push(Skipped {
                    entry: number,
                    reason: "session bukan boolean",
                });
                continue;
            }
        };
        let expires = if session { None } else { expires };
        if expires.is_some_and(|time| !time.is_finite() || time <= unix_now()) {
            skipped.push(Skipped {
                entry: number,
                reason: "cookie sudah kedaluwarsa",
            });
            continue;
        }
        if name.is_empty()
            || !valid_name(name)
            || !valid_value(value)
            || name.len() + value.len() > MAX_COOKIE_BYTES
        {
            skipped.push(Skipped {
                entry: number,
                reason: "nama atau nilai cookie tidak valid atau terlalu panjang",
            });
            continue;
        }
        let local_host = domain == "localhost" || is_ip_literal(&domain);
        if !allowed_domain(&domain, allowed)
            || is_public_suffix(&domain)
            || (local_host && !host_only)
        {
            skipped.push(Skipped {
                entry: number,
                reason: "domain di luar cakupan atau public suffix",
            });
            continue;
        }
        if !prefix_valid(name, secure, host_only, path) || (same_site == Some("None") && !secure) {
            skipped.push(Skipped {
                entry: number,
                reason: "atribut cookie tidak memenuhi aturan keamanan",
            });
            continue;
        }
        cookies.push(Cookie {
            source_entry: number,
            name: name.into(),
            value: value.into(),
            domain,
            host_only,
            path: path.into(),
            secure,
            http_only,
            same_site,
            expires,
        });
    }
    reject_conflicting_duplicates(&mut cookies, &mut skipped);
    let metas = cookies.iter().map(meta).collect();
    Ok((cookies, skipped, metas, vec![]))
}

fn parse_header(text: &str, origin: &Url, allowed: &[String]) -> Result<Parsed, String> {
    if text.contains(['\r', '\n']) || has_controls(text) {
        return Err("Cookie header harus satu baris tanpa karakter kontrol.".into());
    }
    let line = text.trim();
    if line
        .get(..7)
        .is_some_and(|v| v.eq_ignore_ascii_case("Cookie:"))
    {
        // Header prefix is optional; whitespace after it is not part of a cookie pair.
    } else if line.to_ascii_lowercase().starts_with("set-cookie:")
        || line.to_ascii_lowercase().starts_with("authorization:")
    {
        return Err(
            "Tempel hanya satu header request Cookie:; Set-Cookie dan header lain ditolak.".into(),
        );
    }
    let line = if line
        .get(..7)
        .is_some_and(|v| v.eq_ignore_ascii_case("Cookie:"))
    {
        line[7..].trim()
    } else {
        line
    };
    if line.is_empty() {
        return Err("Cookie header kosong.".into());
    }
    let host = origin
        .host_str()
        .ok_or("Origin target tidak valid.")?
        .to_ascii_lowercase();
    if !allowed_domain(&host, allowed) || is_public_suffix(&host) {
        return Err("Host origin tidak ada dalam daftar domain yang diizinkan.".into());
    }
    let mut cookies = Vec::new();
    for (index, pair) in line.split(';').enumerate() {
        if index >= MAX_COOKIES {
            return Err("Cookie header melebihi 500 cookie.".into());
        }
        let (name, value) = pair
            .trim()
            .split_once('=')
            .ok_or("Cookie header harus berisi pasangan name=value.")?;
        let (name, value) = (name.trim(), value.trim());
        if !valid_name(name) || !valid_value(value) || name.len() + value.len() > MAX_COOKIE_BYTES {
            return Err(format!("Pasangan cookie {} tidak valid.", index + 1));
        }
        if is_header_attribute(name) {
            return Err("Atribut cookie tidak diizinkan di header request.".into());
        }
        if !prefix_valid(name, true, true, "/") {
            return Err(format!(
                "Pasangan cookie {} tidak memenuhi aturan prefix.",
                index + 1
            ));
        }
        cookies.push(Cookie {
            source_entry: index + 1,
            name: name.into(),
            value: value.into(),
            domain: host.clone(),
            host_only: true,
            path: "/".into(),
            secure: true,
            http_only: true,
            same_site: Some("Strict"),
            expires: None,
        });
    }
    if cookies.is_empty() {
        return Err("Cookie header tidak berisi cookie.".into());
    }
    let mut skipped = vec![];
    reject_conflicting_duplicates(&mut cookies, &mut skipped);
    let metas = cookies.iter().map(meta).collect();
    Ok((
        cookies,
        skipped,
        metas,
        vec![
            "domain host-only dari origin",
            "path /",
            "Secure",
            "HttpOnly",
            "SameSite=Strict",
            "masa berlaku session",
        ],
    ))
}

fn required_string<'a>(
    object: &'a serde_json::Map<String, Value>,
    key: &'static str,
    entry: usize,
) -> Result<&'a str, String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Entri {entry}: field {key} wajib berupa teks."))
}

fn canonical_domain(input: &str) -> Option<String> {
    let value = input
        .strip_prefix('.')
        .unwrap_or(input)
        .trim_end_matches('.');
    if value.is_empty()
        || value.starts_with('.')
        || value.contains("..")
        || value.contains(['/', '@', '?', '#'])
        || has_controls(value)
        || value.chars().any(char::is_whitespace)
    {
        return None;
    }
    if value.contains(':') && !value.starts_with('[') {
        return None;
    }
    let url = Url::parse(&format!("https://{value}/")).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    (url.path() == "/"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(host)
}

fn allowed_domain(domain: &str, allowed: &[String]) -> bool {
    allowed.iter().any(|scope| {
        domain == scope
            || domain
                .strip_suffix(scope)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

fn is_public_suffix(domain: &str) -> bool {
    domain != "localhost" && !is_ip_literal(domain) && psl::domain_str(domain).is_none()
}

fn is_ip_literal(domain: &str) -> bool {
    domain
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or(domain)
        .parse::<std::net::IpAddr>()
        .is_ok()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn valid_value(value: &str) -> bool {
    value.bytes().all(|b| {
        b == 0x21
            || (0x23..=0x2b).contains(&b)
            || (0x2d..=0x3a).contains(&b)
            || (0x3c..=0x5b).contains(&b)
            || (0x5d..=0x7e).contains(&b)
    })
}

fn has_controls(value: &str) -> bool {
    value.chars().any(char::is_control)
}

fn prefix_valid(name: &str, secure: bool, host_only: bool, path: &str) -> bool {
    (!name.starts_with("__Secure-") || secure)
        && (!name.starts_with("__Host-") || (secure && host_only && path == "/"))
}

fn is_header_attribute(name: &str) -> bool {
    [
        "domain",
        "path",
        "expires",
        "max-age",
        "samesite",
        "secure",
        "httponly",
        "partitioned",
    ]
    .iter()
    .any(|item| name.eq_ignore_ascii_case(item))
}

fn reject_conflicting_duplicates(cookies: &mut Vec<Cookie>, skipped: &mut Vec<Skipped>) {
    let mut groups: HashMap<(String, String, String), Vec<usize>> = HashMap::new();
    for (index, cookie) in cookies.iter().enumerate() {
        groups
            .entry((
                cookie.name.clone(),
                cookie.domain.clone(),
                cookie.path.clone(),
            ))
            .or_default()
            .push(index);
    }
    let mut remove = vec![false; cookies.len()];
    for indices in groups.values().filter(|v| v.len() > 1) {
        let first = &cookies[indices[0]].value;
        let conflict = indices.iter().any(|i| cookies[*i].value != *first);
        for index in indices {
            remove[*index] = true;
            skipped.push(Skipped {
                entry: cookies[*index].source_entry,
                reason: if conflict {
                    "nama, domain, dan path bertabrakan"
                } else {
                    "cookie duplikat"
                },
            });
        }
    }
    let mut index = 0;
    cookies.retain(|_| {
        let keep = !remove[index];
        index += 1;
        keep
    });
}

fn meta(cookie: &Cookie) -> CookieMeta {
    CookieMeta {
        name: cookie.name.chars().take(80).collect(),
        domain: if cookie.host_only {
            cookie.domain.clone()
        } else {
            format!(".{}", cookie.domain)
        },
        path: cookie.path.clone(),
        expires: cookie
            .expires
            .map_or_else(|| "session".into(), |value| value.to_string()),
        secure: cookie.secure,
        http_only: cookie.http_only,
        same_site: cookie.same_site.unwrap_or("unspecified").into(),
    }
}

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

pub fn take(token: &str) -> Result<PendingImport, String> {
    let staged = pending()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .ok_or("Pratinjau cookie sudah tidak berlaku; tempel ulang.")?;
    if staged.token != token || Instant::now() > staged.expires_at {
        return Err("Pratinjau cookie sudah tidak berlaku; tempel ulang.".into());
    }
    Ok(PendingImport {
        cookies: staged.cookies,
        start_url: staged.start_url,
        domains: staged.domains,
    })
}

pub(crate) struct PendingImport {
    pub(crate) cookies: Vec<Cookie>,
    pub(crate) start_url: Url,
    pub(crate) domains: Vec<String>,
}

/// Builds only CDP params; callers must never serialize or report errors containing them.
pub fn set_cookie_params(cookie: &Cookie, scheme: &str) -> Value {
    let mut params = json!({ "name": cookie.name, "value": cookie.value, "path": cookie.path, "secure": cookie.secure, "httpOnly": cookie.http_only });
    if let Some(site) = cookie.same_site {
        params["sameSite"] = json!(site);
    }
    if let Some(expires) = cookie.expires {
        params["expires"] = json!(expires);
    }
    if cookie.host_only {
        let url = format!("{scheme}://{}/", cookie.domain);
        params["url"] = json!(url);
    } else {
        params["domain"] = json!(format!(".{}", cookie.domain));
    }
    params
}

#[cfg(windows)]
pub fn read_clipboard_text() -> Result<String, String> {
    use std::slice;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    struct ClipboardOpen;
    impl Drop for ClipboardOpen {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }
    struct GlobalLocked(HGLOBAL);
    impl Drop for GlobalLocked {
        fn drop(&mut self) {
            unsafe {
                let _ = GlobalUnlock(self.0);
            }
        }
    }

    unsafe {
        OpenClipboard(None).map_err(|_| "Clipboard tidak bisa dibaca.".to_string())?;
        let _open = ClipboardOpen;
        IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32)
            .map_err(|_| "Clipboard kosong atau tidak berisi teks.".to_string())?;
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32)
            .map_err(|_| "Clipboard tidak bisa dibaca.".to_string())?;
        let memory = HGLOBAL(handle.0);
        let size = GlobalSize(memory);
        if size == 0 || size > (MAX_TEXT_BYTES + 2) * 2 || size & 1 != 0 {
            return Err("Clipboard melebihi batas atau format teks tidak valid.".into());
        }
        let ptr = GlobalLock(memory).cast::<u16>();
        if ptr.is_null() {
            return Err("Clipboard tidak bisa dibaca.".into());
        }
        let _locked = GlobalLocked(memory);
        let units = slice::from_raw_parts(ptr, size / 2);
        let length = units
            .iter()
            .position(|u| *u == 0)
            .ok_or("Clipboard teks tidak diakhiri dengan benar.")?;
        String::from_utf16(&units[..length])
            .map_err(|_| "Clipboard teks Unicode tidak valid.".into())
    }
}

#[cfg(not(windows))]
pub fn read_clipboard_text() -> Result<String, String> {
    Err("Impor clipboard hanya tersedia di Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const JSON_VALUE: &str = concat!("fake", "-json-secret");
    const HEADER_VALUE: &str = concat!("fake", "-header-secret");
    const SECOND_VALUE: &str = concat!("abc", "==");
    const SKIPPED_VALUE: &str = concat!("fake", "-skipped-secret");
    const CDP_VALUE: &str = concat!("fake", "-cdp-secret");

    fn json_input() -> String {
        json!([{
            "name": "sid", "value": JSON_VALUE, "domain": "example.test", "path": "/",
            "secure": true, "httpOnly": true, "sameSite": "Strict", "hostOnly": true
        }])
        .to_string()
    }

    fn parse_sample(format: &str, text: &str, origin: &str) -> Result<PreviewView, String> {
        preview_with_source(
            format,
            "https://example.test/",
            origin,
            "example.test",
            || Ok(text.into()),
        )
    }

    #[test]
    fn json_preview_never_contains_cookie_values() {
        let input = json_input();
        let preview = parse_sample("json", &input, "").unwrap();
        let safe = serde_json::to_string(&preview).unwrap();
        assert_eq!(preview.accepted, 1);
        assert!(!safe.contains(JSON_VALUE));
        discard();
    }

    #[test]
    fn header_preview_applies_strict_attributes_and_never_contains_values() {
        let header = format!("Cookie: sid={HEADER_VALUE}; token={SECOND_VALUE}");
        let preview = parse_sample("header", &header, "https://example.test").unwrap();
        let safe = serde_json::to_string(&preview).unwrap();
        assert_eq!(preview.accepted, 2);
        assert_eq!(preview.defaults.len(), 6);
        assert!(preview.cookies.iter().all(|cookie| cookie.secure
            && cookie.http_only
            && cookie.same_site == "Strict"
            && cookie.path == "/"));
        assert!(!safe.contains(HEADER_VALUE) && !safe.contains(SECOND_VALUE));
        discard();
    }

    #[test]
    fn preview_reports_skips_without_returning_the_skipped_value() {
        let mut input: Value = serde_json::from_str(&json_input()).unwrap();
        input.as_array_mut().unwrap().push(json!({
            "name": "skip", "value": SKIPPED_VALUE, "domain": "example.test", "path": "/", "secure": true
        }));
        let input = input.to_string();
        let preview = parse_sample("json", &input, "").unwrap();
        let safe = serde_json::to_string(&preview).unwrap();
        assert_eq!(preview.accepted, 1);
        assert_eq!(preview.skipped.len(), 1);
        assert!(!safe.contains(SKIPPED_VALUE));
        discard();
    }

    #[test]
    fn cdp_params_keep_cookie_scope_and_only_internal_value() {
        let cookie = Cookie {
            source_entry: 1,
            name: "sid".into(),
            value: CDP_VALUE.into(),
            domain: "example.test".into(),
            host_only: false,
            path: "/app".into(),
            secure: true,
            http_only: true,
            same_site: Some("Lax"),
            expires: None,
        };
        let params = set_cookie_params(&cookie, "https");
        assert_eq!(params["domain"], ".example.test");
        assert_eq!(params["path"], "/app");
        assert_eq!(params["secure"], true);
        assert_eq!(params["httpOnly"], true);
        assert_eq!(params["sameSite"], "Lax");
        assert!(params.get("url").is_none());
        assert!(params["value"].as_str() == Some(CDP_VALUE));
    }

    #[test]
    fn clipboard_source_is_invoked_once_after_valid_metadata() {
        let calls = Cell::new(0);
        let result =
            preview_with_source("json", "https://example.test", "", "example.test", || {
                calls.set(calls.get() + 1);
                Ok(json_input())
            });
        assert!(result.is_ok());
        assert_eq!(calls.get(), 1);
        discard();
    }

    #[test]
    fn invalid_format_does_not_read_clipboard() {
        let calls = Cell::new(0);
        let result =
            preview_with_source("text", "https://example.test", "", "example.test", || {
                calls.set(calls.get() + 1);
                Ok(json_input())
            });
        assert!(result.is_err());
        assert_eq!(calls.get(), 0);
        discard();
    }

    #[test]
    fn rejects_malformed_headers_attributes_and_public_suffixes() {
        assert!(parse_sample(
            "header",
            "Cookie: sid=1\nAuthorization: Bearer x",
            "https://example.test"
        )
        .is_err());
        assert!(parse_sample("header", "Cookie: sid=1; Path=/", "https://example.test").is_err());
        let public_suffix_input = json_input().replace("example.test", "com");
        assert!(
            preview_with_source("json", "https://com", "", "com", || Ok(public_suffix_input))
                .is_err()
        );
        discard();
    }

    #[test]
    fn header_requires_https_origin_in_allowed_scope() {
        assert!(parse_sample("header", "Cookie: sid=1", "http://example.test").is_err());
        assert!(parse_sample("header", "Cookie: sid=1", "https://other.test").is_err());
        discard();
    }
}
