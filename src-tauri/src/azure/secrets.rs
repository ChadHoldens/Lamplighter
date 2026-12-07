//! Expiry dates for Key Vault secrets, certificates and keys, and for the client secrets and
//! certificates on app registrations you own.
//!
//! Only names and dates are read. Lamplighter calls the *list* endpoints, which never include
//! secret values, and never calls "get secret". Secret names are shown in the window but are
//! not written to the log.

use crate::limits::DayBand;
use chrono::{DateTime, TimeZone, Utc};
use serde::Deserialize;
use serde_json::Value;

use super::checks::{self, Credential, ExpiryReport};
use super::client::{Arm, AzError};
use crate::model::*;

const VAULT_API: &str = "7.4";
const GRAPH: &str = "https://graph.microsoft.com/v1.0";
const MAX_PAGES: usize = 200;

// ---------- Key Vault ----------

#[derive(Debug, Default)]
pub struct VaultScan {
    pub items: Vec<Credential>,
    /// Enabled items with no expiry date set.
    pub undated: usize,
    /// Every item, enabled or not, for the vault's item list and search.
    pub all: Vec<VaultItem>,
    /// Pages read across the three lists (Key Vault sends 25 items a page at most).
    pub pages: usize,
}

/// Key Vault object names: letters, digits and dashes, 1 to 127 characters.
fn valid_item_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 127 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The Azure portal page for one secret, key or certificate. `uri` must be an item address on a
/// real vault host (as listed by the last check); anything else gets no link.
pub fn vault_item_url(tenant_id: &str, kind: &str, uri: &str) -> Option<String> {
    let (blade, path) = match kind {
        "secret" => ("Secret", "secrets"),
        "key" => ("Key", "keys"),
        "certificate" => ("Certificate", "certificates"),
        _ => return None,
    };
    let safe_tenant = !tenant_id.is_empty() && tenant_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let (base, name) = uri.rsplit_once(&format!("/{path}/"))?;
    if !safe_tenant || vault_base(base).as_deref() != Some(base) || !valid_item_name(name) {
        return None;
    }
    Some(format!("https://portal.azure.com/#@{tenant_id}/asset/Microsoft_Azure_KeyVault/{blade}/{uri}"))
}

/// "https://kv-name.vault.azure.net/" → "https://kv-name.vault.azure.net", if it really is a vault address.
/// The token is only ever sent to hosts that pass this.
pub fn vault_base(uri: &str) -> Option<String> {
    let base = uri.trim().trim_end_matches('/');
    let host = base.strip_prefix("https://")?;
    let ok = host.len() > ".vault.azure.net".len()
        && host.ends_with(".vault.azure.net")
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    ok.then(|| base.to_string())
}

pub async fn scan_vault(client: &Arm, base: &str) -> Result<VaultScan, AzError> {
    let mut scan = VaultScan::default();
    for (path, what) in [("secrets", "Secret"), ("certificates", "Certificate"), ("keys", "Key")] {
        let mut url = format!("{base}/{path}?api-version={VAULT_API}&maxresults=25");
        for _ in 0..MAX_PAGES {
            let page = client.get_url(&url).await?;
            scan.pages += 1;
            read_vault_page(&page, base, what, &mut scan);
            match page["nextLink"].as_str().and_then(|next| vault_next_page(next, base, path)) {
                Some(next) => url = next,
                None => break,
            }
        }
    }
    Ok(scan)
}

