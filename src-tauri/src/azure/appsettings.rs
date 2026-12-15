//! An app's app settings and connection strings, for production and each deployment slot, by name.
//!
//! Azure has no call that lists setting names without their values: "list app settings" returns
//! both, and it's an action, so it needs Website Contributor rather than Reader. Lamplighter keeps
//! each name, whether its value is a Key Vault or App Configuration reference (and which vault and
//! secret, or store and key, it names), and whether it's a slot setting. Each value is dropped as
//! soon as it has been looked at: none reaches the window, the log or the disk.
//!
//! Read when you open an app's settings, not in the regular check.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;

use super::client::{Arm, AzError};

const SITE_API: &str = "2023-12-01";

/// Where a setting's value comes from. The value itself is never kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingKind {
    /// Typed into the app's configuration.
    Plain,
    /// `@Microsoft.KeyVault(…)`
    KeyVault,
    /// `@Microsoft.AppConfiguration(…)`
    AppConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub name: String,
    pub kind: SettingKind,
    /// The Key Vault or App Configuration store a reference names, when it could be read cleanly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
    /// The secret or key a reference names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// A connection string's type, in Azure's words ("SQLAzure", "Custom").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub db_type: Option<String>,
    /// A slot setting: it stays with its slot when slots are swapped.
    pub sticky: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotSettings {
    pub id: String,
    /// None for production.
    pub slot: Option<String>,
    /// None when they couldn't be read; `note` says why.
    pub settings: Option<Vec<Setting>>,
    pub connection_strings: Option<Vec<Setting>>,
    pub note: Option<String>,
    /// Both lists were refused. Not sent to the page: when every slot is, the command says so once.
    #[serde(skip)]
    pub forbidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// Production first, then the slots in the order the last check listed them.
    pub slots: Vec<SlotSettings>,
    /// Whether the app's slot-setting names could be read. Without them nothing is marked as one.
    pub sticky_known: bool,
}

/// Reads production (`site_id`) and each of `slots` (id, slot name), all at once.
pub async fn read(arm: &Arm, site_id: &str, slots: &[(String, String)]) -> AppSettings {
    let targets: Vec<(String, Option<String>)> = std::iter::once((site_id.to_string(), None))
        .chain(slots.iter().map(|(id, name)| (id.clone(), Some(name.clone()))))
        .collect();
    // Slot settings are named once, on the production site, for every slot.
    let sticky_path = format!("{site_id}/config/slotConfigNames?api-version={SITE_API}");
    let (sticky, mut read) = tokio::join!(
        arm.get(&sticky_path),
        futures::future::join_all(targets.into_iter().map(|(id, slot)| read_one(arm, id, slot)))
    );
    let sticky_known = sticky.is_ok();
    if let Ok(v) = sticky {
        let settings = lower_names(&v["properties"]["appSettingNames"]);
        let strings = lower_names(&v["properties"]["connectionStringNames"]);
        for s in &mut read {
            mark_sticky(s.settings.as_deref_mut(), &settings);
            mark_sticky(s.connection_strings.as_deref_mut(), &strings);
        }
    }
    AppSettings { slots: read, sticky_known }
}

async fn read_one(arm: &Arm, id: String, slot: Option<String>) -> SlotSettings {
    let settings_path = format!("{id}/config/appsettings/list?api-version={SITE_API}");
    let strings_path = format!("{id}/config/connectionstrings/list?api-version={SITE_API}");
    let (settings, strings) = tokio::join!(arm.post_empty(&settings_path), arm.post_empty(&strings_path));
    // Each response, values and all, is dropped as soon as it's parsed: only names and kinds go on.
    let settings = settings.map(|v| parse_settings(&v));
    let strings = strings.map(|v| parse_connection_strings(&v));
    let refused = |r: &Result<Vec<Setting>, AzError>| matches!(r, Err(AzError::Status { status: 403, .. }));
    let forbidden = refused(&settings) && refused(&strings);
    let note = match (&settings, &strings) {
        (Err(e), _) | (_, Err(e)) => Some(note(e)),
        _ => None,
    };
    SlotSettings { id, slot, settings: settings.ok(), connection_strings: strings.ok(), note, forbidden }
}

fn note(e: &AzError) -> String {
    match e {
        AzError::Status { status: 403, .. } => {
            "Your account can’t list these settings. Website Contributor on the app or its resource group is enough.".into()
        }
        AzError::Status { status: 404, .. } => "Azure couldn’t find this slot. It may have been deleted since the last check.".into(),
        AzError::Status { status: 401, .. } => "Azure didn’t accept the sign-in. Run “az login” again.".into(),
        AzError::Status { status: 429, .. } => "Azure is limiting requests right now. Try again in a minute.".into(),
        AzError::Network(_) => "Couldn’t reach Azure to read these settings.".into(),
        _ => "Couldn’t read these settings.".into(),
    }
}

