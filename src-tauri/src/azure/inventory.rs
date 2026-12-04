//! One "Check All": list resources with Resource Graph, read Resource Health, then fetch
//! site settings and metrics in parallel, and build a card for each resource.
//! Everything here only reads; nothing changes in Azure.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use futures::{stream, StreamExt};
use serde::Deserialize;
use serde_json::Value;

use super::checks::{self, SiteSettings};
use super::client::{find, Arm, AzError, Series};
use super::secrets::{self, vault_base, VaultScan};
use super::stacks::{runtime_label, site_runtime, StackTable, STACKS_PATH};
use crate::model::*;

const SITE_API: &str = "2023-12-01";
/// How many resources to fetch settings and metrics for at once.
const PARALLEL: usize = 8;

const RESOURCE_QUERY: &str = r#"resources
| where type in~ ('microsoft.web/sites', 'microsoft.web/sites/slots', 'microsoft.web/serverfarms', 'microsoft.web/certificates',
    'microsoft.sql/managedinstances', 'microsoft.logic/workflows', 'microsoft.datafactory/factories',
    'microsoft.keyvault/vaults')
| project id, name, type = tolower(type), kind, location, resourceGroup, subscriptionId,
    skuName = coalesce(tostring(sku.name), tostring(properties.sku)), skuTier = tostring(sku.tier),
    state = tostring(properties.state),
    httpsOnly = tobool(properties.httpsOnly),
    defaultHostName = tostring(properties.defaultHostName),
    sslStates = properties.hostNameSslStates,
    thumbprint = tostring(properties.thumbprint),
    vaultUri = tostring(properties.vaultUri),
    serverFarmId = tostring(properties.serverFarmId),
    numberOfSites = toint(properties.numberOfSites),
    expirationDate = tostring(properties.expirationDate),
    subjectName = tostring(properties.subjectName),
    vCores = toint(properties.vCores),
    storageSizeInGB = toint(properties.storageSizeInGB)
| order by name asc"#;

const HEALTH_QUERY: &str = r#"healthresources
| where type =~ 'microsoft.resourcehealth/availabilitystatuses'
| project id = tolower(id), availabilityState = tostring(properties.availabilityState),
    summary = tostring(properties.summary)"#;

/// Application Insights resources. Only the AppId is read from properties: the
/// instrumentation key and connection string never leave Azure.
const COMPONENT_QUERY: &str = r#"resources
| where type =~ 'microsoft.insights/components'
| project id, name, resourceGroup, subscriptionId, appId = tostring(properties.AppId)
| order by name asc"#;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ComponentRow {
    id: String,
    name: String,
    resource_group: String,
    subscription_id: String,
    app_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Row {
    id: String,
    name: String,
    #[serde(rename = "type")]
    resource_type: String,
    kind: Option<String>,
    location: String,
    resource_group: String,
    subscription_id: String,
    sku_name: Option<String>,
    sku_tier: Option<String>,
    state: Option<String>,
    /// Resource Graph's tobool() comes back as 1/0, not true/false.
    #[serde(deserialize_with = "flexible_bool")]
    https_only: Option<bool>,
    default_host_name: Option<String>,
    /// A site's SSL bindings: [{ name, sslState, thumbprint }]. Read loosely so an odd entry can't drop the row.
    ssl_states: Option<Value>,
    /// A certificate's thumbprint.
    thumbprint: Option<String>,
    /// A Key Vault's address.
    vault_uri: Option<String>,
    server_farm_id: Option<String>,
    number_of_sites: Option<i64>,
    expiration_date: Option<String>,
    subject_name: Option<String>,
    #[serde(rename = "vCores")]
    v_cores: Option<i64>,
    #[serde(rename = "storageSizeInGB")]
    storage_size_gb: Option<i64>,
}

/// Accepts true/false, 1/0 or "true"/"false"; anything else counts as unknown.
fn flexible_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Bool(b) => Some(b),
        Value::Number(n) => n.as_f64().map(|f| f != 0.0),
        Value::String(s) => match s.to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    })
}

/// Resource Graph turns missing values into "" with tostring(); treat those as absent.
fn text(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HealthRow {
    id: String,
    #[serde(default)]
    availability_state: String,
    #[serde(default)]
    summary: String,
}

struct Health {
    state: String,
    summary: String,
}

struct Cert {
    subject: String,
    thumbprint: String,
    expires: DateTime<Utc>,
    row: Row,
}

/// Thumbprint (upper case) → how many of the site's host names are bound with it.
/// Only live bindings count; "Disabled" entries are host names without TLS.
fn bound_thumbprints(ssl_states: Option<&Value>) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for binding in ssl_states.and_then(Value::as_array).into_iter().flatten() {
        let state = binding["sslState"].as_str().unwrap_or_default();
        let thumb = binding["thumbprint"].as_str().unwrap_or_default().trim();
        if !thumb.is_empty() && !state.eq_ignore_ascii_case("Disabled") {
            *out.entry(thumb.to_ascii_uppercase()).or_insert(0) += 1;
        }
    }
    out
}