/// Key Vault's link to a list's next page, rebuilt on the vault's own address. Key Vault writes it
/// with the port, `https://kv-name.vault.azure.net:443/secrets?…&$skiptoken=…`, so comparing it
/// with the vault address as text stopped every list after its first 25 items. The token goes with
/// the request, so a link anywhere but the same list on the same vault, over https on port 443,
/// gets no next page.
fn vault_next_page(next: &str, base: &str, path: &str) -> Option<String> {
    let url = reqwest::Url::parse(next).ok()?;
    let host = base.strip_prefix("https://")?;
    let same_list = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| h.eq_ignore_ascii_case(host))
        && url.port_or_known_default() == Some(443)
        && url.path().trim_end_matches('/').eq_ignore_ascii_case(&format!("/{path}"))
        && url.fragment().is_none();
    if !same_list {
        return None;
    }
    let mut query = url.query().unwrap_or_default().to_string();
    if !url.query_pairs().any(|(k, _)| k == "api-version") {
        query = if query.is_empty() { format!("api-version={VAULT_API}") } else { format!("{query}&api-version={VAULT_API}") };
    }
    Some(format!("{base}/{path}?{query}"))
}

fn read_vault_page(page: &Value, base: &str, what: &'static str, scan: &mut VaultScan) {
    let now = Utc::now();
    let path = match what {
        "Secret" => "secrets",
        "Certificate" => "certificates",
        _ => "keys",
    };
    for item in page["value"].as_array().into_iter().flatten() {
        // A certificate keeps a "managed" secret and key of the same name: count the certificate once.
        if item["managed"].as_bool() == Some(true) {
            continue;
        }
        let attributes = &item["attributes"];
        let enabled = attributes["enabled"].as_bool() != Some(false);
        let id = item["id"].as_str().or_else(|| item["kid"].as_str()).unwrap_or_default();
        let name = id.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string();
        let expires = attributes["exp"].as_i64().and_then(|t| Utc.timestamp_opt(t, 0).single());
        if valid_item_name(&name) {
            scan.all.push(VaultItem {
                name: name.clone(),
                kind: match what {
                    "Secret" => "secret",
                    "Certificate" => "certificate",
                    _ => "key",
                },
                uri: format!("{base}/{path}/{name}"),
                enabled,
                expires: expires.map(|d| d.format("%-d %b %Y").to_string()),
                expiry_level: expires.map(|d| {
                    if d <= now {
                        Level::Error
                    } else if d - now <= chrono::Duration::days(30) {
                        Level::Warning
                    } else {
                        Level::Ok
                    }
                }),
                updated: attributes["updated"].as_i64().and_then(|t| Utc.timestamp_opt(t, 0).single()).map(|d| d.format("%-d %b %Y").to_string()),
                content_type: item["contentType"].as_str().filter(|s| !s.is_empty()).map(|s| s.chars().take(100).collect()),
                tags: item["tags"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .take(20)
                    .map(|(k, v)| format!("{k}: {}", v.as_str().unwrap_or_default()).chars().take(100).collect())
                    .collect(),
            });
        }
        if !enabled {
            continue;
        }
        match expires {
            Some(expires) => scan.items.push(Credential { name, what, family: what, expires }),
            None => scan.undated += 1,
        }
    }
}

/// Adds a vault's expiry findings to its card (built from Resource Health beforehand).
pub fn apply_vault(res: &mut Resource, scan: &Result<VaultScan, AzError>, now: DateTime<Utc>, days: DayBand) {
    res.links = vec![Link::Secrets, Link::Portal, Link::Diagnose];
    match scan {
        Ok(scan) => {
            let mut all = scan.all.clone();
            all.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.kind.cmp(b.kind)));
            res.vault_items = Some(all);
            let report = checks::expiries(&scan.items, now, false, &format!("In {}.", res.name), days);
            let total = scan.items.len() + scan.undated;
            apply_report(res, report, total, scan.undated, "items", now);
        }
        Err(e) => {
            eprintln!("[lamplighter] Key Vault {} couldn't be listed: {e}", res.name);
            res.note = Some(vault_error_note(e).to_string());
            if res.issues.is_empty() {
                res.status_text = "Can’t read expiry dates".to_string();
            }
        }
    }
}