/// "List app settings": `{ "properties": { "NAME": "value", … } }`.
pub fn parse_settings(v: &Value) -> Vec<Setting> {
    let mut out: Vec<Setting> = v["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, value)| setting(name, value.as_str().unwrap_or_default(), None))
        .collect();
    sort(&mut out);
    out
}

/// "List connection strings": `{ "properties": { "NAME": { "value": "…", "type": "SQLAzure" } } }`.
pub fn parse_connection_strings(v: &Value) -> Vec<Setting> {
    let mut out: Vec<Setting> = v["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, cs)| {
            let db_type = cs["type"].as_str().filter(|t| plain_word(t, 40)).map(str::to_string);
            setting(name, cs["value"].as_str().unwrap_or_default(), db_type)
        })
        .collect();
    sort(&mut out);
    out
}

/// One setting from its name and value. Only what a reference names is taken from the value.
fn setting(name: &str, value: &str, db_type: Option<String>) -> Setting {
    let (kind, store, key) = reference(value);
    Setting { name: name.to_string(), kind, store, key, db_type, sticky: false }
}

fn sort(list: &mut [Setting]) {
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name)));
}

fn lower_names(v: &Value) -> HashSet<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_lowercase).collect()
}

fn mark_sticky(list: Option<&mut [Setting]>, sticky: &HashSet<String>) {
    for s in list.into_iter().flatten() {
        s.sticky = sticky.contains(&s.name.to_lowercase());
    }
}

/// Whether a value is a Key Vault or App Configuration reference, and the vault and secret (or
/// store and key) it names. A reference names a place, not a secret; one that doesn't read
/// cleanly is still a reference, just without those details. Anything else is plain.
fn reference(value: &str) -> (SettingKind, Option<String>, Option<String>) {
    let value = value.trim();
    if let Some(inner) = call_args(value, "@Microsoft.KeyVault(") {
        let (store, key) = key_vault_target(inner).map_or((None, None), |(s, k)| (Some(s), Some(k)));
        return (SettingKind::KeyVault, store, key);
    }
    if let Some(inner) = call_args(value, "@Microsoft.AppConfiguration(") {
        let (store, key) = app_config_target(inner).map_or((None, None), |(s, k)| (Some(s), Some(k)));
        return (SettingKind::AppConfig, store, key);
    }
    (SettingKind::Plain, None, None)
}

/// What's between `prefix` (matched without regard to case) and the closing bracket.
fn call_args<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let head = value.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| value[prefix.len()..].strip_suffix(')')).flatten()
}

/// "Name=value; Name=value", looked up without regard to case.
fn arg<'a>(args: &'a str, name: &str) -> Option<&'a str> {
    args.split(';').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// `SecretUri=https://{vault}.vault.azure.net/secrets/{name}[/{version}]`, or
/// `VaultName={vault};SecretName={name}[;SecretVersion=…]`.
fn key_vault_target(args: &str) -> Option<(String, String)> {
    if let Some(uri) = arg(args, "SecretUri") {
        let url = reqwest::Url::parse(uri).ok()?;
        let vault = url.host_str()?.split('.').next()?;
        let mut path = url.path_segments()?;
        let secret = match (path.next(), path.next()) {
            (Some(s), Some(name)) if s.eq_ignore_ascii_case("secrets") => name,
            _ => return None,
        };
        return azure_name(vault, 24).zip(azure_name(secret, 127));
    }
    azure_name(arg(args, "VaultName")?, 24).zip(azure_name(arg(args, "SecretName")?, 127))
}

/// `Endpoint=https://{store}.azconfig.io; Key={key}[; Label=…]`.
fn app_config_target(args: &str) -> Option<(String, String)> {
    let url = reqwest::Url::parse(arg(args, "Endpoint")?).ok()?;
    let store = azure_name(url.host_str()?.split('.').next()?, 50)?;
    let key = arg(args, "Key").filter(|k| !k.is_empty() && k.chars().count() <= 256 && !k.chars().any(char::is_control))?;
    Some((store, key.to_string()))
}

/// A vault, store or secret name: letters, digits and hyphens.
fn azure_name(s: &str, max: usize) -> Option<String> {
    (!s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| s.to_string())
}

