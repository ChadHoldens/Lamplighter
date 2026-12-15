//! One "Check All": list resources with Resource Graph, read Resource Health, then fetch
//! site settings and metrics in parallel, and build a card for each resource.
//! Everything here only reads; nothing changes in Azure.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use futures::{stream, StreamExt};
use serde::Deserialize;
use serde_json::Value;

use super::checks::{self, SiteSettings};
use super::client::{find, Arm, AzError, Series};
use super::secrets::{self, vault_base, VaultScan};
use super::stacks::{runtime_label, site_runtime, StackTable, STACKS_PATH};
use crate::limits::{Band, LimitSet};
use crate::model::*;
use crate::watch::{Candidate, Watch, MAX_OTHER};

const SITE_API: &str = "2023-12-01";
/// How many resources to fetch settings and metrics for at once. Each one's own reads (settings
/// and each metric) also run at once, so up to four requests per resource are in flight.
const PARALLEL: usize = 10;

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
    storageSizeInGB = toint(properties.storageSizeInGB),
    appInsightsId = tostring(tags['hidden-link: /app-insights-resource-id'])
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
    /// The Application Insights resource Azure links a site to, from its
    /// `hidden-link: /app-insights-resource-id` tag. No other tag is read: the ones beside it
    /// carry the instrumentation key and connection string.
    app_insights_id: Option<String>,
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
    limits: &'a LimitSet,
}

/// Sign-ins for the parts beyond Resource Manager. Any of them can be missing.
#[derive(Default)]
pub struct Extras {
    pub vault: Option<Arm>,
    pub graph: Option<Arm>,
    pub insights: Option<Arm>,
}

/// What a check sends the window while it runs, so cards appear before every read has finished.
pub enum Progress {
    /// Every resource this check will show, as far as Resource Graph and Resource Health tell.
    /// Those in `pending` get a fuller card once their settings, metrics or vault contents are
    /// read; `apps_later` means app registrations are still being read from Microsoft Graph.
    Listed { resources: Vec<Resource>, pending: Vec<String>, apps_later: bool },
    /// One resource, now read in full.
    Resource(Box<Resource>),
}

/// Everything one check read from Azure. Kept after the check, so changing your limits can
/// re-score every resource straight away, without asking Azure again.
pub struct Raw {
    tenant_id: String,
    checked_at: DateTime<Utc>,
    subscription_count: usize,
    sub_names: HashMap<String, String>,
    /// Every resource of the types Lamplighter knows, watched or not (plans and certificates
    /// are needed by the sites that use them).
    rows: Vec<Row>,
    /// Lower-cased ids of the rows that get a card (all of them unless the watch list says otherwise).
    included: HashSet<String>,
    /// Resources of other types from the watch list.
    other: Vec<Row>,
    other_truncated: bool,
    health: HashMap<String, Health>,
    stacks: StackTable,
    extras: HashMap<String, Extra>,
    vault_scans: HashMap<String, Result<VaultScan, AzError>>,
    vault_signed_in: bool,
    apps: Option<Result<Vec<secrets::AppRegistration>, AzError>>,
    log_sources: Vec<LogSource>,
    notes: Vec<String>,
}

impl Raw {
    pub fn tenant_id(&self) -> &str {
        &self.tenant_id
    }
}

/// Built once Resource Graph has answered: what every card needs to know about the others.
struct Prepared<'a> {
    ctx: Ctx<'a>,
    certs: Vec<Cert>,
    /// Which certificates a site binds (any site, watched or not).
    bound: Vec<bool>,
    /// Deployment slots, grouped under their site's lower-cased id.
    slots: HashMap<String, Vec<Target>>,
}