#[derive(Default)]
struct Extra {
    config: Option<Value>,
    metrics: Option<Vec<Series>>,
}

struct Ctx<'a> {
    now: DateTime<Utc>,
    health: &'a HashMap<String, Health>,
    stacks: &'a StackTable,
    plans: HashMap<String, &'a Row>,
    subscriptions: &'a HashMap<String, String>,
}

/// `vault`, `graph` and `insights` carry Key Vault, Microsoft Graph and Application Insights
/// tokens; any of them can be missing.
pub async fn check(
    arm: &Arm,
    vault: Option<&Arm>,
    graph: Option<&Arm>,
    insights: Option<&Arm>,
    tenant_id: &str,
    subscriptions: &[(String, String)],
) -> Result<Snapshot, AzError> {
    let ids: Vec<String> = subscriptions.iter().map(|(id, _)| id.clone()).collect();
    let sub_names: HashMap<String, String> =
        subscriptions.iter().map(|(id, name)| (id.to_lowercase(), name.clone())).collect();
    let mut notes = Vec::new();

    let mut rows: Vec<Row> = Vec::new();
    let mut unreadable = 0;
    for v in arm.graph(&ids, RESOURCE_QUERY).await? {
        match serde_json::from_value::<Row>(v) {
            Ok(row) => rows.push(row),
            Err(e) => {
                unreadable += 1;
                eprintln!("[lamplighter] couldn't read a Resource Graph row: {e}");
            }
        }
    }
    if unreadable > 0 {
        notes.push(format!("{unreadable} resource(s) couldn’t be read and aren’t shown."));
    }

    let health: HashMap<String, Health> = match arm.graph(&ids, HEALTH_QUERY).await {
        Ok(v) => v
            .into_iter()
            .filter_map(|v| serde_json::from_value::<HealthRow>(v).ok())
            .map(|h| (resource_of_status(&h.id), Health { state: h.availability_state, summary: h.summary }))
            .collect(),
        Err(e) => {
            eprintln!("[lamplighter] Resource Health query failed: {e}");
            notes.push("Resource Health couldn’t be read, so “Down” may be missed.".to_string());
            HashMap::new()
        }
    };

    let stacks = match arm.get(STACKS_PATH).await {
        Ok(v) => StackTable::from_json(&v),
        Err(e) => {
            eprintln!("[lamplighter] web app stacks failed: {e}");
            StackTable::default()
        }
    };
    if stacks.is_empty() {
        notes.push("Runtime support dates couldn’t be read, so end-of-life runtimes aren’t flagged.".to_string());
    }

    // Settings and metrics, a few resources at a time.
    // Built as a plain list first: a lazy iterator chain here trips Rust's Send checks.
    let fetches: Vec<_> = rows.iter().filter(|r| needs_extra(r)).map(|r| fetch_keyed(arm, r)).collect();
    let extras: HashMap<String, Extra> = stream::iter(fetches).buffer_unordered(PARALLEL).collect().await;
    let missing = extras.values().filter(|e| e.config.is_none() && e.metrics.is_none()).count();
    if missing > 0 {
        notes.push(format!("Settings and metrics couldn’t be read for {missing} resource(s)."));
    }

    // Key Vault contents (names and dates only) and owned app registrations.
    let vault_scans: HashMap<String, Result<VaultScan, AzError>> = match vault {
        Some(client) => {
            let scans: Vec<_> = rows
                .iter()
                .filter(|r| r.resource_type == "microsoft.keyvault/vaults")
                .filter_map(|r| Some((r.id.to_lowercase(), vault_base(text(&r.vault_uri)?)?)))
                .map(|(id, base)| scan_keyed(client, id, base))
                .collect();
            let scans: HashMap<String, Result<VaultScan, AzError>> = stream::iter(scans).buffer_unordered(PARALLEL).collect().await;
            let read: Vec<&VaultScan> = scans.values().filter_map(|s| s.as_ref().ok()).collect();
            // Counts only: item names stay out of the log.
            eprintln!(
                "[lamplighter] Key Vaults: {} of {} read, {} items in {} pages",
                read.len(),
                scans.len(),
                read.iter().map(|s| s.all.len()).sum::<usize>(),
                read.iter().map(|s| s.pages).sum::<usize>()
            );
            scans
        }
        None => HashMap::new(),
    };
    let apps = match graph {
        Some(g) => Some(secrets::owned_apps(g).await),
        None => None,
    };
    let log_sources = log_sources(arm, insights, &ids, &mut notes).await;

    let ctx = Ctx {
        now: Utc::now(),
        health: &health,
        stacks: &stacks,
        plans: rows
            .iter()
            .filter(|r| r.resource_type == "microsoft.web/serverfarms")
            .map(|r| (r.id.to_lowercase(), r))
            .collect(),
        subscriptions: &sub_names,
    };

    let certs: Vec<Cert> = rows
        .iter()
        .filter(|r| r.resource_type == "microsoft.web/certificates")
        .filter_map(|r| {
            let expires = DateTime::parse_from_rfc3339(text(&r.expiration_date)?).ok()?.with_timezone(&Utc);
            Some(Cert {
                subject: text(&r.subject_name).unwrap_or(&r.name).to_string(),
                thumbprint: text(&r.thumbprint)?.to_ascii_uppercase(),
                expires,
                row: r.clone(),
            })
        })
        .collect();
    let mut bound_certs = vec![false; certs.len()];

    // Deployment slots, grouped under their site.
    let mut slots: HashMap<String, Vec<Target>> = HashMap::new();
    for r in rows.iter().filter(|r| r.resource_type == "microsoft.web/sites/slots") {
        let t = slot_target(r, &ctx);
        slots.entry(t.site_id.to_lowercase()).or_default().push(t);
    }
    for list in slots.values_mut() {
        list.sort_by(|a, b| a.slot.cmp(&b.slot));
    }

    let mut resources = Vec::new();
    for r in &rows {
        let extra = extras.get(&r.id.to_lowercase());
        let built = match r.resource_type.as_str() {
            "microsoft.web/sites" => {
                // A certificate belongs to a site only if one of the site's SSL bindings uses its thumbprint;
                // older copies left behind after a renewal don't count.
                let bindings = bound_thumbprints(r.ssl_states.as_ref());
                let mut mine: Vec<(&Cert, usize)> = Vec::new();
                for (i, c) in certs.iter().enumerate() {
                    if let Some(&domains) = bindings.get(&c.thumbprint) {
                        bound_certs[i] = true;
                        mine.push((c, domains));
                    }
                }
                let my_slots = slots.get(&r.id.to_lowercase()).map(Vec::as_slice).unwrap_or_default();
                Some(site(r, extra, &mine, my_slots, &ctx))
            }
            "microsoft.web/serverfarms" => Some(plan(r, extra, &ctx)),
            "microsoft.sql/managedinstances" => Some(managed_instance(r, extra, &ctx)),
            "microsoft.logic/workflows" => Some(simple(r, ResourceKind::LogicApp, &ctx)),
            "microsoft.datafactory/factories" => Some(simple(r, ResourceKind::DataFactory, &ctx)),
            "microsoft.keyvault/vaults" => {
                let mut res = simple(r, ResourceKind::KeyVault, &ctx);
                match vault_scans.get(&r.id.to_lowercase()) {
                    Some(scan) => secrets::apply_vault(&mut res, scan, ctx.now),
                    None => {
                        res.note = Some(if vault.is_none() {
                            "Lamplighter couldn’t get a Key Vault sign-in from the Azure CLI, so expiry dates weren’t read.".to_string()
                        } else {
                            "This vault’s address wasn’t recognised, so its expiry dates weren’t read.".to_string()
                        });
                    }
                }
                Some(res)
            }
            _ => None,
        };
        resources.extend(built);
    }
    // Each plan lists its apps and their slots, so any of them can be restarted from the plan.
    let site_plan: HashMap<String, String> = rows
        .iter()
        .filter(|r| r.resource_type == "microsoft.web/sites")
        .filter_map(|r| Some((r.id.to_lowercase(), text(&r.server_farm_id)?.to_lowercase())))
        .collect();
    let mut plan_targets: HashMap<String, Vec<Target>> = HashMap::new();
    for res in &resources {
        if let Some(plan_id) = site_plan.get(&res.id.to_lowercase()) {
            let list = plan_targets.entry(plan_id.clone()).or_default();
            list.push(Target {
                id: res.id.clone(),
                site_id: res.id.clone(),
                site_name: res.name.clone(),
                slot: None,
                level: res.level,
                status_text: res.status_text.clone(),
                address: res.address.clone(),
                actions: res.actions.clone(),
            });
            list.extend(res.targets.iter().cloned());
        }
    }
    for res in resources.iter_mut().filter(|r| r.kind == ResourceKind::AppServicePlan) {
        if let Some(targets) = plan_targets.remove(&res.id.to_lowercase()) {
            res.targets = targets;
        }
    }

    // Each app links to the Application Insights resource whose telemetry carries its name.
    for res in resources.iter_mut().filter(|r| r.id.to_lowercase().contains("/providers/microsoft.web/sites/")) {
        let by_role = log_sources
            .iter()
            .filter(|s| s.readable)
            .find_map(|s| super::logs::role_for_site(&s.roles, &res.name).map(|role| LogLink { source_id: s.id.clone(), role: role.to_string() }));
        let by_name = || {
            log_sources
                .iter()
                .find(|s| s.readable && s.name.eq_ignore_ascii_case(&res.name))
                .map(|s| LogLink { source_id: s.id.clone(), role: res.name.clone() })
        };
        res.logs = by_role.or_else(by_name);
    }

    // Certificates no app uses get a quiet card of their own, as a clean-up list.
    for (cert, bound) in certs.iter().zip(&bound_certs) {
        if !bound {
            resources.push(lone_certificate(cert, &ctx));
        }
    }
    match apps {
        Some(Ok(apps)) => resources.extend(apps.iter().map(|a| secrets::app_resource(a, ctx.now))),
        Some(Err(e)) => {
            eprintln!("[lamplighter] app registrations couldn't be read: {e}");
            notes.push("App registrations couldn’t be read from Microsoft Graph, so their secrets weren’t checked.".to_string());
        }
        None => notes.push("No Microsoft Graph sign-in from the Azure CLI, so app registration secrets weren’t checked.".to_string()),
    }

    Ok(Snapshot {
        tenant_id: tenant_id.to_string(),
        checked_at: ctx.now.to_rfc3339(),
        subscription_count: subscriptions.len(),
        resources,
        log_sources,
        notes,
    })
}

