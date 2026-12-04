//! Who an app runs as and what it may do. Its built-in sign-in (App Service authentication) and
//! the API permissions of that app registration; its managed identities, the API permissions
//! granted to them (Microsoft Graph and others) and their Azure roles.
//!
//! Read when you open an app, not in the regular check. Only names, IDs and permission names are
//! read: no secrets, no app setting values. None of it goes into Lamplighter's log, only counts.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use super::client::{Arm, AzError};
use super::directory::{DirectoryApp, DirectoryChoice};

const SITE_API: &str = "2023-12-01";
const GRAPH: &str = "https://graph.microsoft.com/v1.0";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIdentity {
    pub sign_in: SignIn,
    pub identities: Vec<ManagedIdentity>,
    /// Azure roles held by the app's managed identities.
    pub azure_roles: Vec<RoleGrant>,
    /// API permissions granted to the app's managed identities.
    pub api_permissions: Vec<ApiPermission>,
    /// API permissions the sign-in app registration asks for, and whether they're consented.
    pub client_permissions: Vec<ApiPermission>,
    /// Registrations in B2C directories that belong to this app, with what they offer and to whom.
    pub directory_apps: Vec<DirectoryApp>,
    /// Registrations in B2C directories that offer permissions, to choose from by hand.
    pub directory_choices: Vec<DirectoryChoice>,
    /// B2C directories in the tenant's subscriptions, and how many could be read.
    pub directories: usize,
    pub directories_read: usize,
    /// Which B2C directories couldn't be read, in plain words.
    pub directory_notes: Vec<String>,
    /// What couldn't be read, in plain words.
    pub notes: Vec<String>,
    /// What ties the app to an app registration elsewhere. Not sent to the page.
    #[serde(skip)]
    pub hints: LinkHints,
    /// The sign-in app registration wasn't in this tenant (it may be in a B2C directory).
    #[serde(skip)]
    pub sign_in_app_missing: bool,
}

