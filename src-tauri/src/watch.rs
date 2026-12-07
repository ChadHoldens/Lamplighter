//! Your watch list: resource groups, resource types and single resources you've added, for
//! each Azure account. By default Lamplighter checks everything of the types it knows, plus
//! whatever is on the list (any type, with Resource Health). With "only my watch list" on, it
//! checks just what's on the list. Kept in Lamplighter's app-data folder, so each computer has
//! its own. Every rule is checked here before it's saved or put into a query.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::azure::client::{Arm, AzError};
use crate::azure::secrets::is_guid;
use crate::error::{AppError, ErrorKind};

/// The most rules one account's list can hold.
pub const MAX_RULES: usize = 200;
/// The most resources of other types one check adds, so a big resource group can't swamp the window.
pub const MAX_OTHER: usize = 500;

/// The types Lamplighter has its own checks for. Resource Graph reports types in lower case.
pub const SUPPORTED_TYPES: &[&str] = &[
    "microsoft.web/sites",
    "microsoft.web/sites/slots",
    "microsoft.web/serverfarms",
    "microsoft.web/certificates",
    "microsoft.sql/managedinstances",
    "microsoft.logic/workflows",
    "microsoft.datafactory/factories",
    "microsoft.keyvault/vaults",
];

/// Types a whole resource group doesn't bring along: alert rules, dashboards and the like have
/// no health of their own. Adding the type, or the resource itself, still works.
const QUIET_TYPES: &[&str] = &[
    "microsoft.insights/actiongroups",
    "microsoft.insights/metricalerts",
    "microsoft.insights/scheduledqueryrules",
    "microsoft.insights/activitylogalerts",
    "microsoft.insights/autoscalesettings",
    "microsoft.insights/workbooks",
    "microsoft.insights/webtests",
    "microsoft.insights/datacollectionrules",
    "microsoft.alertsmanagement/smartdetectoralertrules",
    "microsoft.portal/dashboards",
    "microsoft.network/networkwatchers",
    "microsoft.security/automations",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Rule {
    /// Everything in one resource group.
    #[serde(rename_all = "camelCase")]
    Group { subscription_id: String, resource_group: String },
    /// Every resource of one type, in one subscription or (None) all of them.
    #[serde(rename_all = "camelCase")]
    Type {
        #[serde(default)]
        subscription_id: Option<String>,
        resource_type: String,
    },
    /// One resource. Its name and type are kept for the list, so it reads well even when the
    /// resource has gone.
    #[serde(rename_all = "camelCase")]
    Resource {
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        resource_type: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watch {
    /// Check only what's on the list (true), or everything Lamplighter knows plus the list (false).
    #[serde(default)]
    pub only: bool,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

impl Watch {
    pub fn is_empty(&self) -> bool {
        !self.only && self.rules.is_empty()
    }
}

/// Resource group names: letters, digits, and - _ . ( ), up to 90 characters (Azure's own rule).
pub fn valid_group(name: &str) -> bool {
    !name.is_empty() && name.len() <= 90 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.()".contains(c))
}

/// "microsoft.storage/storageaccounts": a provider and at least one type segment.
pub fn valid_type(t: &str) -> bool {
    let mut parts = t.split('/');
    let provider = parts.next().unwrap_or_default();
    t.len() <= 150
        && provider.contains('.')
        && t.matches('/').count() >= 1
        && t.chars().all(|c| c.is_ascii_alphanumeric() || "./".contains(c))
        && t.split('/').all(|p| !p.is_empty())
}

/// A resource id under a subscription: "/subscriptions/<guid>/resourceGroups/<group>/providers/…".
pub fn valid_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('/').collect();
    id.len() <= 600
        && parts.len() >= 9
        && parts[0].is_empty()
        && parts[1].eq_ignore_ascii_case("subscriptions")
        && is_guid(parts[2])
        && parts[3].eq_ignore_ascii_case("resourceGroups")
        && valid_group(parts[4])
        && parts[5].eq_ignore_ascii_case("providers")
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.()".contains(c))
        && parts[1..].iter().all(|p| !p.is_empty())
}

fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(120).collect::<String>().trim().to_string()
}

/// Checks a rule, lower-casing what Azure treats as case-insensitive. None if it isn't valid.
pub fn clean_rule(rule: Rule) -> Option<Rule> {
    match rule {
        Rule::Group { subscription_id, resource_group } => (is_guid(&subscription_id) && valid_group(&resource_group))
            .then(|| Rule::Group { subscription_id: subscription_id.to_lowercase(), resource_group }),
        Rule::Type { subscription_id, resource_type } => {
            let t = resource_type.to_lowercase();
            let sub_ok = subscription_id.as_deref().map_or(true, is_guid);
            (valid_type(&t) && sub_ok).then(|| Rule::Type { subscription_id: subscription_id.map(|s| s.to_lowercase()), resource_type: t })
        }
        Rule::Resource { id, name, resource_type } => {
            let t = resource_type.to_lowercase();
            (valid_id(&id) && (t.is_empty() || valid_type(&t))).then(|| Rule::Resource { id, name: clean_name(&name), resource_type: t })
        }
    }
}

/// Valid rules only, without repeats, at most `MAX_RULES`.
pub fn clean_watch(w: Watch) -> Watch {
    let mut rules: Vec<Rule> = Vec::new();
    for r in w.rules.into_iter().filter_map(clean_rule) {
        if !rules.iter().any(|x| same_rule(x, &r)) {
            rules.push(r);
        }
        if rules.len() >= MAX_RULES {
            break;
        }
    }
    Watch { only: w.only, rules }
}

fn same_rule(a: &Rule, b: &Rule) -> bool {
    match (a, b) {
        (Rule::Group { subscription_id: s1, resource_group: g1 }, Rule::Group { subscription_id: s2, resource_group: g2 }) => {
            s1 == s2 && g1.eq_ignore_ascii_case(g2)
        }
        (Rule::Type { subscription_id: s1, resource_type: t1 }, Rule::Type { subscription_id: s2, resource_type: t2 }) => s1 == s2 && t1 == t2,
        (Rule::Resource { id: i1, .. }, Rule::Resource { id: i2, .. }) => i1.eq_ignore_ascii_case(i2),
        _ => false,
    }
}

/// What a rule is matched against: one Resource Graph row.
pub struct Candidate<'a> {
    pub id: &'a str,
    pub resource_type: &'a str,
    pub resource_group: &'a str,
    pub subscription_id: &'a str,
}

impl Rule {
    pub fn matches(&self, c: &Candidate) -> bool {
        match self {
            Rule::Group { subscription_id, resource_group } => {
                c.subscription_id.eq_ignore_ascii_case(subscription_id) && c.resource_group.eq_ignore_ascii_case(resource_group)
            }
            Rule::Type { subscription_id, resource_type } => {
                // A site's deployment slots come with it.
                let t = c.resource_type.to_lowercase();
                (t == *resource_type || t.strip_suffix("/slots").is_some_and(|parent| parent == resource_type))
                    && subscription_id.as_deref().map_or(true, |s| c.subscription_id.eq_ignore_ascii_case(s))
            }
            Rule::Resource { id, .. } => {
                // So does a site's slot, whose id is the site's plus "/slots/<name>".
                let lower = c.id.to_lowercase();
                let want = id.to_lowercase();
                lower == want || lower.starts_with(&format!("{want}/slots/"))
            }
        }
    }
}

impl Watch {
    /// Whether a resource of a type Lamplighter knows is checked.
    pub fn includes(&self, c: &Candidate) -> bool {
        !self.only || self.rules.iter().any(|r| r.matches(c))
    }

    /// The Resource Graph query for resources of other types the list adds, or None when it adds none.
    /// Every value comes from a checked rule and is quoted with `kql_string`.
    pub fn other_query(&self) -> Option<String> {
        let mut terms = Vec::new();
        for r in &self.rules {
            match r {
                Rule::Group { subscription_id, resource_group } => terms.push(format!(
                    "(subscriptionId =~ {} and resourceGroup =~ {} and not(type in~ ({})))",
                    kql_string(subscription_id),
                    kql_string(resource_group),
                    quoted(QUIET_TYPES)
                )),
                Rule::Type { subscription_id, resource_type } => terms.push(match subscription_id {
                    Some(s) => format!("(type =~ {} and subscriptionId =~ {})", kql_string(resource_type), kql_string(s)),
                    None => format!("(type =~ {})", kql_string(resource_type)),
                }),
                Rule::Resource { id, .. } => terms.push(format!("(id =~ {})", kql_string(id))),
            }
        }
        if terms.is_empty() {
            return None;
        }
        Some(format!(
            "resources\n| where not(type in~ ({}))\n| where {}\n| project id, name, type = tolower(type), kind, location, resourceGroup, subscriptionId, skuName = tostring(sku.name), skuTier = tostring(sku.tier)\n| order by name asc\n| take {}",
            quoted(SUPPORTED_TYPES),
            terms.join(" or "),
            MAX_OTHER + 1
        ))
    }
}

/// A KQL string literal. Unlike Log Search's, it isn't cut short: resource ids can be long.
/// Rules and search text are checked before they get here, so this is a second line of defence.
pub fn kql_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn quoted(list: &[&str]) -> String {
    list.iter().map(|t| kql_string(t)).collect::<Vec<_>>().join(", ")
}

/// Search text for finding resources: 2 to 80 characters of letters, digits, spaces and - _ . ( ) /.
pub fn clean_search(text: &str) -> Option<String> {
    let t = text.trim();
    let ok = (2..=80).contains(&t.chars().count()) && t.chars().all(|c| c.is_alphanumeric() || " -_.()/".contains(c));
    ok.then(|| t.to_string())
}

/// The three Resource Graph queries behind a search: resources, resource groups and types.
/// `text` must have come through `clean_search`; it's quoted with `kql_string` regardless.
pub fn search_queries(text: &str) -> (String, String, String) {
    let q = kql_string(text);
    // Types whose name in words matches ("storage account") as well as their Azure name.
    let named: Vec<&str> = TYPE_NAMES.iter().filter(|(_, label)| label.to_lowercase().contains(&text.to_lowercase())).map(|(t, _)| *t).collect();
    let by_name = if named.is_empty() { String::new() } else { format!(" or type in~ ({})", quoted(&named)) };
    let resources = format!(
        "resources\n| where name contains {q} or resourceGroup contains {q} or type contains {q}{by_name}\n| project id, name, type = tolower(type), resourceGroup, subscriptionId, location\n| order by name asc\n| take 60"
    );
    let groups = format!(
        "resourcecontainers\n| where type =~ 'microsoft.resources/subscriptions/resourcegroups'\n| where name contains {q}\n| project name, subscriptionId, location\n| order by name asc\n| take 30"
    );
    let types = format!(
        "resources\n| where type contains {q}{by_name}\n| summarize n = count() by type = tolower(type), subscriptionId\n| order by n desc\n| take 60"
    );
    (resources, groups, types)
}

/// Common types in words. Anything else is described from its own name ("storageaccounts").
pub const TYPE_NAMES: &[(&str, &str)] = &[
    ("microsoft.web/sites", "App Service"),
    ("microsoft.web/sites/slots", "Deployment slot"),
    ("microsoft.web/serverfarms", "App Service plan"),
    ("microsoft.web/certificates", "App Service certificate"),
    ("microsoft.web/staticsites", "Static Web App"),
    ("microsoft.web/connections", "API connection"),
    ("microsoft.sql/managedinstances", "SQL Managed Instance"),
    ("microsoft.sql/servers", "SQL server"),
    ("microsoft.sql/servers/databases", "SQL database"),
    ("microsoft.sql/servers/elasticpools", "SQL elastic pool"),
    ("microsoft.logic/workflows", "Logic App"),
    ("microsoft.datafactory/factories", "Data Factory"),
    ("microsoft.keyvault/vaults", "Key Vault"),
    ("microsoft.storage/storageaccounts", "Storage account"),
    ("microsoft.documentdb/databaseaccounts", "Cosmos DB account"),
    ("microsoft.dbforpostgresql/flexibleservers", "PostgreSQL flexible server"),
    ("microsoft.dbformysql/flexibleservers", "MySQL flexible server"),
    ("microsoft.cache/redis", "Azure Cache for Redis"),
    ("microsoft.servicebus/namespaces", "Service Bus namespace"),
    ("microsoft.eventhub/namespaces", "Event Hubs namespace"),
    ("microsoft.eventgrid/topics", "Event Grid topic"),
    ("microsoft.eventgrid/systemtopics", "Event Grid system topic"),
    ("microsoft.app/containerapps", "Container App"),
    ("microsoft.app/managedenvironments", "Container Apps environment"),
    ("microsoft.containerregistry/registries", "Container registry"),
    ("microsoft.containerinstance/containergroups", "Container instance"),
    ("microsoft.containerservice/managedclusters", "Kubernetes cluster (AKS)"),
    ("microsoft.compute/virtualmachines", "Virtual machine"),
    ("microsoft.compute/virtualmachinescalesets", "VM scale set"),
    ("microsoft.compute/disks", "Disk"),
    ("microsoft.network/virtualnetworks", "Virtual network"),
    ("microsoft.network/applicationgateways", "Application gateway"),
    ("microsoft.network/frontdoors", "Front Door (classic)"),
    ("microsoft.cdn/profiles", "Front Door or CDN profile"),
    ("microsoft.network/loadbalancers", "Load balancer"),
    ("microsoft.network/publicipaddresses", "Public IP address"),
    ("microsoft.network/privateendpoints", "Private endpoint"),
    ("microsoft.network/networksecuritygroups", "Network security group"),
    ("microsoft.network/dnszones", "DNS zone"),
    ("microsoft.network/privatednszones", "Private DNS zone"),
    ("microsoft.apimanagement/service", "API Management"),
    ("microsoft.insights/components", "Application Insights"),
    ("microsoft.operationalinsights/workspaces", "Log Analytics workspace"),
    ("microsoft.search/searchservices", "AI Search service"),
    ("microsoft.cognitiveservices/accounts", "Azure AI services account"),
    ("microsoft.signalrservice/signalr", "SignalR Service"),
    ("microsoft.automation/automationaccounts", "Automation account"),
    ("microsoft.recoveryservices/vaults", "Recovery Services vault"),
    ("microsoft.managedidentity/userassignedidentities", "Managed identity"),
    ("microsoft.azureactivedirectory/b2cdirectories", "Azure AD B2C directory"),
];

/// "Storage account" for a type Lamplighter knows, or the type's last segment otherwise
/// ("microsoft.foo/widgets" → "widgets").
pub fn type_label(t: &str) -> String {
    let lower = t.to_lowercase();
    match TYPE_NAMES.iter().find(|(k, _)| *k == lower) {
        Some((_, label)) => label.to_string(),
        None => lower.rsplit('/').next().unwrap_or(&lower).to_string(),
    }
}

pub fn supported(t: &str) -> bool {
    SUPPORTED_TYPES.contains(&t.to_lowercase().as_str())
}

/// What a search found: resource groups, types and single resources, each ready to add.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub groups: Vec<FoundGroup>,
    pub types: Vec<FoundType>,
    pub resources: Vec<FoundResource>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundGroup {
    pub subscription_id: String,
    pub subscription_name: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundType {
    pub resource_type: String,
    pub label: String,
    pub subscription_id: String,
    pub subscription_name: String,
    pub count: u64,
    /// Lamplighter has its own checks for it (otherwise: Resource Health only).
    pub supported: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundResource {
    pub id: String,
    pub name: String,
    pub resource_type: String,
    pub type_label: String,
    pub resource_group: String,
    pub subscription_id: String,
    pub subscription_name: String,
    pub supported: bool,
}

/// Searches every subscription in the account by name, resource group and type, with the
/// signed-in person's own access. `text` must have come through `clean_search`.
pub async fn find(arm: &Arm, subscriptions: &[(String, String)], text: &str) -> Result<Found, AzError> {
    let ids: Vec<String> = subscriptions.iter().map(|(id, _)| id.clone()).collect();
    let name_of = |id: &str| {
        subscriptions
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(id))
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| format!("Subscription {}…", id.chars().take(8).collect::<String>()))
    };
    let (resources_q, groups_q, types_q) = search_queries(text);
    let (resources, groups, types) = tokio::join!(arm.graph(&ids, &resources_q), arm.graph(&ids, &groups_q), arm.graph(&ids, &types_q));
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let mut found = Found::default();
    for v in groups? {
        let sub = s(&v, "subscriptionId");
        found.groups.push(FoundGroup { subscription_name: name_of(&sub), subscription_id: sub.to_lowercase(), name: s(&v, "name") });
    }
    for v in types? {
        let (t, sub) = (s(&v, "type"), s(&v, "subscriptionId"));
        if !valid_type(&t) || t.ends_with("/slots") {
            continue;
        }
        found.types.push(FoundType {
            label: type_label(&t),
            supported: supported(&t),
            subscription_name: name_of(&sub),
            subscription_id: sub.to_lowercase(),
            count: v["n"].as_u64().unwrap_or(0),
            resource_type: t,
        });
    }
    for v in resources? {
        let (id, t, sub) = (s(&v, "id"), s(&v, "type"), s(&v, "subscriptionId"));
        if !valid_id(&id) || t.ends_with("/slots") {
            continue;
        }
        found.resources.push(FoundResource {
            name: s(&v, "name"),
            type_label: type_label(&t),
            supported: supported(&t),
            resource_group: s(&v, "resourceGroup"),
            subscription_name: name_of(&sub),
            subscription_id: sub.to_lowercase(),
            resource_type: t,
            id,
        });
    }
    Ok(found)
}

pub struct WatchStore {
    path: PathBuf,
    lists: Mutex<BTreeMap<String, Watch>>,
}

impl WatchStore {
    pub fn load(path: PathBuf) -> Self {
        let saved: BTreeMap<String, Watch> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let lists = saved
            .into_iter()
            .filter(|(tenant, _)| is_guid(tenant))
            .map(|(tenant, w)| (tenant.to_lowercase(), clean_watch(w)))
            .filter(|(_, w)| !w.is_empty())
            .collect();
        Self { path, lists: Mutex::new(lists) }
    }

    pub async fn get(&self, tenant_id: &str) -> Watch {
        self.lists.lock().await.get(&tenant_id.to_lowercase()).cloned().unwrap_or_default()
    }

    /// Saves one account's list, checked and tidied, and returns it as saved.
    pub async fn set(&self, tenant_id: &str, watch: Watch) -> Result<Watch, AppError> {
        if !is_guid(tenant_id) {
            return Err(AppError::new(ErrorKind::InvalidRequest, "set_watch: bad tenant id"));
        }
        let clean = clean_watch(watch);
        let mut lists = self.lists.lock().await;
        if clean.is_empty() {
            lists.remove(&tenant_id.to_lowercase());
        } else {
            lists.insert(tenant_id.to_lowercase(), clean.clone());
        }
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = self.path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&*lists)?)?;
            std::fs::rename(&tmp, &self.path)
        };
        write().map_err(|e| AppError::new(ErrorKind::Storage, format!("saving the watch list: {e}")))?;
        Ok(clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUB: &str = "11111111-0000-0000-0000-000000000001";

    fn site(id: &str) -> Candidate<'_> {
        Candidate { id, resource_type: "microsoft.web/sites", resource_group: "rg-web", subscription_id: SUB }
    }

    #[test]
    fn only_valid_rules_are_kept() {
        assert!(clean_rule(Rule::Group { subscription_id: SUB.into(), resource_group: "rg-web".into() }).is_some());
        assert!(clean_rule(Rule::Group { subscription_id: "nope".into(), resource_group: "rg".into() }).is_none());
        assert!(clean_rule(Rule::Group { subscription_id: SUB.into(), resource_group: "rg' or 1==1".into() }).is_none());
        assert!(clean_rule(Rule::Type { subscription_id: None, resource_type: "Microsoft.Storage/storageAccounts".into() }).is_some());
        assert!(clean_rule(Rule::Type { subscription_id: None, resource_type: "storage\" | take 1".into() }).is_none());
        assert!(clean_rule(Rule::Type { subscription_id: None, resource_type: "nodot/thing".into() }).is_none());
        let id = format!("/subscriptions/{SUB}/resourceGroups/rg-web/providers/Microsoft.Storage/storageAccounts/stweb");
        assert!(clean_rule(Rule::Resource { id: id.clone(), name: "stweb".into(), resource_type: "microsoft.storage/storageaccounts".into() }).is_some());
        assert!(clean_rule(Rule::Resource { id: "/subscriptions/x/../etc".into(), name: String::new(), resource_type: String::new() }).is_none());
    }

    #[test]
    fn repeats_are_dropped() {
        let w = clean_watch(Watch {
            only: true,
            rules: vec![
                Rule::Group { subscription_id: SUB.into(), resource_group: "rg-web".into() },
                Rule::Group { subscription_id: SUB.to_uppercase(), resource_group: "RG-WEB".into() },
            ],
        });
        assert_eq!(w.rules.len(), 1);
    }

    #[test]
    fn rules_match_groups_types_resources_and_slots() {
        let id = format!("/subscriptions/{SUB}/resourceGroups/rg-web/providers/Microsoft.Web/sites/app");
        let slot = format!("{id}/slots/staging");
        let slot_row = Candidate { id: &slot, resource_type: "microsoft.web/sites/slots", resource_group: "rg-web", subscription_id: SUB };
        let group = Rule::Group { subscription_id: SUB.into(), resource_group: "RG-Web".into() };
        assert!(group.matches(&site(&id)));
        let one = Rule::Resource { id: id.to_lowercase(), name: "app".into(), resource_type: String::new() };
        assert!(one.matches(&site(&id)));
        assert!(one.matches(&slot_row));
        let ty = Rule::Type { subscription_id: None, resource_type: "microsoft.web/sites".into() };
        assert!(ty.matches(&slot_row));
        let elsewhere = Rule::Type { subscription_id: Some("22222222-0000-0000-0000-000000000002".into()), resource_type: "microsoft.web/sites".into() };
        assert!(!elsewhere.matches(&site(&id)));

        let only = Watch { only: true, rules: vec![group] };
        assert!(only.includes(&site(&id)));
        let other = Candidate { id: "/x", resource_type: "microsoft.web/sites", resource_group: "rg-other", subscription_id: SUB };
        assert!(!only.includes(&other));
        assert!(Watch::default().includes(&other));
    }

    #[test]
    fn other_types_query_is_quoted_and_skips_known_types() {
        let w = clean_watch(Watch {
            only: false,
            rules: vec![
                Rule::Group { subscription_id: SUB.into(), resource_group: "rg-web".into() },
                Rule::Type { subscription_id: None, resource_type: "microsoft.storage/storageaccounts".into() },
            ],
        });
        let q = w.other_query().unwrap();
        assert!(q.contains(r#"resourceGroup =~ "rg-web""#));
        assert!(q.contains(r#"type =~ "microsoft.storage/storageaccounts""#));
        assert!(q.contains(r#"not(type in~ ("microsoft.web/sites""#));
        assert!(q.contains("microsoft.insights/actiongroups"));
        assert!(Watch::default().other_query().is_none());
    }

    #[test]
    fn search_text_is_checked_and_quoted() {
        assert_eq!(clean_search("  storage  ").as_deref(), Some("storage"));
        assert!(clean_search("a").is_none());
        assert!(clean_search("x\" | take 1 //").is_none());
        assert!(clean_search(&"a".repeat(81)).is_none());
        let (resources, groups, types) = search_queries("storage account");
        assert!(resources.contains(r#"name contains "storage account""#));
        // "storage account" in words finds the type by its label too.
        assert!(resources.contains(r#"type in~ ("microsoft.storage/storageaccounts")"#));
        assert!(groups.contains("resourcecontainers"));
        assert!(types.contains("summarize"));
    }

    #[test]
    fn long_ids_are_quoted_whole() {
        let long = format!("/subscriptions/{SUB}/resourceGroups/{}/providers/Microsoft.Web/sites/{}", "g".repeat(90), "s".repeat(60));
        assert_eq!(kql_string(&long).len(), long.len() + 2);
        assert_eq!(kql_string(r#"a"b\c"#), r#""a\"b\\c""#);
    }

    #[test]
    fn type_names_read_well() {
        assert_eq!(type_label("Microsoft.Storage/storageAccounts"), "Storage account");
        assert_eq!(type_label("microsoft.foo/widgets"), "widgets");
        assert!(supported("Microsoft.Web/sites"));
        assert!(!supported("microsoft.storage/storageaccounts"));
    }

    #[test]
    fn saves_per_account() {
        let dir = std::env::temp_dir().join(format!("lamplighter-watch-{}", uuid::Uuid::new_v4()));
        let path = dir.join("watch.json");
        let tenant = "00000000-0000-0000-0000-0000000000a1";
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let store = WatchStore::load(path.clone());
            let w = Watch { only: true, rules: vec![Rule::Group { subscription_id: SUB.into(), resource_group: "rg-web".into() }] };
            store.set(tenant, w.clone()).await.unwrap();
            assert!(store.set("not-a-tenant", w.clone()).await.is_err());
            assert_eq!(WatchStore::load(path.clone()).get(tenant).await, w);
            store.set(tenant, Watch::default()).await.unwrap();
            assert!(WatchStore::load(path.clone()).get(tenant).await.is_empty());
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
