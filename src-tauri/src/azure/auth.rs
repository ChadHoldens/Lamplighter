//! Sign-in goes through the Azure CLI, so each person's own `az login` (their Entra ID
//! account) decides what they can see. Lamplighter stores no credentials: it asks the CLI
//! for a short-lived token, keeps it in memory, and forgets it when the app quits.

use std::collections::HashMap;
use std::process::Stdio;
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::error::{AppError, ErrorKind};

/// Which service a token is for. Each gets its own short-lived token from the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// Azure Resource Manager: resources, settings, metrics.
    Arm,
    /// Key Vault data plane: listing secret, certificate and key names and dates.
    KeyVault,
    /// Microsoft Graph: the app registrations you own.
    Graph,
    /// Application Insights: log search.
    AppInsights,
}

impl Audience {
    fn resource(self) -> &'static str {
        match self {
            Self::Arm => "https://management.azure.com/",
            Self::KeyVault => "https://vault.azure.net",
            Self::Graph => "https://graph.microsoft.com/",
            Self::AppInsights => "https://api.applicationinsights.io",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub name: String,
}

/// One Entra ID tenant the signed-in account can use, with its enabled subscriptions.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tenant {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub subscriptions: Vec<Subscription>,
    /// The account `az login` signed in with for this tenant, e.g. "tony@example.ca",
    /// so the window can say whose access it's showing.
    pub account: Option<String>,
    /// "user" or "servicePrincipal".
    pub account_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AzAccount {
    id: String,
    name: String,
    state: String,
    tenant_id: String,
    #[serde(default)]
    tenant_display_name: Option<String>,
    #[serde(default)]
    tenant_default_domain: Option<String>,
    #[serde(default)]
    is_default: bool,
    #[serde(default)]
    user: Option<AzUser>,
}

#[derive(Deserialize)]
struct AzUser {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
}

/// Groups `az account list` output by tenant, keeping only enabled subscriptions.
fn group_accounts(accounts: Vec<AzAccount>) -> Vec<Tenant> {
    let mut tenants: Vec<Tenant> = Vec::new();
    for a in accounts.into_iter().filter(|a| a.state.eq_ignore_ascii_case("Enabled")) {
        let name = a
            .tenant_display_name
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| a.tenant_default_domain.clone().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| a.tenant_id.clone());
        let account = a.user.as_ref().and_then(|u| u.name.clone()).filter(|n| !n.trim().is_empty());
        let account_type = a.user.as_ref().and_then(|u| u.kind.clone());
        let sub = Subscription { id: a.id, name: a.name };
        match tenants.iter_mut().find(|t| t.id == a.tenant_id) {
            Some(t) => {
                t.is_default |= a.is_default;
                t.subscriptions.push(sub);
                if t.account.is_none() {
                    t.account = account;
                    t.account_type = account_type;
                }
            }
            None => tenants.push(Tenant {
                id: a.tenant_id,
                name,
                is_default: a.is_default,
                subscriptions: vec![sub],
                account,
                account_type,
            }),
        }
    }
    for t in &mut tenants {
        t.subscriptions.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    }
    tenants
}

pub async fn tenants() -> Result<Vec<Tenant>, AppError> {
    let out = run_az(&["account", "list", "--all", "--output", "json"]).await?;
    let accounts: Vec<AzAccount> = serde_json::from_str(&out)
        .map_err(|e| AppError::new(ErrorKind::Unexpected, format!("couldn't read az account list: {e}")))?;
    let tenants = group_accounts(accounts);
    if tenants.is_empty() {
        return Err(AppError::new(ErrorKind::NotSignedIn, "az account list returned no enabled subscriptions"));
    }
    Ok(tenants)
}

/// A bearer token for Azure Resource Manager. Deliberately not `Debug` or `Serialize`.
struct Token {
    value: String,
    expires_on: i64,
}

