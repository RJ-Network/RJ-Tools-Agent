//! Cookie import is shell-only. The pasted text and the cookie values stay in the Rust memory of one command:
//! never in app state, notices, errors, logs or agent replies. Nothing that holds them derives `Debug`.

use rj_core::policy;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Url;

const MAX_TEXT_BYTES: usize = 1_048_576;
const MAX_COOKIES: usize = 500;
const MAX_COOKIE_BYTES: usize = 4096;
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

struct Skipped {
    entry: usize,
    reason: &'static str,
}

type Parsed = (Vec<Cookie>, Vec<Skipped>);

/// What one paste may write into one account, all checks passed.
pub(crate) struct Import {
    pub(crate) cookies: Vec<Cookie>,
    pub(crate) skipped: usize,
    pub(crate) page: Url,
}

/// `shown` is the origin the dialog displayed; `current` is the origin Rust knows for the account's page.
/// Cookies are scoped from `current` only; `shown` just has to be identical, so the user wrote where they
/// were told. `domains` is the account's own list: a paste never widens it.
pub fn parse_paste(text: &str, shown: &str, current: &str, domains: &[String]) -> Result<Import, String> {
    if shown != current {
        return Err("Halaman akun sudah berpindah. Tutup dialog, buka lagi, lalu periksa tujuannya.".into());
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err("Teks cookie melebihi batas 1 MB.".into());
    }
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("Kolom cookie masih kosong.".into());
    }
    let page = policy::parse_start_url(current).map_err(|_| "Halaman ini tidak bisa menerima cookie.".to_string())?;
    if !allowed_domain(page.host_str().unwrap_or_default(), domains) {
        return Err("Situs halaman ini tidak ada dalam daftar domain akun.".into());
    }
    let (cookies, skipped) = if text.starts_with('[') {
        parse_json(text, domains)?
    } else {
        parse_header(text, &parse_origin(current)?, domains)?
    };
    if cookies.is_empty() {
        let first = skipped.first().map_or_else(String::new, |s| format!(" Entri {}: {}.", s.entry, s.reason));
        return Err(format!("Tidak ada cookie yang lolos validasi.{first}"));
    }
    Ok(Import { cookies, skipped: skipped.len(), page })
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
    Ok((cookies, skipped))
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
    Ok((cookies, skipped))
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

