//! Azure AD B2C directories linked to the tenant's subscriptions, and their app registrations:
//! which registration belongs to an app (by its sign-in settings, its web address or its name),
//! the permissions it offers, such as forms.read, and which apps have been granted them.
//!
//! Only app registrations, service principals and grants are read, never users: users and groups
//! that hold a permission are counted, not named. Only counts go into Lamplighter's log.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use super::client::{Arm, AzError};
use super::identity::{self, is_guid, text, AppIdentity, ApiPermission, LinkHints, Principals};

const GRAPH: &str = "https://graph.microsoft.com/v1.0";
/// Pages of 999. A directory with more app registrations than this is read in part.
const MAX_PAGES: usize = 10;
/// At most this many registrations are shown for one app.
const MAX_LINKS: usize = 4;
/// The registrations offered when choosing one by hand.
const MAX_CHOICES: usize = 300;

pub const DIRECTORY_QUERY: &str = "resources
| where type =~ 'microsoft.azureactivedirectory/b2cdirectories'
| project domain = tolower(name), tenantId = tolower(tostring(properties.tenantId))";

/// A B2C directory named in the subscriptions, with its tenant ID and domain checked.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectoryRef {
    pub tenant_id: String,
    pub domain: String,
}

fn valid_domain(d: &str) -> bool {
    !d.is_empty() && d.len() < 254 && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

pub fn parse_directories(rows: &[Value]) -> Vec<DirectoryRef> {
    let mut seen = HashSet::new();
    let mut out: Vec<DirectoryRef> = rows
        .iter()
        .filter_map(|r| {
            let tenant_id = text(&r["tenantId"])?.to_lowercase();
            let domain = text(&r["domain"])?.to_lowercase();
            (is_guid(&tenant_id) && valid_domain(&domain) && seen.insert(tenant_id.clone())).then_some(DirectoryRef { tenant_id, domain })
        })
        .collect();
    out.sort_by(|a, b| a.domain.cmp(&b.domain));
    out
}

/// Resource Manager's list of the tenants the signed-in account belongs to, with their types.
pub const TENANTS_PATH: &str = "/tenants?api-version=2022-12-01";

/// The B2C directories the account belongs to, from Resource Manager's tenant list. This finds a
/// directory someone was invited to even without Reader on its Azure resource, which is all
/// `DIRECTORY_QUERY` can see. The name is its onmicrosoft.com domain where it has one (the one
/// `az login --tenant` takes), since a custom default domain like auth.example.ca reads less clearly.
pub fn parse_member_tenants(v: &Value) -> Vec<DirectoryRef> {
    let mut out: Vec<DirectoryRef> = v["value"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["tenantType"].as_str().is_some_and(|k| k.eq_ignore_ascii_case("AAD B2C")))
        .filter_map(|t| {
            let tenant_id = text(&t["tenantId"])?.to_lowercase();
            let domains: Vec<String> = t["domains"].as_array().into_iter().flatten().filter_map(text).map(|d| d.to_lowercase()).collect();
            let domain = domains
                .iter()
                .find(|d| d.ends_with(".onmicrosoft.com"))
                .cloned()
                .or_else(|| text(&t["defaultDomain"]).map(|d| d.to_lowercase()))?;
            (is_guid(&tenant_id) && valid_domain(&domain)).then_some(DirectoryRef { tenant_id, domain })
        })
        .collect();
    out.sort_by(|a, b| a.domain.cmp(&b.domain));
    out
}

/// Both lists together, once each: a directory's resource name wins over its tenant-list name.
/// The tenant being checked is never one of its own B2C directories.
pub fn merge_directories(by_resource: Vec<DirectoryRef>, by_membership: Vec<DirectoryRef>, tenant_id: &str) -> Vec<DirectoryRef> {
    let mut seen = HashSet::new();
    let mut out: Vec<DirectoryRef> = by_resource
        .into_iter()
        .chain(by_membership)
        .filter(|d| !d.tenant_id.eq_ignore_ascii_case(tenant_id) && seen.insert(d.tenant_id.clone()))
        .collect();
    out.sort_by(|a, b| a.domain.cmp(&b.domain));
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Problem {
    /// No token: the account hasn't signed in to that directory.
    SignIn,
    /// Signed in, but not allowed to read app registrations.
    NoAccess,
    Other,
}

/// What one directory held when it was read.
pub struct Directory {
    pub tenant_id: String,
    pub domain: String,
    pub apps: Vec<Value>,
    /// Service principal object ID (lower-case) → (app ID, lower-case; name).
    pub principals: HashMap<String, (String, String)>,
    pub problem: Option<Problem>,
    graph: Option<Arm>,
}

/// Follows Graph's next links, which must stay on graph.microsoft.com (the token goes with them).
async fn all_pages(graph: &Arm, first: String) -> Result<Vec<Value>, AzError> {
    let mut out = Vec::new();
    let mut next = Some(first);
    let mut pages = 0;
    while let Some(url) = next.take() {
        if !url.starts_with(&format!("{GRAPH}/")) {
            break;
        }
        let page = graph.get_url(&url).await?;
        out.extend(page["value"].as_array().into_iter().flatten().cloned());
        pages += 1;
        next = text(&page["@odata.nextLink"]).filter(|_| pages < MAX_PAGES);
    }
    Ok(out)
}

/// Reads a directory's app registrations and service principals, with a Graph client for that
/// directory (None when the account has no token for it).
pub async fn load(r: DirectoryRef, graph: Option<Arm>) -> Directory {
    let mut d = Directory { tenant_id: r.tenant_id, domain: r.domain, apps: Vec::new(), principals: HashMap::new(), problem: None, graph: None };
    let Some(graph) = graph else {
        d.problem = Some(Problem::SignIn);
        return d;
    };
    let apps_url = format!("{GRAPH}/applications?$select=id,appId,displayName,identifierUris,web,spa,api,appRoles,requiredResourceAccess&$top=999");
    let sps_url = format!("{GRAPH}/servicePrincipals?$select=id,appId,displayName&$top=999");
    let (apps, sps) = tokio::join!(all_pages(&graph, apps_url), all_pages(&graph, sps_url));
    match apps {
        Ok(apps) => d.apps = apps.into_iter().filter(|a| text(&a["appId"]).is_some_and(|id| is_guid(&id))).collect(),
        Err(AzError::Status { status: 401 | 403, .. }) => d.problem = Some(Problem::NoAccess),
        Err(_) => d.problem = Some(Problem::Other),
    }
    for sp in sps.unwrap_or_default() {
        if let (Some(id), Some(app_id)) = (text(&sp["id"]), text(&sp["appId"])) {
            let name = text(&sp["displayName"]).unwrap_or_else(|| "An app".into());
            d.principals.insert(id.to_lowercase(), (app_id.to_lowercase(), name));
        }
    }
    d.graph = Some(graph);
    d
}

// ---------- Which registration is the app's ----------

const ENV_WORDS: [(&str, &str); 11] = [
    ("prod", "prod"), ("production", "prod"), ("prd", "prod"), ("dev", "dev"), ("development", "dev"),
    ("test", "test"), ("tst", "test"), ("qa", "qa"), ("uat", "uat"), ("stage", "stage"), ("staging", "stage"),
];
/// Words that say which half of an app something is: "-api" and "-ui" are the same product.
const ROLE_WORDS: [(&str, &str); 7] = [("api", "api"), ("backend", "api"), ("server", "api"), ("ui", "ui"), ("spa", "ui"), ("frontend", "ui"), ("client", "ui")];
const NOISE_WORDS: [&str; 8] = ["app", "func", "fn", "web", "site", "as", "wa", "b2c"];
/// A registration name shorter than this only matches an app's whole name, not part of it.
const MIN_PART: usize = 5;

/// A name's words without environment, role and filler words, plus the environment and role it
/// names. "x100-team-formframework-api" → (["x100", "team", "formframework"], None, Some("api")).
#[derive(Debug, PartialEq)]
pub struct NameParts {
    pub words: Vec<String>,
    pub env: Option<&'static str>,
    pub role: Option<&'static str>,
}

pub fn name_parts(name: &str) -> NameParts {
    let lower = name.to_lowercase();
    let all: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let find = |table: &[(&str, &'static str)]| all.iter().find_map(|w| table.iter().find(|(word, _)| word == w).map(|(_, tag)| *tag));
    let tagged = |w: &&str| ENV_WORDS.iter().chain(ROLE_WORDS.iter()).any(|(word, _)| word == w) || NOISE_WORDS.contains(w);
    NameParts { words: all.iter().filter(|w| !tagged(w)).map(|w| w.to_string()).collect(), env: find(&ENV_WORDS), role: find(&ROLE_WORDS) }
}

/// "Data Services (Student Data)" → "Data Services ".
fn without_brackets(name: &str) -> String {
    let mut depth = 0usize;
    name.chars()
        .filter(|c| match c {
            '(' | '[' => { depth += 1; false }
            ')' | ']' => { depth = depth.saturating_sub(1); false }
            _ => depth == 0,
        })
        .collect()
}

/// How strongly a registration's name matches an app's: the length of the registration's name
/// (its words run together) when it appears as a run of the app's words. "Form Framework" in
/// "x100-team-formframework-api" scores 13; "Data Services (Student Data)" matches "…-dataservices"
/// without the part in brackets. None when it doesn't appear.
pub fn name_score(site: &NameParts, registration: &str) -> Option<usize> {
    let whole: String = site.words.concat();
    let mut runs: HashSet<String> = HashSet::new();
    for i in 0..site.words.len() {
        for j in i + 1..=site.words.len() {
            runs.insert(site.words[i..j].concat());
        }
    }
    [registration.to_string(), without_brackets(registration)]
        .iter()
        .map(|n| name_parts(n).words.concat())
        .filter(|key| !key.is_empty() && (key == &whole || (key.len() >= MIN_PART && runs.contains(key))))
        .map(|key| key.len())
        .max()
}

/// Keeps the candidates tagged like the app ("-dev" means the Dev registration, "-ui" the UI's);
/// if none is, the untagged ones. With no tag on the app, all of them.
fn prefer<T>(items: Vec<T>, site: Option<&'static str>, tag: impl Fn(&T) -> Option<&'static str>) -> Vec<T> {
    let Some(site) = site else { return items };
    let same = items.iter().any(|i| tag(i) == Some(site));
    items.into_iter().filter(|i| if same { tag(i) == Some(site) } else { tag(i).is_none() }).collect()
}

fn host(url: &str) -> Option<String> {
    reqwest::Url::parse(url).ok()?.host_str().map(str::to_lowercase)
}

fn strings(v: &Value) -> impl Iterator<Item = String> + '_ {
    v.as_array().into_iter().flatten().filter_map(text)
}

pub const BY_CHOICE: &str = "You chose it";
pub const BY_SIGN_IN: &str = "Named in the app’s sign-in settings";
pub const BY_ADDRESS: &str = "Lists the app’s web address";
pub const BY_NAME: &str = "Its name matches the app’s";

pub struct Linked<'a> {
    pub dir: &'a Directory,
    pub app: &'a Value,
    pub how: &'static str,
}

/// The registrations that belong to the app, strongest evidence first. A name match is only a
/// guess, so it's dropped when you've chosen one yourself.
pub fn link<'a>(dirs: &'a [Directory], hints: &LinkHints, chosen: Option<(&str, &str)>) -> Vec<Linked<'a>> {
    let site = name_parts(&hints.site_name);
    let mut strong: Vec<Linked> = Vec::new();
    let mut by_name: Vec<(Linked, usize, NameParts)> = Vec::new();
    for dir in dirs {
        for app in &dir.apps {
            let Some(app_id) = text(&app["appId"]).map(|s| s.to_lowercase()) else { continue };
            let uris: Vec<String> = strings(&app["identifierUris"]).map(|u| u.to_lowercase()).collect();
            let how = if chosen.is_some_and(|(d, a)| d.eq_ignore_ascii_case(&dir.tenant_id) && a.eq_ignore_ascii_case(&app_id)) {
                Some(BY_CHOICE)
            } else if hints.client_ids.contains(&app_id) || hints.audiences.contains(&app_id) || uris.iter().any(|u| hints.audiences.contains(u)) {
                Some(BY_SIGN_IN)
            } else {
                let urls = strings(&app["web"]["redirectUris"])
                    .chain(strings(&app["spa"]["redirectUris"]))
                    .chain(text(&app["web"]["homePageUrl"]))
                    .chain(uris.iter().cloned());
                urls.filter_map(|u| host(&u)).any(|h| hints.host_names.contains(&h)).then_some(BY_ADDRESS)
            };
            match how {
                Some(how) => strong.push(Linked { dir, app, how }),
                None if !site.words.is_empty() && chosen.is_none() => {
                    let name = text(&app["displayName"]).unwrap_or_default();
                    if let Some(score) = name_score(&site, &name) {
                        by_name.push((Linked { dir, app, how: BY_NAME }, score, name_parts(&name)));
                    }
                }
                None => {}
            }
        }
    }
    // The longest name wins ("Form Framework" over "Framework"), then the one for the same
    // environment and the same half of the app.
    let best = by_name.iter().map(|(_, score, _)| *score).max().unwrap_or(0);
    let by_name: Vec<_> = by_name.into_iter().filter(|(_, score, _)| *score == best).collect();
    let by_name = prefer(by_name, site.env, |(_, _, n)| n.env);
    let names = prefer(by_name, site.role, |(_, _, n)| n.role).into_iter();
    strong.sort_by_key(|l| [BY_CHOICE, BY_SIGN_IN, BY_ADDRESS].iter().position(|h| *h == l.how));
    let mut seen = HashSet::new();
    strong
        .into_iter()
        .chain(names.map(|(l, _, _)| l))
        .filter(|l| seen.insert((l.dir.tenant_id.clone(), text(&l.app["appId"]).unwrap_or_default().to_lowercase())))
        .take(MAX_LINKS)
        .collect()
}