/// Application Insights resources, each with the app names its telemetry reports.
async fn log_sources(arm: &Arm, insights: Option<&Arm>, subscriptions: &[String], notes: &mut Vec<String>) -> Vec<LogSource> {
    let rows: Vec<ComponentRow> = match arm.graph(subscriptions, COMPONENT_QUERY).await {
        Ok(v) => v.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        Err(e) => {
            eprintln!("[lamplighter] Application Insights resources couldn't be listed: {e}");
            notes.push("Application Insights resources couldn’t be listed, so log search isn’t available.".to_string());
            return Vec::new();
        }
    };
    let mut sources: Vec<LogSource> = rows
        .into_iter()
        .filter_map(|r| {
            let app_id = r.app_id.filter(|a| secrets::is_guid(a))?;
            Some(LogSource {
                id: r.id,
                name: r.name,
                resource_group: r.resource_group,
                subscription_id: r.subscription_id,
                roles: Vec::new(),
                readable: false,
                note: None,
                app_id,
            })
        })
        .collect();
    let Some(client) = insights else {
        if !sources.is_empty() {
            notes.push("No Application Insights sign-in from the Azure CLI, so log search isn’t available.".to_string());
        }
        return sources;
    };
    let lookups: Vec<_> = sources.iter().enumerate().map(|(i, s)| roles_keyed(client, i, s.app_id.clone())).collect();
    let found: Vec<(usize, Result<Vec<String>, AzError>)> = stream::iter(lookups).buffer_unordered(PARALLEL).collect().await;
    for (i, result) in found {
        match result {
            Ok(roles) => {
                sources[i].roles = roles;
                sources[i].readable = true;
            }
            Err(e) => {
                eprintln!("[lamplighter] Application Insights {} isn't readable: {e}", sources[i].name);
                sources[i].note = Some(unreadable_reason(&e).to_string());
            }
        }
    }
    sources
}