fn prepare<'a>(
    rows: &'a [Row],
    health: &'a HashMap<String, Health>,
    stacks: &'a StackTable,
    subscriptions: &'a HashMap<String, String>,
    limits: &'a LimitSet,
    now: DateTime<Utc>,
) -> Prepared<'a> {
    let ctx = Ctx {
        now,
        health,
        stacks,
        plans: rows.iter().filter(|r| r.resource_type == "microsoft.web/serverfarms").map(|r| (r.id.to_lowercase(), r)).collect(),
        subscriptions,
        limits,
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
    // A certificate belongs to a site only if one of the site's SSL bindings uses its thumbprint;
    // older copies left behind after a renewal don't count.
    let mut bound = vec![false; certs.len()];
    for r in rows.iter().filter(|r| r.resource_type == "microsoft.web/sites") {
        let bindings = bound_thumbprints(r.ssl_states.as_ref());
        for (i, c) in certs.iter().enumerate() {
            if bindings.contains_key(&c.thumbprint) {
                bound[i] = true;
            }
        }
    }
    let mut slots: HashMap<String, Vec<Target>> = HashMap::new();
    for r in rows.iter().filter(|r| r.resource_type == "microsoft.web/sites/slots") {
        let t = slot_target(r, &ctx);
        slots.entry(t.site_id.to_lowercase()).or_default().push(t);
    }
    for list in slots.values_mut() {
        list.sort_by(|a, b| a.slot.cmp(&b.slot));
    }
    Prepared { ctx, certs, bound, slots }
}

/// Where a Key Vault's contents stand.
enum VaultInfo<'a> {
    /// Still being read: the card says nothing about it yet.
    Pending,
    Read(&'a Result<VaultScan, AzError>),
    NoSignIn,
    BadAddress,
}

/// One card from one Resource Graph row. None for rows that don't get a card of their own
/// (slots and certificates, which show inside the sites that use them).
fn build_row(p: &Prepared, r: &Row, extra: Option<&Extra>, vault: VaultInfo) -> Option<Resource> {
    let ctx = &p.ctx;
    match r.resource_type.as_str() {
        "microsoft.web/sites" => {
            let bindings = bound_thumbprints(r.ssl_states.as_ref());
            let mine: Vec<(&Cert, usize)> = p.certs.iter().filter_map(|c| bindings.get(&c.thumbprint).map(|&d| (c, d))).collect();
            let my_slots = p.slots.get(&r.id.to_lowercase()).map(Vec::as_slice).unwrap_or_default();
            Some(site(r, extra, &mine, my_slots, ctx))
        }
        "microsoft.web/serverfarms" => Some(plan(r, extra, ctx)),
        "microsoft.sql/managedinstances" => Some(managed_instance(r, extra, ctx)),
        "microsoft.logic/workflows" => Some(simple(r, ResourceKind::LogicApp, ctx)),
        "microsoft.datafactory/factories" => Some(simple(r, ResourceKind::DataFactory, ctx)),
        "microsoft.keyvault/vaults" => {
            let mut res = simple(r, ResourceKind::KeyVault, ctx);
            match vault {
                VaultInfo::Pending => res.links = vec![Link::Secrets, Link::Portal, Link::Diagnose],
                VaultInfo::Read(scan) => secrets::apply_vault(&mut res, scan, ctx.now, ctx.limits.defaults.expiry),
                VaultInfo::NoSignIn => {
                    res.note = Some("Lamplighter couldn’t get a Key Vault sign-in from the Azure CLI, so expiry dates weren’t read.".to_string())
                }
                VaultInfo::BadAddress => res.note = Some("This vault’s address wasn’t recognised, so its expiry dates weren’t read.".to_string()),
            }
            Some(res)
        }
        _ => None,
    }
}

fn candidate(r: &Row) -> Candidate<'_> {
    Candidate { id: &r.id, resource_type: &r.resource_type, resource_group: &r.resource_group, subscription_id: &r.subscription_id }
}