// ---------- What a registration offers, and to whom ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClientRef {
    pub name: String,
    /// Set when the client is registered in the same directory, so the portal can open it.
    pub app_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferedPermission {
    /// "forms.read".
    pub permission: String,
    /// "Delegated", "Application" or "User role".
    pub kind: &'static str,
    /// Its display name, e.g. "Read forms".
    pub label: Option<String>,
    pub enabled: bool,
    pub granted_to: Vec<ClientRef>,
    /// Apps that ask for it but haven't been granted it.
    pub asked_by: Vec<ClientRef>,
    /// Users and groups that hold it: counted, never named.
    pub users: usize,
    pub groups: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryApp {
    /// "example.onmicrosoft.com".
    pub directory: String,
    pub directory_id: String,
    pub name: String,
    pub app_id: String,
    pub matched_by: &'static str,
    pub offers: Vec<OfferedPermission>,
    /// False when who's been granted what couldn't be read.
    pub grants_known: bool,
    /// What this registration itself asks for.
    pub asks_for: Vec<ApiPermission>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryChoice {
    pub directory: String,
    pub directory_id: String,
    pub app_id: String,
    pub name: String,
}

struct Offer {
    id: String,
    permission: OfferedPermission,
}

/// The scopes and app roles an app registration offers, with no grants yet.
fn offers_of(app: &Value) -> Vec<Offer> {
    let mut out = Vec::new();
    let blank = |permission: String, kind, label, enabled| OfferedPermission { permission, kind, label, enabled, granted_to: Vec::new(), asked_by: Vec::new(), users: 0, groups: 0 };
    for s in app["api"]["oauth2PermissionScopes"].as_array().into_iter().flatten() {
        if let (Some(id), Some(value)) = (text(&s["id"]), text(&s["value"])) {
            let label = text(&s["adminConsentDisplayName"]).or_else(|| text(&s["userConsentDisplayName"]));
            out.push(Offer { id: id.to_lowercase(), permission: blank(value, "Delegated", label, s["isEnabled"].as_bool() != Some(false)) });
        }
    }
    for r in app["appRoles"].as_array().into_iter().flatten() {
        let Some(id) = text(&r["id"]) else { continue };
        let types: Vec<String> = strings(&r["allowedMemberTypes"]).collect();
        let kind = if types.iter().any(|t| t == "Application") { "Application" } else { "User role" };
        let label = text(&r["displayName"]);
        let Some(value) = text(&r["value"]).or_else(|| label.clone()) else { continue };
        out.push(Offer { id: id.to_lowercase(), permission: blank(value, kind, label, r["isEnabled"].as_bool() != Some(false)) });
    }
    out
}

pub fn offers_anything(app: &Value) -> bool {
    !offers_of(app).is_empty()
}

/// Fills in who asks for and holds each permission. `assignments` are app role assignments to
/// the registration's service principal; `grants` are its delegated permission grants.
fn build_offers(dir_apps: &[Value], principals: &HashMap<String, (String, String)>, app: &Value, assignments: &[Value], grants: &[Value]) -> Vec<OfferedPermission> {
    let app_id = text(&app["appId"]).unwrap_or_default().to_lowercase();
    let registered: HashSet<String> = dir_apps.iter().filter_map(|a| text(&a["appId"]).map(|s| s.to_lowercase())).collect();
    let client = |sp_id: &str| -> Option<ClientRef> {
        let (client_app, name) = principals.get(&sp_id.to_lowercase())?;
        Some(ClientRef { name: name.clone(), app_id: registered.contains(client_app).then(|| client_app.clone()) })
    };
    let mut offers = offers_of(app);
    let index: HashMap<String, usize> = offers.iter().enumerate().map(|(i, o)| (o.id.clone(), i)).collect();
    let by_value: HashMap<String, usize> = offers.iter().enumerate().filter(|(_, o)| o.permission.kind == "Delegated").map(|(i, o)| (o.permission.permission.to_lowercase(), i)).collect();

    for a in assignments {
        let Some(&i) = text(&a["appRoleId"]).and_then(|id| index.get(&id.to_lowercase())) else { continue };
        let p = &mut offers[i].permission;
        match a["principalType"].as_str() {
            Some("User") => p.users += 1,
            Some("Group") => p.groups += 1,
            _ => p.granted_to.extend(text(&a["principalId"]).and_then(|id| client(&id))),
        }
    }
    for g in grants {
        let scopes: Vec<usize> = text(&g["scope"]).unwrap_or_default().split_whitespace().filter_map(|s| by_value.get(&s.to_lowercase()).copied()).collect();
        let all_users = g["consentType"].as_str() == Some("AllPrincipals");
        let who = text(&g["clientId"]).and_then(|id| client(&id));
        for i in scopes {
            let p = &mut offers[i].permission;
            if all_users {
                p.granted_to.extend(who.clone());
            } else {
                p.users += 1;
            }
        }
    }
    for c in dir_apps {
        let name = text(&c["displayName"]).unwrap_or_else(|| "An app".into());
        let c_id = text(&c["appId"]).unwrap_or_default().to_lowercase();
        for resource in c["requiredResourceAccess"].as_array().into_iter().flatten() {
            if text(&resource["resourceAppId"]).map(|s| s.to_lowercase()).as_deref() != Some(app_id.as_str()) {
                continue;
            }
            for access in resource["resourceAccess"].as_array().into_iter().flatten() {
                if let Some(&i) = text(&access["id"]).and_then(|id| index.get(&id.to_lowercase())) {
                    offers[i].permission.asked_by.push(ClientRef { name: name.clone(), app_id: Some(c_id.clone()) });
                }
            }
        }
    }
    let key = |c: &ClientRef| (c.name.to_lowercase(), c.app_id.clone());
    offers
        .into_iter()
        .map(|o| {
            let mut p = o.permission;
            p.granted_to.sort_by_key(key);
            p.granted_to.dedup();
            let granted: HashSet<(String, Option<String>)> = p.granted_to.iter().map(key).collect();
            p.asked_by.retain(|c| !granted.contains(&key(c)));
            p.asked_by.sort_by_key(key);
            p.asked_by.dedup();
            p
        })
        .collect()
}

async fn describe(dir: &Directory, app: &Value, how: &'static str) -> DirectoryApp {
    let app_id = text(&app["appId"]).unwrap_or_default().to_lowercase();
    let mut out = DirectoryApp {
        directory: dir.domain.clone(),
        directory_id: dir.tenant_id.clone(),
        name: text(&app["displayName"]).unwrap_or_else(|| "App registration".into()),
        app_id: app_id.clone(),
        matched_by: how,
        offers: Vec::new(),
        grants_known: false,
        asks_for: Vec::new(),
    };
    let Some(graph) = &dir.graph else { return out };
    let sp_id = dir.principals.iter().find(|(_, (a, _))| *a == app_id).map(|(id, _)| id.clone()).filter(|id| is_guid(id));
    let (mut assignments, mut grants) = (Vec::new(), Vec::new());
    if offers_anything(app) {
        if let Some(sp) = &sp_id {
            let (a, g) = tokio::join!(
                all_pages(graph, format!("{GRAPH}/servicePrincipals/{sp}/appRoleAssignedTo?$select=principalId,principalType,appRoleId&$top=999")),
                all_pages(graph, format!("{GRAPH}/oauth2PermissionGrants?$filter=resourceId%20eq%20'{sp}'"))
            );
            out.grants_known = a.is_ok() && g.is_ok();
            assignments = a.unwrap_or_default();
            grants = g.unwrap_or_default();
        }
    }
    out.offers = build_offers(&dir.apps, &dir.principals, app, &assignments, &grants);
    if app["requiredResourceAccess"].as_array().is_some_and(|r| !r.is_empty()) {
        let mut principals = Principals::default();
        out.asks_for = identity::asked_permissions(graph, &mut principals, app, &app_id).await;
    }
    out
}

/// Adds the B2C registrations that belong to the app, the ones you could choose from, and what
/// couldn't be read.
pub async fn add_to(found: &mut AppIdentity, dirs: &[Directory], chosen: Option<(&str, &str)>) {
    found.directories = dirs.len();
    found.directories_read = dirs.iter().filter(|d| d.problem.is_none()).count();
    let links = link(dirs, &found.hints, chosen);
    found.directory_apps = futures::future::join_all(links.iter().map(|l| describe(l.dir, l.app, l.how))).await;

    // The sign-in app registration may live in a B2C directory rather than this tenant.
    if let Some(client_id) = found.sign_in.client_id.clone() {
        let in_dir = dirs.iter().flat_map(|d| &d.apps).find(|a| text(&a["appId"]).is_some_and(|id| id.eq_ignore_ascii_case(&client_id)));
        if let Some(app) = in_dir {
            found.sign_in.app_name = found.sign_in.app_name.take().or_else(|| text(&app["displayName"]));
        } else if found.sign_in_app_missing {
            found.notes.push("The sign-in app registration wasn’t found in this tenant or your B2C directories, or your account can’t see it.".into());
        }
    }

    let mut choices: Vec<DirectoryChoice> = dirs
        .iter()
        .flat_map(|d| d.apps.iter().filter(|a| offers_anything(a)).map(move |a| (d, a)))
        .filter_map(|(d, a)| {
            Some(DirectoryChoice { directory: d.domain.clone(), directory_id: d.tenant_id.clone(), app_id: text(&a["appId"])?.to_lowercase(), name: text(&a["displayName"])? })
        })
        .collect();
    choices.sort_by(|a, b| (a.name.to_lowercase(), &a.directory).cmp(&(b.name.to_lowercase(), &b.directory)));
    choices.truncate(MAX_CHOICES);
    found.directory_choices = choices;

    let names = |p: Problem| dirs.iter().filter(|d| d.problem == Some(p)).map(|d| d.domain.as_str()).collect::<Vec<_>>();
    let (sign_in, no_access, other) = (names(Problem::SignIn), names(Problem::NoAccess), names(Problem::Other));
    if !sign_in.is_empty() {
        let example = sign_in[0];
        found.directory_notes.push(format!(
            "Not signed in to {}. To read one, run “az login --tenant {example} --allow-no-subscriptions”, then Refresh.",
            sign_in.join(", ")
        ));
    }
    if !no_access.is_empty() {
        found.directory_notes.push(format!(
            "Your account can’t read app registrations in {}. The Directory Readers role there is enough.",
            no_access.join(", ")
        ));
    }
    if !other.is_empty() {
        found.directory_notes.push(format!("Couldn’t read {}.", other.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir(apps: Vec<Value>) -> Directory {
        Directory { tenant_id: "5c5c5c5c-6d6d-4e4e-8f8f-a0a0a0a0a0a0".into(), domain: "sample.onmicrosoft.com".into(), apps, principals: HashMap::new(), problem: None, graph: None }
    }

    fn hints(site: &str) -> LinkHints {
        LinkHints { site_name: site.into(), host_names: vec![format!("{site}.azurewebsites.net")], ..Default::default() }
    }

    #[test]
    fn directories_need_a_guid_and_a_plain_domain() {
        let rows = vec![
            json!({ "tenantId": "5C5C5C5C-6D6D-4E4E-8F8F-A0A0A0A0A0A0", "domain": "sample.onmicrosoft.com" }),
            json!({ "tenantId": "5c5c5c5c-6d6d-4e4e-8f8f-a0a0a0a0a0a0", "domain": "again.onmicrosoft.com" }),
            json!({ "tenantId": "not-a-guid", "domain": "x.onmicrosoft.com" }),
            json!({ "tenantId": "11111111-2222-3333-4444-555555555555", "domain": "bad domain/../" }),
        ];
        assert_eq!(parse_directories(&rows), vec![DirectoryRef { tenant_id: "5c5c5c5c-6d6d-4e4e-8f8f-a0a0a0a0a0a0".into(), domain: "sample.onmicrosoft.com".into() }]);
    }

    #[test]
    fn finds_b2c_directories_the_account_belongs_to() {
        // Resource Manager's answer, trimmed: a work tenant, and B2C directories with and
        // without a custom default domain.
        let v = json!({ "value": [
            { "tenantId": "aaaaaaaa-0000-0000-0000-000000000001", "tenantType": "AAD", "defaultDomain": "example.ca", "domains": ["example.ca"] },
            { "tenantId": "5C5C5C5C-6D6D-4E4E-8F8F-A0A0A0A0A0A0", "tenantType": "AAD B2C", "defaultDomain": "auth.example.ca",
              "domains": ["sample.onmicrosoft.com", "auth.example.ca"] },
            { "tenantId": "bbbbbbbb-0000-0000-0000-000000000002", "tenantType": "AAD B2C", "defaultDomain": "other.onmicrosoft.com" },
            { "tenantId": "not-a-guid", "tenantType": "AAD B2C", "defaultDomain": "x.onmicrosoft.com" },
            { "tenantId": "cccccccc-0000-0000-0000-000000000003", "tenantType": "AAD B2C" }
        ] });
        let found = parse_member_tenants(&v);
        assert_eq!(
            found,
            vec![
                DirectoryRef { tenant_id: "bbbbbbbb-0000-0000-0000-000000000002".into(), domain: "other.onmicrosoft.com".into() },
                DirectoryRef { tenant_id: "5c5c5c5c-6d6d-4e4e-8f8f-a0a0a0a0a0a0".into(), domain: "sample.onmicrosoft.com".into() },
            ]
        );
        assert!(parse_member_tenants(&json!({})).is_empty());
    }

    #[test]
    fn merges_both_lists_once_each() {
        let r = |id: &str, domain: &str| DirectoryRef { tenant_id: id.into(), domain: domain.into() };
        let by_resource = vec![r("5c5c5c5c-6d6d-4e4e-8f8f-a0a0a0a0a0a0", "sample.onmicrosoft.com")];
        let by_membership = vec![
            r("5c5c5c5c-6d6d-4e4e-8f8f-a0a0a0a0a0a0", "auth.example.ca"),
            r("bbbbbbbb-0000-0000-0000-000000000002", "another.onmicrosoft.com"),
            r("aaaaaaaa-0000-0000-0000-000000000001", "home.onmicrosoft.com"),
        ];
        let merged = merge_directories(by_resource, by_membership, "AAAAAAAA-0000-0000-0000-000000000001");
        assert_eq!(merged, vec![r("bbbbbbbb-0000-0000-0000-000000000002", "another.onmicrosoft.com"), r("5c5c5c5c-6d6d-4e4e-8f8f-a0a0a0a0a0a0", "sample.onmicrosoft.com")]);
    }

    #[test]
    fn names_drop_environment_role_and_filler_words() {
        let p = name_parts("x100-team-formframework-api-prod");
        assert_eq!(p.words, vec!["x100", "team", "formframework"]);
        assert_eq!((p.env, p.role), (Some("prod"), Some("api")));
        assert_eq!(name_parts("Forms UI (Production)").role, Some("ui"));
    }

    #[test]
    fn registration_names_match_runs_of_app_words() {
        let site = name_parts("x100-team-formframework-api");
        assert_eq!(name_score(&site, "Form Framework"), Some(13));
        assert_eq!(name_score(&site, "FormFramework API"), Some(13));
        // Whole words only: "formframework" doesn't contain the word "framework".
        assert_eq!(name_score(&site, "Framework"), None);
        assert_eq!(name_score(&name_parts("x100-form-framework-api"), "Framework"), Some(9));
        assert_eq!(name_score(&name_parts("x100-team-dataservices"), "Data Services (Student Data)"), Some(12));
        assert_eq!(name_score(&name_parts("x100-team-docstore"), "DocStore"), Some(8));
        assert_eq!(name_score(&name_parts("x100-team-docstore"), "DocConvert"), None);
        // Short names only match a whole app name, so "Hub" isn't in every "…-hub-…".
        assert_eq!(name_score(&name_parts("x100-hr-staff-hub"), "Hub"), None);
        assert_eq!(name_score(&name_parts("hub"), "Hub"), Some(3));
        assert_eq!(name_score(&name_parts("x100-team-staffportal-ui"), "Portal"), None);
    }

    #[test]
    fn links_by_sign_in_address_then_name() {
        let d = dir(vec![
            json!({ "appId": "aaaaaaaa-0000-0000-0000-000000000001", "displayName": "Forms API Prod" }),
            json!({ "appId": "aaaaaaaa-0000-0000-0000-000000000002", "displayName": "Forms API Dev" }),
            json!({ "appId": "aaaaaaaa-0000-0000-0000-000000000003", "displayName": "Portal", "spa": { "redirectUris": ["https://forms-api-dev.azurewebsites.net/auth"] } }),
            json!({ "appId": "aaaaaaaa-0000-0000-0000-000000000004", "displayName": "Other", "identifierUris": ["https://sample.onmicrosoft.com/forms"] }),
        ]);
        let dirs = [d];
        let mut h = hints("forms-api-dev");
        h.audiences = vec!["https://sample.onmicrosoft.com/forms".into()];
        let found: Vec<(&str, &str)> = link(&dirs, &h, None).iter().map(|l| (l.app["displayName"].as_str().unwrap(), l.how)).collect();
        assert_eq!(found, vec![("Other", BY_SIGN_IN), ("Portal", BY_ADDRESS), ("Forms API Dev", BY_NAME)]);

        // No environment in the app's name: every same-named registration is a candidate.
        let names: Vec<&str> = link(&dirs, &LinkHints { site_name: "forms-api".into(), ..Default::default() }, None).iter().map(|l| l.app["displayName"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["Forms API Prod", "Forms API Dev"]);

        // The longest name wins, and the API half of an app prefers a registration that isn't the UI's.
        let d = dir(vec![
            json!({ "appId": "aaaaaaaa-0000-0000-0000-000000000011", "displayName": "Framework" }),
            json!({ "appId": "aaaaaaaa-0000-0000-0000-000000000012", "displayName": "Form Framework" }),
            json!({ "appId": "aaaaaaaa-0000-0000-0000-000000000013", "displayName": "Form Framework UI" }),
        ]);
        let named = [d];
        let pick = |site: &str| link(&named, &LinkHints { site_name: site.into(), ..Default::default() }, None).iter().map(|l| l.app["displayName"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(pick("x100-team-form-framework-api"), vec!["Form Framework"]);
        assert_eq!(pick("x100-team-formframework-ui"), vec!["Form Framework UI"]);
        assert_eq!(pick("x100-team-formframework"), vec!["Form Framework", "Form Framework UI"]);

        // Choosing one drops the name guesses.
        let chosen = link(&dirs, &hints("forms-api-dev"), Some(("5C5C5C5C-6D6D-4E4E-8F8F-A0A0A0A0A0A0", "aaaaaaaa-0000-0000-0000-000000000001")));
        let chosen: Vec<(&str, &str)> = chosen.iter().map(|l| (l.app["displayName"].as_str().unwrap(), l.how)).collect();
        assert_eq!(chosen, vec![("Forms API Prod", BY_CHOICE), ("Portal", BY_ADDRESS)]);
    }

    #[test]
    fn offers_show_who_is_granted_and_who_only_asks() {
        let read = "11111111-0000-0000-0000-000000000001";
        let read_all = "11111111-0000-0000-0000-000000000002";
        let api = json!({
            "appId": "aaaaaaaa-0000-0000-0000-00000000000a", "displayName": "Forms API",
            "api": { "oauth2PermissionScopes": [{ "id": read, "value": "forms.read", "adminConsentDisplayName": "Read forms", "isEnabled": true }] },
            "appRoles": [{ "id": read_all, "value": "forms.readall", "displayName": "Read all forms", "allowedMemberTypes": ["Application"], "isEnabled": true }]
        });
        let partner = json!({ "appId": "bbbbbbbb-0000-0000-0000-00000000000b", "displayName": "Partner portal",
            "requiredResourceAccess": [{ "resourceAppId": "AAAAAAAA-0000-0000-0000-00000000000A", "resourceAccess": [{ "id": read, "type": "Scope" }, { "id": read_all, "type": "Role" }] }] });
        let report = json!({ "appId": "cccccccc-0000-0000-0000-00000000000c", "displayName": "Reporting job",
            "requiredResourceAccess": [{ "resourceAppId": "aaaaaaaa-0000-0000-0000-00000000000a", "resourceAccess": [{ "id": read_all, "type": "Role" }] }] });
        let apps = vec![api.clone(), partner, report];
        let principals = HashMap::from([
            ("sp-partner".to_string(), ("bbbbbbbb-0000-0000-0000-00000000000b".to_string(), "Partner portal".to_string())),
            ("sp-report".to_string(), ("cccccccc-0000-0000-0000-00000000000c".to_string(), "Reporting job".to_string())),
        ]);
        let assignments = vec![
            json!({ "principalId": "sp-report", "principalType": "ServicePrincipal", "appRoleId": read_all }),
            json!({ "principalId": "someone", "principalType": "User", "appRoleId": read_all }),
        ];
        let grants = vec![
            json!({ "clientId": "sp-partner", "consentType": "AllPrincipals", "scope": "openid forms.read" }),
            json!({ "clientId": "sp-partner", "consentType": "Principal", "scope": "forms.read" }),
        ];
        let offers = build_offers(&apps, &principals, &api, &assignments, &grants);
        let names = |c: &[ClientRef]| c.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(offers[0].permission, "forms.read");
        assert_eq!(offers[0].kind, "Delegated");
        assert_eq!(names(&offers[0].granted_to), vec!["Partner portal"]);
        assert!(offers[0].asked_by.is_empty());
        assert_eq!(offers[0].users, 1);
        assert_eq!(offers[1].permission, "forms.readall");
        assert_eq!(offers[1].kind, "Application");
        assert_eq!(names(&offers[1].granted_to), vec!["Reporting job"]);
        assert_eq!(names(&offers[1].asked_by), vec!["Partner portal"]);
        assert_eq!((offers[1].users, offers[1].groups), (1, 0));
        assert_eq!(offers[1].granted_to[0].app_id.as_deref(), Some("cccccccc-0000-0000-0000-00000000000c"));
    }
}