/// A few words for the resource picker. Private Link refusals are a network limit, not a permission one.
fn unreadable_reason(e: &AzError) -> &'static str {
    match e {
        AzError::Status { code, .. } if code.contains("PrivateLink") => "private network only",
        AzError::Status { status: 401 | 403, .. } => "no access",
        _ => "couldn’t be reached",
    }
}

async fn roles_keyed(client: &Arm, i: usize, app_id: String) -> (usize, Result<Vec<String>, AzError>) {
    (i, super::logs::roles(client, &app_id).await)
}

fn needs_extra(r: &Row) -> bool {
    matches!(r.resource_type.as_str(), "microsoft.web/sites" | "microsoft.web/serverfarms" | "microsoft.sql/managedinstances")
}

async fn scan_keyed(client: &Arm, id: String, base: String) -> (String, Result<VaultScan, AzError>) {
    let scan = secrets::scan_vault(client, &base).await;
    (id, scan)
}

async fn fetch_keyed(arm: &Arm, r: &Row) -> (String, Extra) {
    (r.id.to_lowercase(), fetch_extra(arm, r).await)
}

async fn fetch_extra(arm: &Arm, r: &Row) -> Extra {
    let log = |what: &str, e: &AzError| eprintln!("[lamplighter] {what} for {}: {e}", r.name);
    match r.resource_type.as_str() {
        "microsoft.web/sites" => {
            let config = arm.get(&format!("{}/config/web?api-version={SITE_API}", r.id)).await;
            if let Err(e) = &config { log("settings", e) }
            // Flex Consumption function apps don't publish HTTP metrics at all.
            let metrics = if text(&r.sku_name).is_some_and(|s| s.eq_ignore_ascii_case("FlexConsumption")) {
                None
            } else {
                metrics_each(arm, r, &["Requests", "Http5xx", "HttpResponseTime"], "Total,Average", "PT1H", 24).await
            };
            Extra { config: config.ok(), metrics }
        }
        "microsoft.web/serverfarms" => Extra {
            config: None,
            metrics: metrics_each(arm, r, &["CpuPercentage", "MemoryPercentage"], "Average", "PT5M", 1).await,
        },
        "microsoft.sql/managedinstances" => Extra {
            config: None,
            metrics: metrics_each(arm, r, &["avg_cpu_percent", "storage_space_used_mb", "reserved_storage_mb"], "Average", "PT15M", 2).await,
        },
        _ => Extra::default(),
    }
}