#[derive(Default)]
pub struct TokenCache(Mutex<HashMap<(String, &'static str), Token>>);

impl TokenCache {
    /// A token for `tenant_id` and `audience`, fetched again five minutes before it expires.
    pub async fn token(&self, tenant_id: &str, audience: Audience) -> Result<String, AppError> {
        let key = (tenant_id.to_string(), audience.resource());
        let now = Utc::now().timestamp();
        if let Some(t) = self.0.lock().await.get(&key) {
            if t.expires_on - 300 > now {
                return Ok(t.value.clone());
            }
        }
        // Not holding the lock while az runs, so tokens for different tenants come in parallel.
        let token = fetch_token(tenant_id, audience).await?;
        let value = token.value.clone();
        self.0.lock().await.insert(key, token);
        Ok(value)
    }

    /// Drops every token for the tenant, so the next check asks the CLI again.
    pub async fn forget(&self, tenant_id: &str) {
        self.0.lock().await.retain(|(tenant, _), _| tenant != tenant_id);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AzToken {
    access_token: String,
    #[serde(default, rename = "expires_on")]
    expires_on: Option<i64>,
}

async fn fetch_token(tenant_id: &str, audience: Audience) -> Result<Token, AppError> {
    let out = run_az(&[
        "account", "get-access-token", "--resource", audience.resource(), "--tenant", tenant_id, "--output", "json",
    ])
    .await?;
    let t: AzToken = serde_json::from_str(&out)
        .map_err(|_| AppError::new(ErrorKind::Unexpected, "couldn't read the token az returned"))?;
    Ok(Token { value: t.access_token, expires_on: t.expires_on.unwrap_or_else(|| Utc::now().timestamp() + 1800) })
}

fn az_program() -> &'static str {
    if cfg!(windows) {
        "az.cmd"
    } else {
        "az"
    }
}

/// Apps opened from Finder get a bare PATH, so add the places Homebrew puts `az`.
fn search_path() -> String {
    let current = std::env::var("PATH").unwrap_or_default();
    if cfg!(target_os = "macos") {
        format!("{current}:/opt/homebrew/bin:/usr/local/bin")
    } else {
        current
    }
}

/// Runs the Azure CLI without a shell; arguments are passed as-is.
async fn run_az(args: &[&str]) -> Result<String, AppError> {
    let mut cmd = tokio::process::Command::new(az_program());
    cmd.args(args)
        .args(["--only-show-errors"])
        .env("PATH", search_path())
        .env("AZURE_CORE_NO_COLOR", "1")
        .env("AZURE_CORE_COLLECT_TELEMETRY", "0")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flash.

    let out = tokio::time::timeout(Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| AppError::new(ErrorKind::Unexpected, format!("az {} timed out", args[0])))?
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::new(ErrorKind::AzureCliMissing, e)
            } else {
                AppError::new(ErrorKind::Unexpected, e)
            }
        })?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let kind = if stderr.contains("az login") || stderr.contains("AADSTS") {
            ErrorKind::NotSignedIn
        } else {
            ErrorKind::Unexpected
        };
        return Err(AppError::new(kind, format!("az {} {} failed: {}", args[0], args[1], stderr.trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str, tenant: &str, state: &str, default: bool) -> AzAccount {
        AzAccount {
            id: id.into(),
            name: format!("sub {id}"),
            state: state.into(),
            tenant_id: tenant.into(),
            tenant_display_name: Some(format!("Tenant {tenant}")),
            tenant_default_domain: None,
            is_default: default,
            user: Some(AzUser { name: Some(format!("person@{tenant}.example")), kind: Some("user".into()) }),
        }
    }

    #[test]
    fn says_which_account_az_is_signed_in_as() {
        let tenants = group_accounts(vec![account("1", "a", "Enabled", true)]);
        assert_eq!(tenants[0].account.as_deref(), Some("person@a.example"));
        assert_eq!(tenants[0].account_type.as_deref(), Some("user"));

        let parsed: Vec<AzAccount> = serde_json::from_str(
            r#"[{"id":"s","name":"Sub","state":"Enabled","tenantId":"t","isDefault":true,
                 "user":{"name":"tony@example.ca","type":"user"}},
                {"id":"s2","name":"Sub 2","state":"Enabled","tenantId":"t2"}]"#,
        )
        .unwrap();
        let tenants = group_accounts(parsed);
        assert_eq!(tenants[0].account.as_deref(), Some("tony@example.ca"));
        assert_eq!(tenants[1].account, None);
    }

    #[test]
    fn groups_subscriptions_by_tenant_and_drops_disabled_ones() {
        let tenants = group_accounts(vec![
            account("1", "a", "Enabled", false),
            account("2", "b", "Enabled", true),
            account("3", "a", "Enabled", false),
            account("4", "a", "Disabled", false),
        ]);
        assert_eq!(tenants.len(), 2);
        assert_eq!(tenants[0].id, "a");
        assert_eq!(tenants[0].subscriptions.len(), 2);
        assert!(!tenants[0].is_default);
        assert!(tenants[1].is_default);
        assert_eq!(tenants[1].name, "Tenant b");
    }

    #[test]
    fn falls_back_to_domain_then_id_for_the_tenant_name() {
        let mut a = account("1", "t1", "Enabled", false);
        a.tenant_display_name = None;
        a.tenant_default_domain = Some("example.onmicrosoft.com".into());
        let mut b = account("2", "t2", "Enabled", false);
        b.tenant_display_name = Some(String::new());
        let tenants = group_accounts(vec![a, b]);
        assert_eq!(tenants[0].name, "example.onmicrosoft.com");
        assert_eq!(tenants[1].name, "t2");
    }
}