fn plain_word(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SECRET: &str = "Server=tcp:db.example;Password=must-not-be-kept";

    #[test]
    fn keeps_names_and_kinds_but_never_values() {
        let v = json!({ "properties": {
            "WEBSITE_RUN_FROM_PACKAGE": "1",
            "Db__Password": SECRET,
            "API_KEY": "@Microsoft.KeyVault(SecretUri=https://kv-prod.vault.azure.net/secrets/api-key/0123abcd)",
            "aspnetcore_environment": "Production",
            "Flags": "@Microsoft.AppConfiguration(Endpoint=https://appcs-web.azconfig.io; Key=Flags:Checkout; Label=prod)",
            "": "nameless"
        }});
        let list = parse_settings(&v);
        let out = serde_json::to_string(&list).unwrap();
        assert!(!out.contains("must-not-be-kept") && !out.contains("Production\"") && !out.contains("0123abcd"));
        assert!(!out.contains("\"1\"") && !out.contains("Label") && !out.contains("nameless"));
        let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["API_KEY", "aspnetcore_environment", "Db__Password", "Flags", "WEBSITE_RUN_FROM_PACKAGE"]);
        assert_eq!(list[0].kind, SettingKind::KeyVault);
        assert_eq!((list[0].store.as_deref(), list[0].key.as_deref()), (Some("kv-prod"), Some("api-key")));
        assert_eq!(list[2].kind, SettingKind::Plain);
        assert_eq!((list[2].store.as_deref(), list[2].key.as_deref()), (None, None));
        assert_eq!(list[3].kind, SettingKind::AppConfig);
        assert_eq!((list[3].store.as_deref(), list[3].key.as_deref()), (Some("appcs-web"), Some("Flags:Checkout")));
    }

    #[test]
    fn connection_strings_keep_their_type_but_not_their_value() {
        let v = json!({ "properties": {
            "Main": { "value": SECRET, "type": "SQLAzure" },
            "Cache": { "value": "@Microsoft.KeyVault(VaultName=kv-prod;SecretName=redis)", "type": "RedisCache" },
            "Odd": { "value": "x", "type": "not a type!" }
        }});
        let list = parse_connection_strings(&v);
        assert!(!serde_json::to_string(&list).unwrap().contains("must-not-be-kept"));
        assert_eq!(list.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Cache", "Main", "Odd"]);
        assert_eq!(list[0].kind, SettingKind::KeyVault);
        assert_eq!((list[0].store.as_deref(), list[0].key.as_deref()), (Some("kv-prod"), Some("redis")));
        assert_eq!(list[1].db_type.as_deref(), Some("SQLAzure"));
        assert_eq!(list[2].db_type, None);
    }

    #[test]
    fn a_reference_that_does_not_read_cleanly_has_no_details() {
        for value in [
            "@Microsoft.KeyVault(SecretUri=not a url)",
            "@Microsoft.KeyVault(SecretUri=https://kv.vault.azure.net/keys/k)",
            "@Microsoft.KeyVault(VaultName=kv prod;SecretName=x)",
            "@microsoft.keyvault(VaultName=kv;SecretName=../x)",
        ] {
            assert_eq!(reference(value), (SettingKind::KeyVault, None, None), "{value}");
        }
        assert_eq!(reference("@Microsoft.AppConfiguration(Key=k)"), (SettingKind::AppConfig, None, None));
        // Not closed, or not at the start: an ordinary value.
        assert_eq!(reference("@Microsoft.KeyVault(VaultName=kv;SecretName=x").0, SettingKind::Plain);
        assert_eq!(reference("x @Microsoft.KeyVault(VaultName=kv;SecretName=x)").0, SettingKind::Plain);
        assert_eq!(reference("é").0, SettingKind::Plain);
        assert_eq!(reference(" @MICROSOFT.KEYVAULT(VaultName=kv1;SecretName=s) "), (SettingKind::KeyVault, Some("kv1".into()), Some("s".into())));
    }

    #[test]
    fn marks_slot_settings_without_regard_to_case() {
        let mut list = parse_settings(&json!({ "properties": { "Slot_Name": "a", "Shared": "b" } }));
        mark_sticky(Some(&mut list), &lower_names(&json!(["slot_name", "Gone"])));
        assert_eq!(list.iter().map(|s| (s.name.as_str(), s.sticky)).collect::<Vec<_>>(), [("Shared", false), ("Slot_Name", true)]);
    }

    #[test]
    fn tolerates_an_empty_or_odd_response() {
        assert!(parse_settings(&json!({})).is_empty());
        assert!(parse_settings(&Value::Null).is_empty());
        assert!(parse_connection_strings(&json!({ "properties": [] })).is_empty());
        assert_eq!(parse_settings(&json!({ "properties": { "N": 5 } }))[0].kind, SettingKind::Plain);
    }
}