/// One request per metric: a resource that lacks one metric (Logic App Standard sites, some
/// plan types) answers 400 for the whole request otherwise. None only when every metric failed.
async fn metrics_each(arm: &Arm, r: &Row, names: &[&str], aggregation: &str, interval: &str, hours: i64) -> Option<Vec<Series>> {
    let mut out = Vec::new();
    let mut failed = 0;
    for name in names {
        match arm.metrics(&r.id, &[name], aggregation, interval, hours).await {
            Ok(mut series) => out.append(&mut series),
            Err(e) => {
                failed += 1;
                eprintln!("[lamplighter] metric {name} for {}: {e}", r.name);
            }
        }
    }
    (failed < names.len()).then_some(out)
}

/// ".../providers/Microsoft.ResourceHealth/availabilityStatuses/current" → the resource's id.
fn resource_of_status(status_id: &str) -> String {
    let id = status_id.to_lowercase();
    match id.find("/providers/microsoft.resourcehealth/") {
        Some(i) => id[..i].to_string(),
        None => id,
    }
}

/// "canadacentral" → "Canada Central".
fn region(location: &str) -> String {
    const WORDS: [&str; 14] =
        ["canada", "central", "east", "west", "north", "south", "us", "europe", "uk", "asia", "pacific", "australia", "france", "germany"];
    let mut rest = location.to_lowercase();
    let mut parts = Vec::new();
    'outer: while !rest.is_empty() {
        for w in WORDS {
            if let Some(r) = rest.strip_prefix(w) {
                parts.push(if w == "us" || w == "uk" { w.to_uppercase() } else { capitalise(w) });
                rest = r.to_string();
                continue 'outer;
            }
        }
        parts.push(rest.clone());
        break;
    }
    parts.join(" ")
}