fn vault_error_note(e: &AzError) -> &'static str {
    match e {
        AzError::Status { status: 403, code } if code.contains("Firewall") => {
            "The vault’s firewall doesn’t allow this computer, so its expiry dates weren’t read."
        }
        AzError::Status { status: 403, .. } => {
            "Your account can’t list this vault’s contents, so its expiry dates weren’t read. The Key Vault Reader role is enough, and it can’t see secret values."
        }
        AzError::Status { status: 401, .. } => "Azure didn’t accept the sign-in for this vault. Run “az login” again.",
        AzError::Network(_) => "Couldn’t reach this vault. It may only be reachable from a private network.",
        _ => "Couldn’t read this vault’s expiry dates.",
    }
}

// ---------- App registrations (Microsoft Graph) ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphApp {
    #[serde(rename = "@odata.type", default)]
    odata_type: String,
    #[serde(default)]
    app_id: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    password_credentials: Option<Vec<GraphCredential>>,
    #[serde(default)]
    key_credentials: Option<Vec<GraphCredential>>,
}

/// Only these fields are kept; the rest (including a client secret's "hint") is dropped on parse.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphCredential {
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    end_date_time: Option<String>,
    #[serde(default)]
    key_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppRegistration {
    pub app_id: String,
    pub name: String,
    pub credentials: Vec<Credential>,
    pub secrets: usize,
    pub certificates: usize,
}

pub(crate) fn is_guid(s: &str) -> bool {
    s.len() == 36 && s.chars().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

fn credential(c: &GraphCredential, what: &'static str, family: &'static str) -> Option<Credential> {
    let expires = DateTime::parse_from_rfc3339(c.end_date_time.as_deref()?).ok()?.with_timezone(&Utc);
    let name = match c.display_name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => n.to_string(),
        None => format!("unnamed {}", c.key_id.as_deref().unwrap_or_default().get(..8).unwrap_or("")).trim().to_string(),
    };
    Some(Credential { name, what, family, expires })
}

fn parse_app(app: GraphApp) -> Option<AppRegistration> {
    if app.odata_type != "#microsoft.graph.application" {
        return None;
    }
    let app_id = app.app_id.filter(|id| is_guid(id))?;
    let passwords = app.password_credentials.unwrap_or_default();
    let keys = app.key_credentials.unwrap_or_default();
    let mut credentials: Vec<Credential> = passwords.iter().filter_map(|c| credential(c, "Client secret", "password")).collect();
    credentials.extend(keys.iter().filter_map(|c| credential(c, "Certificate", "key")));
    if credentials.is_empty() {
        return None; // nothing that can expire
    }
    Some(AppRegistration {
        name: app.display_name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| app_id.clone()),
        app_id,
        credentials,
        secrets: passwords.len(),
        certificates: keys.len(),
    })
}

