//! A built-in site is plain data (a manifest). The core reads it; it never runs module code.

use crate::policy::parse_start_url;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Terms {
    pub url: Option<String>,
    pub checked_on: Option<String>,
    pub manual: String,
    pub agent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Site {
    pub id: String,
    pub name: String,
    /// `None`: the user types the address when adding an account.
    pub start_url: Option<String>,
    pub allowed_domains: Vec<String>,
    pub login_domains: Vec<String>,
    pub terms: Terms,
    pub agent_max: String,
    pub upload_folders: Vec<String>,
}

/// Parse and check every registered manifest. A bad manifest stops the app at start-up, not later.
pub fn load(manifests: &[&str]) -> Result<Vec<Site>, String> {
    let mut sites: Vec<Site> = vec![];
    for text in manifests {
        let site: Site = serde_json::from_str(text).map_err(|e| format!("manifest platform rusak: {e}"))?;
        if site.id.is_empty() || !site.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(format!("id platform tidak valid: '{}'", site.id));
        }
        if sites.iter().any(|s| s.id == site.id) {
            return Err(format!("id platform ganda: {}", site.id));
        }
        if let Some(url) = &site.start_url {
            parse_start_url(url).map_err(|e| format!("platform {}: {e}", site.id))?;
        }
        if !matches!(site.agent_max.as_str(), "none" | "read" | "act") {
            return Err(format!("platform {}: agentMax tidak dikenal", site.id));
        }
        // A platforme without a fixed address covers any site, whose terms nobody can have checked in advance.
        if site.start_url.is_none() && site.agent_max != "none" {
            return Err(format!("platform {}: platform tanpa alamat tetap harus agentMax 'none'", site.id));
        }
        // `agentMax`, `terms` and `loginDomains` are records only: since the user's decision of 30 November
        // 2026 the gate does not limit agents by site. A claim of agent access still needs a dated terms check.
        if site.agent_max != "none" && (!matches!(site.terms.agent.as_str(), "allowed" | "risk-accepted") || site.terms.checked_on.is_none()) {
            return Err(format!("platform {}: agentMax memerlukan cek Terms agent yang bertanggal", site.id));
        }
        sites.push(site);
    }
    Ok(sites)
}

#[cfg(test)]
mod tests {
    use super::*;
    const OK: &str = r#"{"id":"a","name":"A","startUrl":null,"allowedDomains":[],"loginDomains":[],"terms":{"url":null,"checkedOn":null,"manual":"unchecked","agent":"unchecked"},"agentMax":"none","uploadFolders":[]}"#;

    #[test]
    fn rejects_duplicates_unknown_fields_and_unbacked_agent_claims() {
        assert_eq!(load(&[OK]).unwrap().len(), 1);
        assert!(load(&[OK, OK]).is_err());
        let act = OK.replace("\"agentMax\":\"none\"", "\"agentMax\":\"act\"");
        let fixed = act.replace("\"startUrl\":null", "\"startUrl\":\"https://a.com/\"");
        let checked = |text: &str| text.replace("\"checkedOn\":null", "\"checkedOn\":\"2026-11-30\"").replace("\"agent\":\"unchecked\"", "\"agent\":\"allowed\"");
        assert!(load(&[&act]).is_err(), "no terms record");
        assert!(load(&[&fixed]).is_err(), "no terms record");
        assert!(load(&[&checked(&act)]).is_err(), "any site cannot be pre-checked");
        assert!(load(&[&checked(&fixed)]).is_ok());
        assert!(load(&[&OK.replace("\"agentMax\":\"none\"", "\"agentMax\":\"admin\"")]).is_err());
        assert!(load(&[&OK.replace("\"name\":\"A\"", "\"name\":\"A\",\"script\":\"x\"")]).is_err());
        assert!(load(&[&OK.replace("\"startUrl\":null", "\"startUrl\":\"http://tauri.localhost\"")]).is_err());
    }
}