pub(crate) fn is_public_suffix(domain: &str) -> bool {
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

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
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

#[cfg(test)]
mod tests {
    use super::*;

    const JSON_VALUE: &str = concat!("fake", "-json-secret");
    const HEADER_VALUE: &str = concat!("fake", "-header-secret");
    const SKIPPED_VALUE: &str = concat!("fake", "-skipped-secret");
    const CDP_VALUE: &str = concat!("fake", "-cdp-secret");
    const PAGE: &str = "https://example.test";

    fn domains() -> Vec<String> {
        vec!["example.test".into()]
    }

    fn entry(name: &str) -> Value {
        json!({ "name": name, "value": JSON_VALUE, "domain": "example.test", "path": "/", "secure": true, "httpOnly": true, "sameSite": "Lax" })
    }

    fn paste(text: &str) -> Result<Import, String> {
        parse_paste(text, PAGE, PAGE, &domains())
    }

    /// The error text of a refused paste; it must never quote a value.
    fn refused(result: Result<Import, String>) -> String {
        let Err(message) = result else { panic!("accepted") };
        for value in [JSON_VALUE, HEADER_VALUE, SKIPPED_VALUE] {
            assert!(!message.contains(value), "value in error");
        }
        message
    }

    #[test]
    fn format_is_detected_from_the_first_character() {
        let json = paste(&format!("\u{feff} \r\n{}\n", json!([entry("sid")]))).unwrap();
        assert_eq!((json.cookies.len(), json.skipped, json.cookies[0].same_site), (1, 0, Some("Lax")));
        for text in [format!("Cookie: sid={HEADER_VALUE}; b=2\n"), format!("  sid={HEADER_VALUE}; b=2")] {
            let header = paste(&text).unwrap();
            assert_eq!(header.cookies.len(), 2);
            assert!(header.cookies.iter().all(|c| c.secure && c.http_only && c.host_only && c.same_site == Some("Strict") && c.path == "/" && c.domain == "example.test" && c.expires.is_none()));
        }
        refused(paste(&format!("{{\"name\":\"sid\",\"value\":\"{JSON_VALUE}\"}}")));
        refused(paste(&format!("[{{\"value\":\"{JSON_VALUE}\"")));
        assert_eq!(refused(paste(" \n ")), "Kolom cookie masih kosong.");
    }

    #[test]
    fn another_origin_is_refused_before_the_text_is_looked_at() {
        let text = json!([entry("sid")]).to_string();
        for shown in ["https://sub.example.test", "http://example.test", "https://example.test:444", "https://other.test", "https://example.test/", ""] {
            assert!(refused(parse_paste(&text, shown, PAGE, &domains())).starts_with("Halaman akun sudah berpindah"), "{shown}");
            assert!(refused(parse_paste("garbage", shown, PAGE, &domains())).starts_with("Halaman akun sudah berpindah"), "{shown}");
        }
        // The page itself must be one the account may use, and an address that can take cookies.
        refused(parse_paste(&text, "https://other.test", "https://other.test", &domains()));
        refused(parse_paste(&text, "https://evilexample.test", "https://evilexample.test", &domains()));
        refused(parse_paste(&text, "about:", "about:", &domains()));
        refused(parse_paste(&text, "http://example.test", "http://example.test", &domains()));
        // A Cookie header needs HTTPS, also on this computer.
        refused(parse_paste(&format!("a={HEADER_VALUE}"), "http://localhost", "http://localhost", &["localhost".into()]));
    }

    #[test]
    fn the_account_domains_and_public_suffixes_still_limit_cookies() {
        let mut other = entry("o");
        other["domain"] = json!("other.test");
        let mixed = paste(&json!([entry("sid"), other.clone()]).to_string()).unwrap();
        assert_eq!((mixed.cookies.len(), mixed.skipped), (1, 1));
        refused(paste(&json!([other]).to_string()));
        let suffix = json!([entry("sid")]).to_string().replace("example.test", "com");
        refused(parse_paste(&suffix, "https://com", "https://com", &["com".into()]));
    }

    #[test]
    fn size_and_count_limits_hold() {
        refused(paste(&"x".repeat(MAX_TEXT_BYTES + 1)));
        let many = |n: usize| Value::Array((0..n).map(|i| entry(&format!("c{i}"))).collect()).to_string();
        assert_eq!(paste(&many(MAX_COOKIES)).unwrap().cookies.len(), MAX_COOKIES);
        refused(paste(&many(MAX_COOKIES + 1)));
        let pairs = |n: usize| (0..n).map(|i| format!("c{i}=1")).collect::<Vec<_>>().join("; ");
        assert_eq!(paste(&pairs(MAX_COOKIES)).unwrap().cookies.len(), MAX_COOKIES);
        refused(paste(&pairs(MAX_COOKIES + 1)));
        refused(paste(&format!("a={}", "v".repeat(MAX_COOKIE_BYTES))));
    }

    #[test]
    fn malformed_headers_and_skipped_entries_never_quote_values() {
        refused(paste(&format!("Cookie: sid={HEADER_VALUE}\nAuthorization: Bearer x")));
        refused(paste(&format!("Set-Cookie: sid={HEADER_VALUE}")));
        refused(paste(&format!("Cookie: sid={HEADER_VALUE}; Path=/")));
        let bad = json!([{ "name": "skip", "value": SKIPPED_VALUE, "domain": "example.test", "path": "/", "secure": true }]);
        assert!(refused(paste(&bad.to_string())).contains("Entri 1: httpOnly"));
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
}