fn capitalise(w: &str) -> String {
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn last_segment(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

fn base_facts(r: &Row, ctx: &Ctx) -> Vec<Fact> {
    let mut facts = vec![
        Fact { label: "Region".into(), value: region(&r.location) },
        Fact { label: "Resource group".into(), value: r.resource_group.clone() },
    ];
    if let Some(name) = ctx.subscriptions.get(&r.subscription_id.to_lowercase()) {
        facts.push(Fact { label: "Subscription".into(), value: name.clone() });
    }
    facts
}

fn health_issue(r: &Row, ctx: &Ctx) -> (Option<Issue>, Option<&'static str>) {
    match ctx.health.get(&r.id.to_lowercase()) {
        Some(h) => (checks::availability(&h.state, &h.summary), (h.state == "Available").then_some("Available")),
        None => (None, None),
    }
}

fn finish(r: &Row, kind: ResourceKind, subtitle: String, mut issues: Vec<Issue>, known: bool, all_good: &str) -> Resource {
    checks::rank(&mut issues);
    let level = if issues.is_empty() && !known { Level::Unknown } else { checks::overall(&issues) };
    let status_text = if level == Level::Unknown { "Not checked yet".to_string() } else { checks::status_text(&issues, all_good) };
    Resource {
        id: r.id.clone(),
        name: r.name.clone(),
        kind,
        type_label: kind.label(),
        subtitle,
        address: None,
        subscription_id: r.subscription_id.clone(),
        resource_group: r.resource_group.clone(),
        location: r.location.clone(),
        level,
        status_text,
        issues,
        passed: Vec::new(),
        stats: Vec::new(),
        rings: Vec::new(),
        facts: Vec::new(),
        hourly: Vec::new(),
        links: vec![Link::Portal],
        actions: Vec::new(),
        targets: Vec::new(),
        expiries: Vec::new(),
        expiry_summary: None,
        note: None,
        logs: None,
        vault_items: None,
    }
}

/// A deployment slot as a row in its site's (and plan's) detail panel.
fn slot_target(r: &Row, ctx: &Ctx) -> Target {
    let parts: Vec<&str> = r.id.split('/').collect();
    let site_id = parts[..parts.len().min(9)].join("/");
    let site_name = parts.get(8).copied().unwrap_or_default().to_string();
    let slot = parts.last().copied().unwrap_or_default().to_string();
    let state = text(&r.state);
    let (level, status_text) = match ctx.health.get(&r.id.to_lowercase()).map(|h| h.state.as_str()) {
        Some("Unavailable") => (Level::Error, "Down".to_string()),
        Some("Degraded") => (Level::Warning, "Degraded".to_string()),
        // A stopped slot is usually an idle staging slot, not a problem.
        _ => match state {
            Some("Stopped") => (Level::Unknown, "Stopped".to_string()),
            Some(s) => (Level::Ok, s.to_string()),
            None => (Level::Unknown, "State unknown".to_string()),
        },
    };
    Target {
        id: r.id.clone(),
        site_id,
        site_name,
        slot: Some(slot),
        level,
        status_text,
        address: text(&r.default_host_name).map(String::from),
        actions: super::actions::available(state),
    }
}

fn site(r: &Row, extra: Option<&Extra>, certs: &[(&Cert, usize)], slots: &[Target], ctx: &Ctx) -> Resource {
    let kind_text = r.kind.as_deref().unwrap_or_default().to_lowercase();
    let kind = if kind_text.contains("workflowapp") {
        ResourceKind::LogicApp
    } else if kind_text.contains("functionapp") {
        ResourceKind::FunctionApp
    } else {
        ResourceKind::AppService
    };
    let cfg = extra.and_then(|e| e.config.as_ref()).map(|c| &c["properties"]);
    let metrics = extra.and_then(|e| e.metrics.as_deref());

    let mut issues = Vec::new();
    let (down, _) = health_issue(r, ctx);
    issues.extend(down);
    if text(&r.state) == Some("Stopped") {
        issues.push(checks::issue(
            IssueKind::Stopped,
            Level::Warning,
            "Stopped",
            "The app is stopped in Azure. Start it if it should be serving.",
        ));
    }
    for (c, domains) in certs {
        issues.extend(checks::certificate(&c.subject, *domains, c.expires, ctx.now));
    }

    let runtime = cfg.and_then(|c| site_runtime(c["linuxFxVersion"].as_str(), c["netFrameworkVersion"].as_str()));
    let runtime_text = runtime.as_deref().map(runtime_label);
    if let (Some(rt), Some(label)) = (&runtime, &runtime_text) {
        issues.extend(checks::runtime(label, ctx.stacks.end_of_life(rt), ctx.now.date_naive()));
    }

    let (setting_issues, mut passed) = checks::settings(&SiteSettings {
        https_only: r.https_only,
        ftps_state: cfg.and_then(|c| c["ftpsState"].as_str()).map(String::from),
        min_tls: cfg.and_then(|c| c["minTlsVersion"].as_str()).map(String::from),
        remote_debugging: cfg.and_then(|c| c["remoteDebuggingEnabled"].as_bool()),
    });
    issues.extend(setting_issues);
    if runtime.is_some() && !issues.iter().any(|i| i.kind == IssueKind::UnsupportedRuntime) && !ctx.stacks.is_empty() {
        passed.push("Supported runtime".to_string());
    }
    if cfg.and_then(|c| c["healthCheckPath"].as_str()).is_some_and(|p| !p.is_empty()) {
        passed.push("Health check path".to_string());
    }

    let errors = metrics.and_then(|m| find(m, "Http5xx")).and_then(Series::sum_total);
    let response = metrics.and_then(|m| find(m, "HttpResponseTime")).and_then(Series::mean_average);
    issues.extend(errors.and_then(checks::error_spike));

    let mut subtitle = kind.label().to_string();
    if let Some(label) = &runtime_text {
        subtitle = format!("{subtitle} · {label}");
    }
    let known = cfg.is_some() || metrics.is_some() || ctx.health.contains_key(&r.id.to_lowercase());
    let stopped = text(&r.state) == Some("Stopped");
    let mut res = finish(r, kind, subtitle, issues, known, if stopped { "Stopped" } else { "All good" });

    res.address = text(&r.default_host_name).map(String::from);
    res.passed = passed;
    res.stats = vec![
        Stat {
            label: "5xx · 24 h".into(),
            value: errors.map(checks::count).unwrap_or_else(|| "—".into()),
            level: if errors.is_some_and(|e| e >= 100.0) { Level::Warning } else { Level::Ok },
        },
        Stat {
            label: "Response".into(),
            value: response.map(|s| format!("{:.0} ms", s * 1000.0)).unwrap_or_else(|| "—".into()),
            level: Level::Ok,
        },
    ];
    if let Some(m) = metrics {
        let requests = find(m, "Requests").map(|s| s.points.as_slice()).unwrap_or_default();
        let fives = find(m, "Http5xx").map(|s| s.points.as_slice()).unwrap_or_default();
        res.hourly = requests
            .iter()
            .enumerate()
            .map(|(i, p)| HourPoint {
                requests: p.total.unwrap_or(0.0),
                errors: fives.get(i).and_then(|f| f.total).unwrap_or(0.0),
            })
            .collect();
    }
    let mut facts = Vec::new();
    if let Some(plan_id) = text(&r.server_farm_id) {
        let plan = ctx.plans.get(&plan_id.to_lowercase());
        let sku = plan.and_then(|p| text(&p.sku_name)).map(|s| format!(" · {s}")).unwrap_or_default();
        facts.push(Fact { label: "Plan".into(), value: format!("{}{sku}", last_segment(plan_id)) });
    }
    facts.extend(base_facts(r, ctx));
    res.facts = facts;
    res.links = if res.address.is_some() { vec![Link::Site, Link::LogStream, Link::Portal] } else { vec![Link::LogStream, Link::Portal] };
    res.actions = super::actions::available(text(&r.state));
    if !slots.is_empty() {
        let names: Vec<&str> = slots.iter().filter_map(|s| s.slot.as_deref()).collect();
        res.facts.push(Fact { label: "Deployment slots".into(), value: names.join(", ") });
        res.targets = slots.to_vec();
    }
    res
}

fn plan(r: &Row, extra: Option<&Extra>, ctx: &Ctx) -> Resource {
    let metrics = extra.and_then(|e| e.metrics.as_deref());
    let sku = text(&r.sku_name).unwrap_or("—");
    let apps = r.number_of_sites;
    let cpu = metrics.and_then(|m| find(m, "CpuPercentage")).and_then(Series::last_average);
    let memory = metrics.and_then(|m| find(m, "MemoryPercentage")).and_then(Series::last_average);
    let apps_text = match apps {
        Some(1) => "1 app".to_string(),
        Some(n) => format!("{n} apps"),
        None => "apps unknown".to_string(),
    };

    let mut issues = Vec::new();
    issues.extend(health_issue(r, ctx).0);
    issues.extend(memory.and_then(|m| {
        checks::usage(IssueKind::Memory, format!("Memory {m:.0}% across {apps_text}"), m, "Apps on this plan may slow down or restart. Scale up, or move an app to another plan.")
    }));
    issues.extend(cpu.and_then(|c| {
        checks::usage(IssueKind::Cpu, format!("CPU {c:.0}% across {apps_text}"), c, "Sustained high CPU slows every app on the plan. Scale up or out.")
    }));
    issues.extend(checks::empty_plan(sku, text(&r.sku_tier).unwrap_or_default(), apps));

    let known = metrics.is_some() || ctx.health.contains_key(&r.id.to_lowercase());
    let mut res = finish(
        r,
        ResourceKind::AppServicePlan,
        format!("App Service Plan · {sku} · {apps_text}"),
        issues,
        known,
        &format!("All good · {apps_text}"),
    );
    res.rings = [("CPU", cpu, "average, last 5 min".to_string()), ("Memory", memory, "average, last 5 min".to_string())]
        .into_iter()
        .filter_map(|(label, v, detail)| v.map(|v| ring(label, v, detail)))
        .collect();
    res.facts = vec![Fact { label: "Pricing tier".into(), value: sku.to_string() }];
    res.facts.extend(base_facts(r, ctx));
    res.links = vec![Link::Metrics, Link::Portal];
    res
}

fn managed_instance(r: &Row, extra: Option<&Extra>, ctx: &Ctx) -> Resource {
    let metrics = extra.and_then(|e| e.metrics.as_deref());
    let cpu = metrics.and_then(|m| find(m, "avg_cpu_percent")).and_then(Series::last_average);
    let used_mb = metrics.and_then(|m| find(m, "storage_space_used_mb")).and_then(Series::last_average);
    let reserved_mb = metrics
        .and_then(|m| find(m, "reserved_storage_mb"))
        .and_then(Series::last_average)
        .or(r.storage_size_gb.map(|g| g as f64 * 1024.0))
        .filter(|v| *v > 0.0);
    let storage = used_mb.zip(reserved_mb).map(|(u, t)| (u / t * 100.0, u, t));
    let gb = |mb: f64| if mb >= 1024.0 * 1024.0 { format!("{:.1} TB", mb / 1024.0 / 1024.0) } else { format!("{:.0} GB", mb / 1024.0) };

    let mut issues = Vec::new();
    issues.extend(health_issue(r, ctx).0);
    if let Some((pct, _, total)) = storage {
        issues.extend(checks::usage(
            IssueKind::Storage,
            format!("Storage {pct:.0}% of {}", gb(total)),
            pct,
            "Writes fail once it’s full. Raise the reserved storage or clean up first.",
        ));
    }
    issues.extend(cpu.and_then(|c| checks::usage(IssueKind::Cpu, format!("CPU {c:.0}%"), c, "Sustained high CPU slows every database on the instance.")));

    let vcores = r.v_cores.map(|v| format!(" · {v} vCores")).unwrap_or_default();
    let known = metrics.is_some() || ctx.health.contains_key(&r.id.to_lowercase());
    let all_good = match text(&r.state) {
        Some("Ready") | None => "All good".to_string(),
        Some(s) => s.to_string(),
    };
    let mut res = finish(r, ResourceKind::SqlManagedInstance, format!("SQL Managed Instance{vcores}"), issues, known, &all_good);
    let mut rings = Vec::new();
    if let Some((pct, used, total)) = storage {
        rings.push(ring("Storage", pct, format!("{} of {}", gb(used), gb(total))));
    }
    if let Some(c) = cpu {
        rings.push(ring("CPU", c, "average, last 15 min".to_string()));
    }
    res.rings = rings;
    res.facts = vec![Fact { label: "Tier".into(), value: format!("{}{vcores}", text(&r.sku_tier).unwrap_or("—")) }];
    res.facts.extend(base_facts(r, ctx));
    res.links = vec![Link::Metrics, Link::Portal];
    res
}

/// Logic Apps, Data Factory and Key Vaults: listed, with Resource Health only, for now.
fn simple(r: &Row, kind: ResourceKind, ctx: &Ctx) -> Resource {
    let (down, available) = health_issue(r, ctx);
    let state = text(&r.state);
    let mut subtitle = kind.label().to_string();
    if kind == ResourceKind::LogicApp {
        if let Some(s) = state {
            subtitle = format!("{subtitle} · {s}");
        }
    }
    let known = down.is_some() || available.is_some();
    let all_good = match (kind, state) {
        (ResourceKind::LogicApp, Some("Disabled")) => "Disabled",
        _ => "Available",
    };
    let mut res = finish(r, kind, subtitle, down.into_iter().collect(), known, all_good);
    if res.level == Level::Unknown {
        res.status_text = "No Resource Health data from Azure".to_string();
    }
    res.facts = base_facts(r, ctx);
    res
}

/// A certificate no app is using. Its expiry affects nobody, so it isn't an issue; the card says
/// "not in use" so old copies left behind after renewals are easy to find and delete.
fn lone_certificate(c: &Cert, ctx: &Ctx) -> Resource {
    let date = c.expires.format("%-d %b %Y");
    let status = if c.expires <= ctx.now { format!("Not in use · expired {date}") } else { format!("Not in use · expires {date}") };
    let mut res = finish(&c.row, ResourceKind::Certificate, format!("Certificate · {}", c.subject), Vec::new(), true, &status);
    res.facts = vec![Fact { label: "Expires".into(), value: c.expires.format("%-d %b %Y").to_string() }];
    res.facts.extend(base_facts(&c.row, ctx));
    res
}

fn ring(label: &str, percent: f64, detail: String) -> Ring {
    Ring {
        label: label.to_string(),
        percent: percent.clamp(0.0, 100.0).round() as u8,
        level: checks::usage_level(percent),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_live_ssl_bindings() {
        let states = serde_json::json!([
            { "name": "app.azurewebsites.net", "sslState": "Disabled", "thumbprint": null },
            { "name": "a.example.ca", "sslState": "SniEnabled", "thumbprint": "ab12" },
            { "name": "b.example.ca", "sslState": "SniEnabled", "thumbprint": "AB12" },
            { "name": "c.example.ca", "sslState": "IpBasedEnabled", "thumbprint": "CD34" },
            { "name": "d.example.ca", "sslState": "Disabled", "thumbprint": "EF56" },
            "not an object"
        ]);
        let b = bound_thumbprints(Some(&states));
        assert_eq!(b.get("AB12"), Some(&2));
        assert_eq!(b.get("CD34"), Some(&1));
        assert_eq!(b.get("EF56"), None);
        assert!(bound_thumbprints(None).is_empty());
        assert!(bound_thumbprints(Some(&serde_json::json!("odd"))).is_empty());
    }

    #[test]
    fn maps_health_status_ids_back_to_resources() {
        assert_eq!(
            resource_of_status("/subscriptions/S/resourceGroups/RG/providers/Microsoft.Web/sites/app/providers/Microsoft.ResourceHealth/availabilityStatuses/current"),
            "/subscriptions/s/resourcegroups/rg/providers/microsoft.web/sites/app"
        );
    }

    #[test]
    fn names_regions() {
        assert_eq!(region("canadacentral"), "Canada Central");
        assert_eq!(region("eastus2"), "East US 2");
        assert_eq!(region("uksouth"), "UK South");
    }

    #[test]
    fn reads_resource_graph_rows_with_gaps() {
        let row: Row = serde_json::from_value(serde_json::json!({
            "id": "/subscriptions/s/resourceGroups/rg/providers/Microsoft.Web/sites/app",
            "name": "app", "type": "microsoft.web/sites", "kind": "app,linux",
            "location": "canadacentral", "resourceGroup": "rg", "subscriptionId": "s",
            "skuName": "", "state": "Running", "httpsOnly": true,
            "sslStates": [{ "name": "app.azurewebsites.net", "sslState": "Disabled" }], "thumbprint": "",
            "numberOfSites": null, "vCores": null, "storageSizeInGB": null
        }))
        .unwrap();
        assert_eq!(row.resource_type, "microsoft.web/sites");
        assert_eq!(text(&row.sku_name), None);
        assert_eq!(text(&row.thumbprint), None);
        assert_eq!(row.https_only, Some(true));
        assert!(row.ssl_states.is_some());
    }

    #[test]
    fn reads_https_only_as_resource_graph_actually_sends_it() {
        let parse = |v: serde_json::Value| serde_json::from_value::<Row>(serde_json::json!({ "httpsOnly": v })).unwrap().https_only;
        assert_eq!(parse(serde_json::json!(1)), Some(true));
        assert_eq!(parse(serde_json::json!(0)), Some(false));
        assert_eq!(parse(serde_json::json!("true")), Some(true));
        assert_eq!(parse(serde_json::Value::Null), None);
        let missing: Row = serde_json::from_value(serde_json::json!({ "name": "x" })).unwrap();
        assert_eq!(missing.https_only, None);
    }
}