/// What ties an app to an app registration: its name, web addresses, and the client IDs and
/// token audiences in its sign-in settings. All lower-case.
#[derive(Debug, Clone, Default)]
pub struct LinkHints {
    pub site_name: String,
    pub host_names: Vec<String>,
    pub client_ids: Vec<String>,
    pub audiences: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
    /// None when the settings couldn't be read.
    pub enabled: Option<bool>,
    /// The identity providers set up, e.g. "Microsoft Entra ID".
    pub providers: Vec<String>,
    /// What happens to someone who isn't signed in.
    pub unauthenticated: Option<String>,
    /// The Microsoft Entra app registration (client) the sign-in uses.
    pub client_id: Option<String>,
    pub app_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedIdentity {
    /// "System-assigned" or "User-assigned".
    pub kind: &'static str,
    /// "System-assigned", or the user-assigned identity's resource name.
    pub name: String,
    pub principal_id: String,
    pub client_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleGrant {
    pub role: String,
    /// "Key Vault kv-prod", "Resource group rg-app", "Subscription Production".
    pub scope: String,
    /// Which identity holds it.
    pub identity: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiPermission {
    /// "Microsoft Graph", or the API's own name.
    pub api: String,
    /// "User.Read.All".
    pub permission: String,
    /// "Application" (app role) or "Delegated" (scope).
    pub kind: &'static str,
    /// What it allows, as the API describes it: "Read directory data".
    pub label: Option<String>,
    /// Consented / granted, when known.
    pub granted: Option<bool>,
    /// Which managed identity it's granted to (None for the sign-in app registration).
    pub identity: Option<String>,
}

pub(crate) fn is_guid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

pub(crate) fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The app's managed identities, from the site resource.
pub fn parse_identities(site: &Value) -> Vec<ManagedIdentity> {
    let identity = &site["identity"];
    let mut out = Vec::new();
    if let Some(principal_id) = text(&identity["principalId"]).filter(|p| is_guid(p)) {
        out.push(ManagedIdentity { kind: "System-assigned", name: "System-assigned".into(), principal_id, client_id: None });
    }
    if let Some(map) = identity["userAssignedIdentities"].as_object() {
        for (resource_id, v) in map {
            let Some(principal_id) = text(&v["principalId"]).filter(|p| is_guid(p)) else { continue };
            let name = resource_id.trim_end_matches('/').rsplit('/').next().unwrap_or("User-assigned").to_string();
            out.push(ManagedIdentity { kind: "User-assigned", name, principal_id, client_id: text(&v["clientId"]).filter(|c| is_guid(c)) });
        }
    }
    out
}

/// App Service authentication ("Easy Auth"), from config/authsettingsV2.
pub fn parse_sign_in(auth: &Value) -> SignIn {
    let p = &auth["properties"];
    let enabled = p["platform"]["enabled"].as_bool().unwrap_or(false);
    let names = [
        ("azureActiveDirectory", "Microsoft Entra ID"),
        ("azureStaticWebApps", "Static Web Apps"),
        ("facebook", "Facebook"),
        ("gitHub", "GitHub"),
        ("google", "Google"),
        ("twitter", "X (Twitter)"),
        ("apple", "Apple"),
        ("legacyMicrosoftAccount", "Microsoft account"),
    ];
    let providers_json = &p["identityProviders"];
    let mut providers: Vec<String> = names
        .iter()
        .filter(|(key, _)| providers_json[*key].is_object() && providers_json[*key]["enabled"].as_bool() != Some(false))
        .map(|(_, label)| label.to_string())
        .collect();
    if let Some(custom) = providers_json["customOpenIdConnectProviders"].as_object() {
        providers.extend(custom.keys().map(|k| format!("OpenID Connect ({k})")));
    }
    let aad = &providers_json["azureActiveDirectory"];
    let client_id = text(&aad["registration"]["clientId"]).filter(|c| is_guid(c));
    let unauthenticated = enabled.then(|| {
        match (p["globalValidation"]["requireAuthentication"].as_bool(), p["globalValidation"]["unauthenticatedClientAction"].as_str()) {
            (Some(false), _) | (_, Some("AllowAnonymous")) => "Let in without signing in",
            (_, Some("Return401")) => "Refused (HTTP 401)",
            (_, Some("Return403")) => "Refused (HTTP 403)",
            (_, Some("Return404")) => "Refused (HTTP 404)",
            _ => "Sent to sign in",
        }
        .to_string()
    });
    SignIn { enabled: Some(enabled), providers: if enabled { providers } else { Vec::new() }, unauthenticated, client_id: if enabled { client_id } else { None }, app_name: None }
}

/// The app's name and web addresses, and (when its sign-in is on) the client IDs and token
/// audiences its sign-in settings name, including custom OpenID Connect providers such as B2C.
pub fn parse_hints(site_id: &str, site: Option<&Value>, auth: Option<&Value>) -> LinkHints {
    let lower = |v: &Value| text(v).map(|s| s.to_lowercase());
    let mut h = LinkHints { site_name: site_id.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_lowercase(), ..Default::default() };
    if let Some(site) = site {
        let p = &site["properties"];
        h.host_names = p["hostNames"].as_array().into_iter().flatten().chain(std::iter::once(&p["defaultHostName"])).filter_map(lower).collect();
        h.host_names.sort();
        h.host_names.dedup();
    }
    let Some(p) = auth.map(|a| &a["properties"]).filter(|p| p["platform"]["enabled"].as_bool() == Some(true)) else { return h };
    let providers = &p["identityProviders"];
    let aad = &providers["azureActiveDirectory"];
    let mut clients: Vec<&Value> = vec![&aad["registration"]["clientId"]];
    if let Some(custom) = providers["customOpenIdConnectProviders"].as_object() {
        clients.extend(custom.values().map(|c| &c["registration"]["clientId"]));
    }
    h.client_ids = clients.into_iter().filter_map(lower).filter(|c| is_guid(c)).collect();
    h.audiences = aad["validation"]["allowedAudiences"].as_array().into_iter().flatten().filter_map(lower).collect();
    h
}

/// "/subscriptions/…/resourceGroups/rg/providers/Microsoft.KeyVault/vaults/kv" → "Key Vault kv".
pub fn readable_scope(scope: &str, subscriptions: &HashMap<String, String>) -> String {
    let parts: Vec<&str> = scope.trim_matches('/').split('/').collect();
    let lower: Vec<String> = parts.iter().map(|p| p.to_lowercase()).collect();
    let sub_name = |id: &str| subscriptions.get(&id.to_lowercase()).cloned().unwrap_or_else(|| id.chars().take(8).collect::<String>() + "…");
    match lower.as_slice() {
        [] | [_] if scope.trim_matches('/').is_empty() => "Whole directory".into(),
        [a, b, c, _] if a == "providers" && b == "microsoft.management" && c == "managementgroups" => format!("Management group {}", parts[3]),
        [s, _] if s == "subscriptions" => format!("Subscription {}", sub_name(parts[1])),
        [s, _, rg, _] if s == "subscriptions" && rg == "resourcegroups" => format!("Resource group {}", parts[3]),
        [s, _, rg, _, p, ns, kind, ..] if s == "subscriptions" && rg == "resourcegroups" && p == "providers" => {
            let label = match (ns.as_str(), kind.as_str()) {
                ("microsoft.keyvault", "vaults") => "Key Vault",
                ("microsoft.storage", "storageaccounts") => "Storage account",
                ("microsoft.sql", "servers") => "SQL server",
                ("microsoft.sql", "managedinstances") => "SQL Managed Instance",
                ("microsoft.web", "sites") => "App",
                ("microsoft.web", "serverfarms") => "App Service Plan",
                ("microsoft.servicebus", "namespaces") => "Service Bus",
                ("microsoft.eventhub", "namespaces") => "Event Hubs",
                ("microsoft.documentdb", "databaseaccounts") => "Cosmos DB",
                ("microsoft.insights", "components") => "Application Insights",
                ("microsoft.operationalinsights", "workspaces") => "Log Analytics workspace",
                ("microsoft.containerregistry", "registries") => "Container registry",
                ("microsoft.appconfiguration", "configurationstores") => "App Configuration",
                _ => "",
            };
            let name = parts.last().copied().unwrap_or_default();
            if label.is_empty() { format!("{} {name}", parts[6]) } else { format!("{label} {name}") }
        }
        _ => scope.to_string(),
    }
}

/// Role assignments for these principals, with role names. None unless every ID is a GUID
/// (they go into the query text).
pub fn role_query(principal_ids: &[&str]) -> Option<String> {
    if principal_ids.is_empty() || !principal_ids.iter().all(|p| is_guid(p)) {
        return None;
    }
    let list = principal_ids.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", ");
    Some(format!(
        "authorizationresources
| where type =~ 'microsoft.authorization/roleassignments'
| extend principalId = tolower(tostring(properties.principalId))
| where principalId in~ ({list})
| extend scope = tostring(properties.scope), roleGuid = extract('roledefinitions/([0-9a-fA-F-]+)$', 1, tolower(tostring(properties.roleDefinitionId)))
| join kind=leftouter (
    authorizationresources
    | where type =~ 'microsoft.authorization/roledefinitions'
    | extend roleGuid = tolower(name), roleName = tostring(properties.roleName)
    | summarize roleName = any(roleName) by roleGuid
  ) on roleGuid
| project principalId, scope, roleName, roleGuid"
    ))
}

/// A permission's name, "Application" or "Delegated", and its description.
type PermissionName = (String, &'static str, Option<String>);

/// A service principal's app roles and delegated scopes, by id.
pub fn permission_names(sp: &Value) -> HashMap<String, PermissionName> {
    let mut out = HashMap::new();
    for role in sp["appRoles"].as_array().into_iter().flatten() {
        if let (Some(id), Some(value)) = (text(&role["id"]), text(&role["value"]).or_else(|| text(&role["displayName"]))) {
            out.insert(id.to_lowercase(), (value, "Application", text(&role["displayName"])));
        }
    }
    for scope in sp["oauth2PermissionScopes"].as_array().into_iter().flatten() {
        if let (Some(id), Some(value)) = (text(&scope["id"]), text(&scope["value"])) {
            let label = text(&scope["adminConsentDisplayName"]).or_else(|| text(&scope["userConsentDisplayName"]));
            out.insert(id.to_lowercase(), (value, "Delegated", label));
        }
    }
    out
}

fn note(what: &str, e: &AzError) -> String {
    match e {
        AzError::Status { status: 403, .. } => format!("Your account can’t read {what}."),
        AzError::Status { status: 404, .. } => format!("{} wasn’t found, or your account can’t see it.", capitalise(what)),
        AzError::Status { status: 401, .. } => "Azure didn’t accept the sign-in. Run “az login” again.".into(),
        AzError::Network(_) => format!("Couldn’t reach Azure to read {what}."),
        _ => format!("Couldn’t read {what}."),
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Service principals looked up while reading one app, by object id or by "app:{appId}".
#[derive(Default)]
pub(crate) struct Principals(HashMap<String, Option<Value>>);

impl Principals {
    pub(crate) async fn by_object_id(&mut self, graph: &Arm, id: &str) -> Option<Value> {
        if !is_guid(id) {
            return None;
        }
        if !self.0.contains_key(id) {
            let url = format!("{GRAPH}/servicePrincipals/{id}?$select=id,appId,displayName,appRoles,oauth2PermissionScopes");
            self.0.insert(id.to_string(), graph.get_url(&url).await.ok());
        }
        self.0.get(id).cloned().flatten()
    }

    pub(crate) async fn by_app_id(&mut self, graph: &Arm, app_id: &str) -> Option<Value> {
        if !is_guid(app_id) {
            return None;
        }
        let key = format!("app:{app_id}");
        if !self.0.contains_key(&key) {
            let url = format!("{GRAPH}/servicePrincipals(appId='{app_id}')?$select=id,appId,displayName,appRoles,oauth2PermissionScopes");
            self.0.insert(key.clone(), graph.get_url(&url).await.ok());
        }
        self.0.get(&key).cloned().flatten()
    }
}

/// The API permissions an app registration asks for (its requiredResourceAccess), named from each
/// API's service principal, and whether each has been granted: app roles assigned to the
/// registration's service principal, and delegated scopes consented for everyone.
pub async fn asked_permissions(graph: &Arm, principals: &mut Principals, app: &Value, client_id: &str) -> Vec<ApiPermission> {
    let mut out = Vec::new();
    let client_sp_id = principals.by_app_id(graph, client_id).await.and_then(|s| text(&s["id"])).filter(|id| is_guid(id));
    let mut granted_roles: HashSet<(String, String)> = HashSet::new();
    let mut granted_scopes: HashMap<String, HashSet<String>> = HashMap::new();
    if let Some(sp_id) = &client_sp_id {
        if let Ok(v) = graph.get_url(&format!("{GRAPH}/servicePrincipals/{sp_id}/appRoleAssignments?$select=appRoleId,resourceId")).await {
            for a in v["value"].as_array().into_iter().flatten() {
                if let (Some(r), Some(id)) = (text(&a["resourceId"]), text(&a["appRoleId"])) {
                    granted_roles.insert((r.to_lowercase(), id.to_lowercase()));
                }
            }
        }
        if let Ok(v) = graph.get_url(&format!("{GRAPH}/oauth2PermissionGrants?$filter=clientId%20eq%20'{sp_id}'")).await {
            for g in v["value"].as_array().into_iter().flatten() {
                if g["consentType"].as_str() != Some("AllPrincipals") {
                    continue;
                }
                if let (Some(r), Some(scope)) = (text(&g["resourceId"]), text(&g["scope"])) {
                    granted_scopes.entry(r.to_lowercase()).or_default().extend(scope.split_whitespace().map(str::to_lowercase));
                }
            }
        }
    }
    for resource in app["requiredResourceAccess"].as_array().into_iter().flatten() {
        let Some(resource_app_id) = text(&resource["resourceAppId"]) else { continue };
        let sp = principals.by_app_id(graph, &resource_app_id).await;
        let api = sp.as_ref().and_then(|s| text(&s["displayName"])).unwrap_or_else(|| "An API".into());
        let sp_id = sp.as_ref().and_then(|s| text(&s["id"])).map(|s| s.to_lowercase());
        let names = sp.as_ref().map(permission_names).unwrap_or_default();
        for access in resource["resourceAccess"].as_array().into_iter().flatten() {
            let Some(id) = text(&access["id"]).map(|s| s.to_lowercase()) else { continue };
            let role = access["type"].as_str() == Some("Role");
            let (permission, kind, label) = match names.get(&id) {
                Some((n, k, l)) => (n.clone(), *k, l.clone()),
                None => ("A permission".to_string(), if role { "Application" } else { "Delegated" }, None),
            };
            let granted = match (&sp_id, &client_sp_id) {
                (Some(r), Some(_)) if role => Some(granted_roles.contains(&(r.clone(), id.clone()))),
                (Some(r), Some(_)) => Some(granted_scopes.get(r).is_some_and(|s| s.contains(&permission.to_lowercase()))),
                _ => None,
            };
            out.push(ApiPermission { api: api.clone(), permission, kind, label, granted, identity: None });
        }
    }
    out
}

/// Reads everything for one app. Each part is independent: what can't be read becomes a note.
pub async fn read(arm: &Arm, graph: Option<&Arm>, site_id: &str, subscriptions: &[(String, String)]) -> AppIdentity {
    let mut out = AppIdentity::default();
    let site_path = format!("{site_id}?api-version={SITE_API}");
    let auth_path = format!("{site_id}/config/authsettingsV2?api-version={SITE_API}");
    let (site, auth) = tokio::join!(arm.get(&site_path), arm.get(&auth_path));
    out.hints = parse_hints(site_id, site.as_ref().ok(), auth.as_ref().ok());
    match site {
        Ok(site) => out.identities = parse_identities(&site),
        Err(e) => out.notes.push(note("the app’s managed identities", &e)),
    }
    match auth {
        Ok(auth) => out.sign_in = parse_sign_in(&auth),
        Err(e) => out.notes.push(note("the app’s sign-in settings", &e)),
    }

    // Azure roles, in one Resource Graph query across the tenant's subscriptions.
    let principals: Vec<&str> = out.identities.iter().map(|i| i.principal_id.as_str()).collect();
    if let Some(query) = role_query(&principals) {
        let ids: Vec<String> = subscriptions.iter().map(|(id, _)| id.clone()).collect();
        let names: HashMap<String, String> = subscriptions.iter().map(|(id, name)| (id.to_lowercase(), name.clone())).collect();
        let who: HashMap<String, String> = out.identities.iter().map(|i| (i.principal_id.to_lowercase(), i.name.clone())).collect();
        match arm.graph(&ids, &query).await {
            Ok(rows) => {
                // Resource Graph only holds custom roles; built-in ones are named by their definition.
                let mut role_names: HashMap<String, String> = HashMap::new();
                let missing: HashSet<String> = rows
                    .iter()
                    .filter(|r| text(&r["roleName"]).is_none())
                    .filter_map(|r| text(&r["roleGuid"]).map(|g| g.to_lowercase()))
                    .filter(|g| is_guid(g))
                    .collect();
                for guid in missing {
                    if let Ok(def) = arm.get(&format!("/providers/Microsoft.Authorization/roleDefinitions/{guid}?api-version=2022-04-01")).await {
                        if let Some(name) = text(&def["properties"]["roleName"]) {
                            role_names.insert(guid, name);
                        }
                    }
                }
                out.azure_roles = rows
                    .iter()
                    .filter_map(|r| {
                        let by_id = text(&r["roleGuid"]).and_then(|g| role_names.get(&g.to_lowercase()).cloned());
                        Some(RoleGrant {
                            role: text(&r["roleName"]).or(by_id).unwrap_or_else(|| "A role your account can’t name".into()),
                            scope: readable_scope(&text(&r["scope"])?, &names),
                            identity: who.get(&text(&r["principalId"])?.to_lowercase())?.clone(),
                        })
                    })
                    .collect();
                out.azure_roles.sort_by(|a, b| (&a.identity, &a.role, &a.scope).cmp(&(&b.identity, &b.role, &b.scope)));
            }
            Err(e) => out.notes.push(note("Azure role assignments", &e)),
        }
    }

    let Some(graph) = graph else {
        out.notes.push("Microsoft Graph wasn’t available, so API permissions weren’t read. Run “az login” again.".into());
        return out;
    };
    let mut principals = Principals::default();

    // API permissions granted to each managed identity (app roles only: a managed identity has no delegated access).
    for identity in out.identities.clone() {
        let url = format!("{GRAPH}/servicePrincipals/{}/appRoleAssignments?$select=appRoleId,resourceId,resourceDisplayName", identity.principal_id);
        match graph.get_url(&url).await {
            Ok(v) => {
                for a in v["value"].as_array().into_iter().flatten() {
                    let (Some(resource_id), Some(role_id)) = (text(&a["resourceId"]), text(&a["appRoleId"])) else { continue };
                    let sp = principals.by_object_id(graph, &resource_id).await;
                    let api = sp.as_ref().and_then(|s| text(&s["displayName"])).or_else(|| text(&a["resourceDisplayName"])).unwrap_or_else(|| "An API".into());
                    let (permission, label) = if role_id == "00000000-0000-0000-0000-000000000000" {
                        ("Default access".to_string(), None)
                    } else {
                        sp.as_ref()
                            .and_then(|s| permission_names(s).remove(&role_id.to_lowercase()))
                            .map(|(n, _, l)| (n, l))
                            .unwrap_or_else(|| ("An app role".into(), None))
                    };
                    out.api_permissions.push(ApiPermission { api, permission, kind: "Application", label, granted: Some(true), identity: Some(identity.name.clone()) });
                }
            }
            Err(e) => out.notes.push(note(&format!("the API permissions of the {} identity", identity.name.to_lowercase()), &e)),
        }
    }

    // The sign-in app registration: its name, what it asks for, and what's been consented.
    // Not found here, it may be in a B2C directory (see directory.rs).
    if let Some(client_id) = out.sign_in.client_id.clone() {
        let app = graph.get_url(&format!("{GRAPH}/applications(appId='{client_id}')?$select=displayName,requiredResourceAccess")).await;
        match app {
            Ok(app) => {
                out.sign_in.app_name = text(&app["displayName"]);
                out.client_permissions = asked_permissions(graph, &mut principals, &app, &client_id).await;
            }
            Err(AzError::Status { status: 404, .. }) => out.sign_in_app_missing = true,
            Err(e) => out.notes.push(note("the sign-in app registration’s API permissions", &e)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_system_and_user_assigned_identities() {
        let site = json!({ "identity": {
            "type": "SystemAssigned, UserAssigned",
            "principalId": "11111111-2222-3333-4444-555555555555",
            "userAssignedIdentities": {
                "/subscriptions/s/resourceGroups/rg/providers/Microsoft.ManagedIdentity/userAssignedIdentities/id-shared": {
                    "principalId": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "clientId": "99999999-8888-7777-6666-555555555555" },
                "/subscriptions/s/resourceGroups/rg/providers/Microsoft.ManagedIdentity/userAssignedIdentities/broken": { "principalId": "nope" }
            }
        }});
        let ids = parse_identities(&site);
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0].kind, "System-assigned");
        assert_eq!(ids[1].name, "id-shared");
        assert_eq!(ids[1].client_id.as_deref(), Some("99999999-8888-7777-6666-555555555555"));
        assert!(parse_identities(&json!({ "identity": null })).is_empty());
    }

    #[test]
    fn reads_sign_in_settings() {
        let on = json!({ "properties": {
            "platform": { "enabled": true },
            "globalValidation": { "requireAuthentication": true, "unauthenticatedClientAction": "RedirectToLoginPage" },
            "identityProviders": { "azureActiveDirectory": { "enabled": true, "registration": { "clientId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0", "clientSecretSettingName": "SECRET" } } }
        }});
        let s = parse_sign_in(&on);
        assert_eq!(s.enabled, Some(true));
        assert_eq!(s.providers, vec!["Microsoft Entra ID"]);
        assert_eq!(s.unauthenticated.as_deref(), Some("Sent to sign in"));
        assert_eq!(s.client_id.as_deref(), Some("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"));
        assert!(!format!("{s:?}").contains("SECRET"));

        let off = parse_sign_in(&json!({ "properties": { "platform": { "enabled": false } } }));
        assert_eq!(off.enabled, Some(false));
        assert!(off.providers.is_empty() && off.client_id.is_none());
    }

    #[test]
    fn scopes_read_like_places() {
        let subs = HashMap::from([("abc".to_string(), "Production".to_string())]);
        assert_eq!(readable_scope("/subscriptions/ABC", &subs), "Subscription Production");
        assert_eq!(readable_scope("/subscriptions/abc/resourceGroups/rg-app", &subs), "Resource group rg-app");
        assert_eq!(readable_scope("/subscriptions/abc/resourceGroups/rg/providers/Microsoft.KeyVault/vaults/kv-prod", &subs), "Key Vault kv-prod");
        assert_eq!(readable_scope("/subscriptions/abc/resourceGroups/rg/providers/Microsoft.Foo/widgets/w1", &subs), "widgets w1");
        assert_eq!(readable_scope("/providers/Microsoft.Management/managementGroups/corp", &subs), "Management group corp");
    }

    #[test]
    fn role_query_takes_only_guids() {
        assert!(role_query(&["11111111-2222-3333-4444-555555555555"]).unwrap().contains("in~ ('11111111-2222-3333-4444-555555555555')"));
        assert_eq!(role_query(&["11111111-2222-3333-4444-555555555555", "x') | project secret"]), None);
        assert_eq!(role_query(&[]), None);
    }

    #[test]
    fn permission_names_cover_roles_and_scopes() {
        let sp = json!({
            "appRoles": [{ "id": "DF021288-BDEF-4463-88DB-98F22DE89214", "value": "User.Read.All", "displayName": "Read all users' full profiles" }],
            "oauth2PermissionScopes": [{ "id": "e1fe6dd8-ba31-4d61-89e7-88639da4683d", "value": "User.Read", "adminConsentDisplayName": "Sign in and read user profile" }]
        });
        let names = permission_names(&sp);
        assert_eq!(names["df021288-bdef-4463-88db-98f22de89214"], ("User.Read.All".to_string(), "Application", Some("Read all users' full profiles".to_string())));
        assert_eq!(names["e1fe6dd8-ba31-4d61-89e7-88639da4683d"], ("User.Read".to_string(), "Delegated", Some("Sign in and read user profile".to_string())));
    }

    #[test]
    fn guid_check() {
        assert!(is_guid("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"));
        assert!(!is_guid("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f"));
        assert!(!is_guid("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1fg"));
        assert!(!is_guid("0f1e2d3c4b5a-6978-8796-a5b4c3d2e1f0-"));
    }
}