/// App registrations the signed-in person owns. Their own login decides which those are.
pub async fn owned_apps(graph: &Arm) -> Result<Vec<AppRegistration>, AzError> {
    let mut apps = Vec::new();
    let mut url = format!("{GRAPH}/me/ownedObjects?$top=100");
    for _ in 0..MAX_PAGES {
        let page = graph.get_url(&url).await?;
        for v in page["value"].as_array().into_iter().flatten() {
            if let Some(app) = serde_json::from_value::<GraphApp>(v.clone()).ok().and_then(parse_app) {
                apps.push(app);
            }
        }
        match page["@odata.nextLink"].as_str() {
            Some(next) if next.starts_with("https://graph.microsoft.com/") => url = next.to_string(),
            _ => break,
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(apps)
}

pub fn app_resource(app: &AppRegistration, now: DateTime<Utc>, days: DayBand) -> Resource {
    let report = checks::expiries(
        &app.credentials,
        now,
        true,
        "There’s no newer one on this app registration yet. Add one, and update whatever signs in with it.",
        days,
    );
    let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let mut parts = Vec::new();
    if app.secrets > 0 {
        parts.push(count(app.secrets, "client secret", "client secrets"));
    }
    if app.certificates > 0 {
        parts.push(count(app.certificates, "certificate", "certificates"));
    }
    let mut res = Resource {
        id: format!("/applications/{}", app.app_id),
        name: app.name.clone(),
        kind: ResourceKind::AppRegistration,
        type_label: ResourceKind::AppRegistration.label().to_string(),
        subtitle: format!("App Registration · {}", parts.join(", ")),
        address: None,
        subscription_id: String::new(),
        resource_group: String::new(),
        location: String::new(),
        level: Level::Ok,
        status_text: String::new(),
        issues: Vec::new(),
        passed: Vec::new(),
        stats: Vec::new(),
        rings: Vec::new(),
        facts: vec![
            Fact { label: "Application (client) ID".into(), value: app.app_id.clone() },
            Fact { label: "Credentials".into(), value: parts.join(", ") },
            Fact { label: "Directory".into(), value: "Entra ID".into() },
        ],
        hourly: Vec::new(),
        links: vec![Link::Credentials],
        actions: Vec::new(),
        targets: Vec::new(),
        expiries: Vec::new(),
        expiry_summary: None,
        note: None,
        logs: None,
        vault_items: None,
    };
    let nothing_valid = report.next.is_none() && report.later == 0;
    apply_report(&mut res, report, app.credentials.len(), 0, "credentials", now);
    if res.issues.is_empty() && nothing_valid {
        res.status_text = "Every credential expired over 30 days ago".to_string();
    }
    res
}

/// Shared by vaults and app registrations: issues, the expiry list, card numbers and the status line.
fn apply_report(res: &mut Resource, report: ExpiryReport, total: usize, undated: usize, noun: &str, now: DateTime<Utc>) {
    res.issues.extend(report.issues);
    checks::rank(&mut res.issues);
    res.level = checks::overall(&res.issues);

    let next_text = report.next.map(|d| d.format("%-d %b %Y").to_string());
    let all_good = match &next_text {
        Some(d) => format!("All good · next expiry {d}"),
        None => "All good".to_string(),
    };
    res.status_text = checks::status_text(&res.issues, &all_good);

    let next_level = match report.next.map(|d| (d - now).num_days()) {
        Some(..=7) => Level::Error,
        Some(..=30) => Level::Warning,
        _ => Level::Ok,
    };
    res.stats = vec![
        Stat { label: capitalise(noun), value: total.to_string(), level: Level::Ok },
        Stat { label: "Next expiry".into(), value: next_text.unwrap_or_else(|| "—".into()), level: next_level },
    ];

    let mut summary = Vec::new();
    if report.later > 0 {
        summary.push(format!("{} more expire after 90 days", report.later));
    }
    match undated {
        0 => {}
        1 => summary.push("1 has no expiry date".to_string()),
        n => summary.push(format!("{n} have no expiry date")),
    }
    res.expiry_summary = (!summary.is_empty()).then(|| summary.join(" · "));
    res.expiries = report.listed;
}

fn capitalise(w: &str) -> String {
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_real_vault_addresses_get_a_token() {
        assert_eq!(vault_base("https://kv-prod.vault.azure.net/").as_deref(), Some("https://kv-prod.vault.azure.net"));
        assert_eq!(vault_base("http://kv-prod.vault.azure.net/"), None);
        assert_eq!(vault_base("https://evil.example.com/"), None);
        assert_eq!(vault_base("https://kv.vault.azure.net.evil.com"), None);
        assert_eq!(vault_base("https://.vault.azure.net"), None);
        assert_eq!(vault_base("https://kv.vault.azure.net/path"), None);
    }

    #[test]
    fn follows_key_vaults_next_page_on_the_same_vault_only() {
        let base = "https://kv-prod.vault.azure.net";
        // Key Vault's own form, with the port: the first page used to be the last.
        assert_eq!(
            vault_next_page("https://kv-prod.vault.azure.net:443/secrets?api-version=7.4&$skiptoken=eyJOZXh0IjoiMiJ9&maxresults=25", base, "secrets").as_deref(),
            Some("https://kv-prod.vault.azure.net/secrets?api-version=7.4&$skiptoken=eyJOZXh0IjoiMiJ9&maxresults=25")
        );
        assert_eq!(
            vault_next_page("https://KV-Prod.vault.azure.net/certificates?api-version=7.4&$skiptoken=abc", base, "certificates").as_deref(),
            Some("https://kv-prod.vault.azure.net/certificates?api-version=7.4&$skiptoken=abc")
        );
        // Without an api-version, Lamplighter's own is added.
        assert_eq!(
            vault_next_page("https://kv-prod.vault.azure.net:443/keys?$skiptoken=abc", base, "keys").as_deref(),
            Some("https://kv-prod.vault.azure.net/keys?$skiptoken=abc&api-version=7.4")
        );
        for bad in [
            "https://kv-other.vault.azure.net:443/secrets?$skiptoken=abc",
            "https://kv-prod.vault.azure.net.evil.com/secrets?$skiptoken=abc",
            "https://kv-prod.vault.azure.net:443@evil.com/secrets?$skiptoken=abc",
            "https://user@kv-prod.vault.azure.net/secrets?$skiptoken=abc",
            "http://kv-prod.vault.azure.net/secrets?$skiptoken=abc",
            "https://kv-prod.vault.azure.net:8443/secrets?$skiptoken=abc",
            "https://kv-prod.vault.azure.net:443/keys?$skiptoken=abc",
            "https://kv-prod.vault.azure.net:443/secrets/name/versions?$skiptoken=abc",
            "not a link",
        ] {
            assert_eq!(vault_next_page(bad, base, "secrets"), None, "{bad}");
        }
    }

    #[test]
    fn reads_vault_pages_without_managed_or_disabled_items() {
        let page = json!({ "value": [
            { "id": "https://kv.vault.azure.net/secrets/api-key", "attributes": { "enabled": true, "exp": 1796000000 } },
            { "id": "https://kv.vault.azure.net/secrets/no-date", "attributes": { "enabled": true } },
            { "id": "https://kv.vault.azure.net/secrets/off", "attributes": { "enabled": false, "exp": 1796000000 } },
            { "id": "https://kv.vault.azure.net/secrets/tls", "managed": true, "attributes": { "enabled": true, "exp": 1796000000 } },
            { "kid": "https://kv.vault.azure.net/keys/signing", "attributes": { "enabled": true, "exp": 1796000000 } }
        ]});
        let mut scan = VaultScan::default();
        read_vault_page(&page, "https://kv.vault.azure.net", "Secret", &mut scan);
        let names: Vec<_> = scan.items.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["api-key", "signing"]);
        assert_eq!(scan.undated, 1);
        // The item list keeps disabled items (marked) but still skips a certificate's managed secret.
        let listed: Vec<_> = scan.all.iter().map(|i| (i.name.as_str(), i.enabled)).collect();
        assert_eq!(listed, vec![("api-key", true), ("no-date", true), ("off", false), ("signing", true)]);
        assert_eq!(scan.all[0].uri, "https://kv.vault.azure.net/secrets/api-key");
        assert_eq!(scan.all[1].expires, None);
    }

    #[test]
    fn lists_item_metadata_but_never_values() {
        let page = json!({ "value": [
            { "id": "https://kv.vault.azure.net/secrets/db-conn", "contentType": "text/plain",
              "tags": { "owner": "platform" }, "value": "must-not-be-kept",
              "attributes": { "enabled": true, "updated": 1793000000 } },
            { "id": "https://kv.vault.azure.net/secrets/bad name!", "attributes": { "enabled": true } }
        ]});
        let mut scan = VaultScan::default();
        read_vault_page(&page, "https://kv.vault.azure.net", "Secret", &mut scan);
        assert_eq!(scan.all.len(), 1, "names Key Vault wouldn't allow are dropped");
        let item = &scan.all[0];
        assert_eq!(item.content_type.as_deref(), Some("text/plain"));
        assert_eq!(item.tags, vec!["owner: platform"]);
        assert!(!format!("{item:?}").contains("must-not-be-kept"));
    }

    #[test]
    fn portal_links_only_for_real_vault_items() {
        let t = "00000000-0000-0000-0000-0000000000a1";
        assert_eq!(
            vault_item_url(t, "secret", "https://kv-prod.vault.azure.net/secrets/api-key").as_deref(),
            Some("https://portal.azure.com/#@00000000-0000-0000-0000-0000000000a1/asset/Microsoft_Azure_KeyVault/Secret/https://kv-prod.vault.azure.net/secrets/api-key")
        );
        assert!(vault_item_url(t, "key", "https://kv-prod.vault.azure.net/keys/signing").unwrap().contains("/Key/https://"));
        assert!(vault_item_url(t, "certificate", "https://kv-prod.vault.azure.net/certificates/wild").unwrap().contains("/Certificate/https://"));
        assert_eq!(vault_item_url(t, "secret", "https://evil.example.com/secrets/api-key"), None);
        assert_eq!(vault_item_url(t, "secret", "https://kv-prod.vault.azure.net/keys/api-key"), None);
        assert_eq!(vault_item_url(t, "secret", "https://kv-prod.vault.azure.net/secrets/a/b"), None);
        assert_eq!(vault_item_url(t, "password", "https://kv-prod.vault.azure.net/secrets/api-key"), None);
        assert_eq!(vault_item_url("x/../y", "secret", "https://kv-prod.vault.azure.net/secrets/api-key"), None);
    }

    #[test]
    fn parses_owned_app_registrations_and_skips_everything_else() {
        let app = |v: Value| serde_json::from_value::<GraphApp>(v).ok().and_then(parse_app);
        let a = app(json!({
            "@odata.type": "#microsoft.graph.application",
            "appId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0", "displayName": "Tuition API",
            "passwordCredentials": [
                { "displayName": "prod", "endDateTime": "2026-12-09T15:00:00.123Z", "keyId": "aaaaaaaa-1111", "hint": "abc" },
                { "displayName": null, "endDateTime": "2027-06-01T00:00:00Z", "keyId": "bbbbbbbb-2222" }
            ],
            "keyCredentials": []
        }))
        .unwrap();
        assert_eq!(a.name, "Tuition API");
        assert_eq!(a.credentials.len(), 2);
        assert_eq!(a.credentials[1].name, "unnamed bbbbbbbb");
        assert_eq!(a.secrets, 2);

        assert!(app(json!({ "@odata.type": "#microsoft.graph.group", "appId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0" })).is_none());
        assert!(app(json!({ "@odata.type": "#microsoft.graph.application", "appId": "not-a-guid",
            "passwordCredentials": [{ "endDateTime": "2027-01-01T00:00:00Z" }] })).is_none());
        assert!(app(json!({ "@odata.type": "#microsoft.graph.application", "appId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0",
            "passwordCredentials": null, "keyCredentials": null })).is_none());
    }

    #[test]
    fn app_card_flags_an_expiring_secret_with_no_replacement() {
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap();
        let app = AppRegistration {
            app_id: "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0".into(),
            name: "Tuition API".into(),
            credentials: vec![Credential { name: "prod".into(), what: "Client secret", family: "password", expires: now + chrono::Duration::days(13) }],
            secrets: 1,
            certificates: 0,
        };
        let r = app_resource(&app, now, crate::limits::Limits::default().expiry);
        assert_eq!(r.level, Level::Warning);
        assert_eq!(r.status_text, "Client secret “prod” expires in 13 days");
        assert_eq!(r.stats[1].value, "13 Dec 2026");
        assert_eq!(r.links, vec![Link::Credentials]);
        assert_eq!(r.id, "/applications/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0");
    }
}