fn read_rows(result: Result<Vec<Value>, AzError>, notes: &mut Vec<String>, what: &str) -> Result<Vec<Row>, AzError> {
    let mut rows = Vec::new();
    let mut unreadable = 0;
    for v in result? {
        match serde_json::from_value::<Row>(v) {
            Ok(row) => rows.push(row),
            Err(e) => {
                unreadable += 1;
                eprintln!("[lamplighter] couldn't read a Resource Graph row ({what}): {e}");
            }
        }
    }
    if unreadable > 0 {
        notes.push(format!("{unreadable} resource(s) couldn’t be read and aren’t shown."));
    }
    Ok(rows)
}

/// One "Check All". `extras` resolves to the Key Vault, Graph and Application Insights
/// sign-ins: they're fetched while Resource Graph answers, so neither waits for the other.
/// `emit` gets the card list as soon as Resource Graph has answered, then each resource as
/// its own reads finish. Returns the finished snapshot, and what was read, for re-scoring.
pub async fn check<T, E>(
    arm: &Arm,
    extras: T,
    tenant_id: &str,
    subscriptions: &[(String, String)],
    watch: &Watch,
    limits: &LimitSet,
    emit: E,
) -> Result<(Snapshot, Raw), AzError>
where
    T: std::future::Future<Output = Extras> + Send,
    E: Fn(Progress) + Sync,
{
    let started = std::time::Instant::now();
    let ids: Vec<String> = subscriptions.iter().map(|(id, _)| id.clone()).collect();
    let sub_names: HashMap<String, String> =
        subscriptions.iter().map(|(id, name)| (id.to_lowercase(), name.clone())).collect();
    let mut notes = Vec::new();
    let other_query = watch.other_query();

    // Everything that only needs Resource Manager, at once, while the other sign-ins arrive.
    let (rows, health, stacks, components, other, extras) = tokio::join!(
        arm.graph(&ids, RESOURCE_QUERY),
        arm.graph(&ids, HEALTH_QUERY),
        arm.get(STACKS_PATH),
        arm.graph(&ids, COMPONENT_QUERY),
        async {
            match &other_query {
                Some(q) => Some(arm.graph(&ids, q).await),
                None => None,
            }
        },
        extras,
    );
    let rows = read_rows(rows, &mut notes, "resources")?;
    let health: HashMap<String, Health> = match health {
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
    let stacks = match stacks {
        Ok(v) => StackTable::from_json(&v),
        Err(e) => {
            eprintln!("[lamplighter] web app stacks failed: {e}");
            StackTable::default()
        }
    };
    if stacks.is_empty() {
        notes.push("Runtime support dates couldn’t be read, so end-of-life runtimes aren’t flagged.".to_string());
    }
    let components: Result<Vec<ComponentRow>, AzError> =
        components.map(|v| v.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect());
    let (mut other, other_truncated) = match other {
        Some(result) => match read_rows(result, &mut notes, "watch list") {
            Ok(rows) => (rows, false),
            Err(e) => {
                eprintln!("[lamplighter] watch list query failed: {e}");
                notes.push("Resources of other types on your watch list couldn’t be listed.".to_string());
                (Vec::new(), false)
            }
        },
        None => (Vec::new(), false),
    };
    let other_truncated = other_truncated || other.len() > MAX_OTHER;
    other.truncate(MAX_OTHER);
    let included: HashSet<String> = rows.iter().filter(|r| watch.includes(&candidate(r))).map(|r| r.id.to_lowercase()).collect();
    eprintln!("[lamplighter] listed {} resources ({} shown, {} of other types) in {:.1}s", rows.len(), included.len(), other.len(), started.elapsed().as_secs_f64());

    let now = Utc::now();
    let vault_ok = |r: &Row| text(&r.vault_uri).and_then(vault_base);
    let vault_info_before = |r: &Row| match (extras.vault.is_some(), vault_ok(r)) {
        (false, _) => VaultInfo::NoSignIn,
        (true, None) => VaultInfo::BadAddress,
        (true, Some(_)) => VaultInfo::Pending,
    };
    let shown: Vec<&Row> = rows.iter().filter(|r| included.contains(&r.id.to_lowercase())).collect();

    let (extras_read, vault_scans, apps, (log_sources, log_note)) = {
        let p = prepare(&rows, &health, &stacks, &sub_names, limits, now);

        // The cards as far as Resource Graph tells, straight away.
        let mut listed = Vec::new();
        let mut pending = Vec::new();
        for r in &shown {
            let vault = if r.resource_type == "microsoft.keyvault/vaults" { vault_info_before(r) } else { VaultInfo::Pending };
            if needs_extra(r) || matches!(vault, VaultInfo::Pending) && r.resource_type == "microsoft.keyvault/vaults" {
                pending.push(r.id.clone());
            }
            listed.extend(build_row(&p, r, None, vault));
        }
        for (i, c) in p.certs.iter().enumerate() {
            if !p.bound[i] && included.contains(&c.row.id.to_lowercase()) {
                listed.push(lone_certificate(c, &p.ctx));
            }
        }
        listed.extend(other.iter().map(|r| other_card(r, &p.ctx)));
        emit(Progress::Listed { resources: listed, pending, apps_later: extras.graph.is_some() });

        let by_id: HashMap<String, &Row> = shown.iter().map(|r| (r.id.to_lowercase(), *r)).collect();
        let fetch_extras = async {
            // Built as a plain list first: a lazy iterator chain here trips Rust's Send checks.
            let fetches: Vec<_> = shown.iter().filter(|r| needs_extra(r)).map(|r| fetch_keyed(arm, r)).collect();
            let mut stream = stream::iter(fetches).buffer_unordered(PARALLEL);
            let mut out: HashMap<String, Extra> = HashMap::new();
            while let Some((id, extra)) = stream.next().await {
                if let Some(r) = by_id.get(&id) {
                    emit_one(&emit, build_row(&p, r, Some(&extra), VaultInfo::Pending));
                }
                out.insert(id, extra);
            }
            out
        };
        let scan_vaults = async {
            let Some(client) = extras.vault.as_ref() else { return HashMap::new() };
            let scans: Vec<_> = shown
                .iter()
                .filter(|r| r.resource_type == "microsoft.keyvault/vaults")
                .filter_map(|r| Some((r.id.to_lowercase(), vault_ok(r)?)))
                .map(|(id, base)| scan_keyed(client, id, base))
                .collect();
            let mut stream = stream::iter(scans).buffer_unordered(PARALLEL);
            let mut out: HashMap<String, Result<VaultScan, AzError>> = HashMap::new();
            while let Some((id, scan)) = stream.next().await {
                if let Some(r) = by_id.get(&id) {
                    emit_one(&emit, build_row(&p, r, None, VaultInfo::Read(&scan)));
                }
                out.insert(id, scan);
            }
            let read: Vec<&VaultScan> = out.values().filter_map(|s| s.as_ref().ok()).collect();
            // Counts only: item names stay out of the log.
            eprintln!(
                "[lamplighter] Key Vaults: {} of {} read, {} items in {} pages",
                read.len(),
                out.len(),
                read.iter().map(|s| s.all.len()).sum::<usize>(),
                read.iter().map(|s| s.pages).sum::<usize>()
            );
            out
        };
        let read_apps = async {
            match extras.graph.as_ref() {
                Some(g) => Some(secrets::owned_apps(g).await),
                None => None,
            }
        };
        tokio::join!(fetch_extras, scan_vaults, read_apps, log_sources(extras.insights.as_ref(), components))
    };
    notes.extend(log_note);
    eprintln!("[lamplighter] read settings, metrics and extras in {:.1}s", started.elapsed().as_secs_f64());

    let raw = Raw {
        tenant_id: tenant_id.to_string(),
        checked_at: now,
        subscription_count: subscriptions.len(),
        sub_names,
        rows,
        included,
        other,
        other_truncated,
        health,
        stacks,
        extras: extras_read,
        vault_scans,
        vault_signed_in: extras.vault.is_some(),
        apps,
        log_sources,
        notes,
    };
    Ok((build(&raw, limits), raw))
}

fn emit_one<E: Fn(Progress)>(emit: &E, res: Option<Resource>) {
    if let Some(res) = res {
        emit(Progress::Resource(Box::new(res)));
    }
}

/// Every card from what a check read, scored against `limits`. Pure: no Azure calls.
pub fn build(raw: &Raw, limits: &LimitSet) -> Snapshot {
    let p = prepare(&raw.rows, &raw.health, &raw.stacks, &raw.sub_names, limits, raw.checked_at);
    let ctx = &p.ctx;
    let mut notes = raw.notes.clone();

    let mut resources = Vec::new();
    let mut missing = 0;
    for r in raw.rows.iter().filter(|r| raw.included.contains(&r.id.to_lowercase())) {
        let id = r.id.to_lowercase();
        let extra = raw.extras.get(&id);
        if needs_extra(r) && unread(extra) {
            missing += 1;
        }
        let vault = match raw.vault_scans.get(&id) {
            Some(scan) => VaultInfo::Read(scan),
            None if !raw.vault_signed_in => VaultInfo::NoSignIn,
            None => VaultInfo::BadAddress,
        };
        resources.extend(build_row(&p, r, extra, vault));
    }
    if missing > 0 {
        notes.push(format!("Settings and metrics couldn’t be read for {missing} resource(s)."));
    }

    // Each plan lists its apps and their slots, so any of them can be restarted from the plan.
    let site_plan: HashMap<String, String> = raw
        .rows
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

    // Each app links to the Application Insights resource whose telemetry carries its name, or
    // failing that the one Azure's tag links it to (see logs::link_for_site).
    let linked: HashMap<String, &str> = raw
        .rows
        .iter()
        .filter(|r| r.resource_type == "microsoft.web/sites")
        .filter_map(|r| Some((r.id.to_lowercase(), text(&r.app_insights_id)?)))
        .collect();
    for res in resources.iter_mut().filter(|r| r.id.to_lowercase().contains("/providers/microsoft.web/sites/")) {
        let tag = linked.get(&res.id.to_lowercase()).copied();
        res.logs = super::logs::link_for_site(&raw.log_sources, &res.name, tag);
    }

    // Certificates no app uses get a quiet card of their own, as a clean-up list.
    for (i, c) in p.certs.iter().enumerate() {
        if !p.bound[i] && raw.included.contains(&c.row.id.to_lowercase()) {
            resources.push(lone_certificate(c, ctx));
        }
    }
    resources.extend(raw.other.iter().map(|r| other_card(r, ctx)));
    if raw.other_truncated {
        notes.push(format!("Your watch list adds more than {MAX_OTHER} resources of other types, so only the first {MAX_OTHER} are shown."));
    }
    match &raw.apps {
        Some(Ok(apps)) => resources.extend(apps.iter().map(|a| secrets::app_resource(a, ctx.now, limits.defaults.expiry))),
        Some(Err(e)) => {
            eprintln!("[lamplighter] app registrations couldn't be read: {e}");
            notes.push("App registrations couldn’t be read from Microsoft Graph, so their secrets weren’t checked.".to_string());
        }
        None => notes.push("No Microsoft Graph sign-in from the Azure CLI, so app registration secrets weren’t checked.".to_string()),
    }

    Snapshot {
        tenant_id: raw.tenant_id.clone(),
        checked_at: raw.checked_at.to_rfc3339(),
        subscription_count: raw.subscription_count,
        resources,
        log_sources: raw.log_sources.clone(),
        notes,
    }
}

/// Neither settings nor metrics could be read (or weren't asked for yet).
fn unread(extra: Option<&Extra>) -> bool {
    extra.map_or(true, |e| e.config.is_none() && e.metrics.is_none())
}

/// Application Insights resources, each with the app names its telemetry reports.
async fn log_sources(insights: Option<&Arm>, components: Result<Vec<ComponentRow>, AzError>) -> (Vec<LogSource>, Option<String>) {
    let rows = match components {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("[lamplighter] Application Insights resources couldn't be listed: {e}");
            return (Vec::new(), Some("Application Insights resources couldn’t be listed, so log search isn’t available.".to_string()));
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
        let note = (!sources.is_empty()).then(|| "No Application Insights sign-in from the Azure CLI, so log search isn’t available.".to_string());
        return (sources, note);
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
    (sources, None)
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
            let config_path = format!("{}/config/web?api-version={SITE_API}", r.id);
            // Flex Consumption function apps don't publish HTTP metrics at all.
            let flex = text(&r.sku_name).is_some_and(|s| s.eq_ignore_ascii_case("FlexConsumption"));
            let metrics = async {
                if flex {
                    None
                } else {
                    metrics_each(arm, r, &["Requests", "Http5xx", "HttpResponseTime"], "Total,Average", "PT1H", 24).await
                }
            };
            let (config, metrics) = tokio::join!(arm.get(&config_path), metrics);
            if let Err(e) = &config { log("settings", e) }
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
    // All at once: they don't depend on each other.
    let results = futures::future::join_all(names.iter().map(|name| arm.metrics(&r.id, std::slice::from_ref(name), aggregation, interval, hours))).await;
    let mut out = Vec::new();
    let mut failed = 0;
    for (name, result) in names.iter().zip(results) {
        match result {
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
        type_label: kind.label().to_string(),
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
        // Certificates have no Diagnose and solve problems in the portal.
        links: if kind == ResourceKind::Certificate { vec![Link::Portal] } else { vec![Link::Portal, Link::Diagnose] },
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
    let limits = ctx.limits.for_resource(&r.id);
    for (c, domains) in certs {
        issues.extend(checks::certificate(&c.subject, *domains, c.expires, ctx.now, limits.expiry));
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
    issues.extend(errors.and_then(|e| checks::error_spike(e, limits.errors)));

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
            level: match errors {
                Some(e) if limits.errors.urgent.is_some_and(|u| e >= u) => Level::Error,
                Some(e) if e >= limits.errors.warning => Level::Warning,
                _ => Level::Ok,
            },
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
    res.links = if res.address.is_some() { vec![Link::Site, Link::LogStream, Link::Portal, Link::Diagnose] } else { vec![Link::LogStream, Link::Portal, Link::Diagnose] };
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

    let limits = ctx.limits.for_resource(&r.id);
    let mut issues = Vec::new();
    issues.extend(health_issue(r, ctx).0);
    issues.extend(memory.and_then(|m| {
        checks::usage(
            IssueKind::Memory,
            format!("Memory {m:.0}% across {apps_text}"),
            m,
            "Apps on this plan may slow down or restart. Scale up, or move an app to another plan.",
            limits.memory,
        )
    }));
    issues.extend(cpu.and_then(|c| {
        checks::usage(IssueKind::Cpu, format!("CPU {c:.0}% across {apps_text}"), c, "Sustained high CPU slows every app on the plan. Scale up or out.", limits.cpu)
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
    res.rings = [("CPU", cpu, "average, last 5 min".to_string(), limits.cpu), ("Memory", memory, "average, last 5 min".to_string(), limits.memory)]
        .into_iter()
        .filter_map(|(label, v, detail, band)| v.map(|v| ring(label, v, detail, band)))
        .collect();
    res.facts = vec![Fact { label: "Pricing tier".into(), value: sku.to_string() }];
    res.facts.extend(base_facts(r, ctx));
    res.links = vec![Link::Metrics, Link::Portal, Link::Diagnose];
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

    let limits = ctx.limits.for_resource(&r.id);
    let mut issues = Vec::new();
    issues.extend(health_issue(r, ctx).0);
    if let Some((pct, _, total)) = storage {
        issues.extend(checks::usage(
            IssueKind::Storage,
            format!("Storage {pct:.0}% of {}", gb(total)),
            pct,
            "Writes fail once it’s full. Raise the reserved storage or clean up first.",
            limits.storage,
        ));
    }
    issues.extend(cpu.and_then(|c| checks::usage(IssueKind::Cpu, format!("CPU {c:.0}%"), c, "Sustained high CPU slows every database on the instance.", limits.cpu)));

    let vcores = r.v_cores.map(|v| format!(" · {v} vCores")).unwrap_or_default();
    let known = metrics.is_some() || ctx.health.contains_key(&r.id.to_lowercase());
    let all_good = match text(&r.state) {
        Some("Ready") | None => "All good".to_string(),
        Some(s) => s.to_string(),
    };
    let mut res = finish(r, ResourceKind::SqlManagedInstance, format!("SQL Managed Instance{vcores}"), issues, known, &all_good);
    let mut rings = Vec::new();
    if let Some((pct, used, total)) = storage {
        rings.push(ring("Storage", pct, format!("{} of {}", gb(used), gb(total)), limits.storage));
    }
    if let Some(c) = cpu {
        rings.push(ring("CPU", c, "average, last 15 min".to_string(), limits.cpu));
    }
    res.rings = rings;
    res.facts = vec![Fact { label: "Tier".into(), value: format!("{}{vcores}", text(&r.sku_tier).unwrap_or("—")) }];
    res.facts.extend(base_facts(r, ctx));
    res.links = vec![Link::Metrics, Link::Portal, Link::Diagnose];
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

fn ring(label: &str, percent: f64, detail: String, band: Band) -> Ring {
    Ring {
        label: label.to_string(),
        percent: percent.clamp(0.0, 100.0).round() as u8,
        level: checks::usage_level(percent, band),
        detail,
    }
}

/// A resource of another type, from your watch list: Resource Health, and where it is.
fn other_card(r: &Row, ctx: &Ctx) -> Resource {
    let label = capitalise_first(&crate::watch::type_label(&r.resource_type));
    let (down, available) = health_issue(r, ctx);
    let known = down.is_some() || available.is_some();
    let subtitle = match text(&r.sku_name) {
        Some(sku) => format!("{label} · {sku}"),
        None => label.clone(),
    };
    let mut res = finish(r, ResourceKind::Other, subtitle, down.into_iter().collect(), known, "Available");
    res.type_label = label;
    if res.level == Level::Unknown {
        res.status_text = "No Resource Health data from Azure".to_string();
    }
    res.facts = vec![Fact { label: "Type".into(), value: r.resource_type.clone() }];
    res.facts.extend(base_facts(r, ctx));
    res
}

/// "widgets" → "Widgets"; labels that start with a capital stay as they are.
fn capitalise_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_app_insights_link_tag() {
        // The tags beside it hold the instrumentation key and connection string.
        assert_eq!(RESOURCE_QUERY.matches("tags[").count(), 1);
        assert!(RESOURCE_QUERY.contains("tags['hidden-link: /app-insights-resource-id']"));
        assert!(!RESOURCE_QUERY.contains("instrumentation") && !RESOURCE_QUERY.contains("conn-string") && !RESOURCE_QUERY.contains("project tags"));
        let row: Row = serde_json::from_value(serde_json::json!({ "id": "x", "appInsightsId": " /subscriptions/s/components/a " })).unwrap();
        assert_eq!(text(&row.app_insights_id), Some("/subscriptions/s/components/a"));
    }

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

    const SUB: &str = "11111111-0000-0000-0000-000000000001";

    fn row(name: &str, ty: &str, group: &str) -> Row {
        let path = match ty {
            "microsoft.web/serverfarms" => "Microsoft.Web/serverfarms",
            "microsoft.web/sites" => "Microsoft.Web/sites",
            "microsoft.storage/storageaccounts" => "Microsoft.Storage/storageAccounts",
            _ => "Microsoft.Logic/workflows",
        };
        Row {
            id: format!("/subscriptions/{SUB}/resourceGroups/{group}/providers/{path}/{name}"),
            name: name.into(),
            resource_type: ty.into(),
            location: "canadacentral".into(),
            resource_group: group.into(),
            subscription_id: SUB.into(),
            sku_name: Some("P1v3".into()),
            number_of_sites: Some(2),
            state: Some("Running".into()),
            ..Default::default()
        }
    }

    fn raw(rows: Vec<Row>, other: Vec<Row>, included: &[&Row], cpu: f64) -> Raw {
        let plan = rows.iter().find(|r| r.resource_type == "microsoft.web/serverfarms").map(|r| r.id.to_lowercase());
        let mut extras = HashMap::new();
        if let Some(id) = plan {
            let series = |name: &str, v: f64| Series { name: name.into(), points: vec![crate::azure::client::Point { total: None, average: Some(v) }] };
            extras.insert(id, Extra { config: None, metrics: Some(vec![series("CpuPercentage", cpu), series("MemoryPercentage", 20.0)]) });
        }
        Raw {
            tenant_id: "00000000-0000-0000-0000-0000000000a1".into(),
            checked_at: Utc::now(),
            subscription_count: 1,
            sub_names: HashMap::from([(SUB.to_string(), "Sample".to_string())]),
            included: included.iter().map(|r| r.id.to_lowercase()).collect(),
            rows,
            other,
            other_truncated: false,
            health: HashMap::new(),
            stacks: StackTable::default(),
            extras,
            vault_scans: HashMap::new(),
            vault_signed_in: true,
            apps: Some(Ok(Vec::new())),
            log_sources: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn rescoring_uses_your_limits_without_reading_again() {
        let plan = row("asp", "microsoft.web/serverfarms", "rg");
        let r = raw(vec![plan.clone()], Vec::new(), &[&plan], 60.0);
        let card = |s: &Snapshot| s.resources.iter().find(|x| x.kind == ResourceKind::AppServicePlan).cloned().unwrap();
        // 60% is fine by default…
        let before = card(&build(&r, &LimitSet::default()));
        assert_eq!(before.level, Level::Ok);
        assert_eq!(before.rings[0].level, Level::Ok);
        // …but needs attention once this plan's own limit is 50%.
        let mut limits = LimitSet::default();
        limits.resources.insert(
            plan.id.to_lowercase(),
            crate::limits::Overrides { cpu: Some(Band { warning: 50.0, urgent: 75.0 }), ..Default::default() },
        );
        let after = card(&build(&r, &limits));
        assert_eq!(after.level, Level::Warning);
        assert_eq!(after.issues[0].kind, IssueKind::Cpu);
        assert_eq!(after.rings[0].level, Level::Warning);
        // A lower default does the same for every plan.
        let mut lower = LimitSet::default();
        lower.defaults.cpu = Band { warning: 40.0, urgent: 55.0 };
        assert_eq!(card(&build(&r, &lower)).level, Level::Error);
    }

    #[test]
    fn only_watched_resources_get_cards_and_other_types_get_a_basic_one() {
        let watched = row("asp", "microsoft.web/serverfarms", "rg-watched");
        let elsewhere = row("la-elsewhere", "microsoft.logic/workflows", "rg-other");
        let storage = row("stwatched", "microsoft.storage/storageaccounts", "rg-watched");
        let r = raw(vec![watched.clone(), elsewhere], vec![storage.clone()], &[&watched], 10.0);
        let s = build(&r, &LimitSet::default());
        let names: Vec<&str> = s.resources.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, vec!["asp", "stwatched"]);
        let other = s.resources.iter().find(|x| x.kind == ResourceKind::Other).unwrap();
        assert_eq!(other.type_label, "Storage account");
        assert_eq!(other.subtitle, "Storage account · P1v3");
        assert_eq!(other.status_text, "No Resource Health data from Azure");
        assert_eq!(other.facts[0].value, "microsoft.storage/storageaccounts");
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
