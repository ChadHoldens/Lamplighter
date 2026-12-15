mod alerts;
mod azure;
mod cache;
mod error;
mod limits;
#[cfg(feature = "local")]
mod local;
mod model;
mod nicknames;
mod updates;
mod watch;

use std::collections::BTreeMap;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_opener::OpenerExt;

use azure::actions::KnownSites;
use azure::auth::{Audience, Tenant, TokenCache};
use azure::client::Arm;
use azure::logs::{LogQuery, LogResult};
use error::{AppError, ErrorKind};
use model::{Action, Snapshot};
use cache::Cache;
use limits::LimitStore;
use nicknames::Nicknames;
use watch::WatchStore;

const TRAY_ID: &str = "main";

/// Per tenant, per vault (lower-cased id): (kind, lower-cased name) → item address, from the last check.
/// Opening an item is refused for anything not listed here.
type VaultItemMap = std::collections::HashMap<(String, String), String>;
#[derive(Default)]
struct KnownVaultItems(tokio::sync::Mutex<std::collections::HashMap<String, std::collections::HashMap<String, VaultItemMap>>>);

/// Per tenant: its subscriptions (id, name) and the sites (lower-cased ids) the last check listed,
/// each with its deployment slots (id, slot name). Identity, permission and settings reads are
/// refused for any other site or slot.
type TenantApps = (Vec<(String, String)>, std::collections::HashMap<String, Vec<(String, String)>>);
#[derive(Default)]
struct KnownApps(tokio::sync::Mutex<std::collections::HashMap<String, TenantApps>>);

/// Per tenant: the B2C directories in its subscriptions and what they held, read at most every
/// ten minutes (or on Refresh), since signing in to each one takes a moment.
type Directories = std::sync::Arc<Vec<azure::directory::Directory>>;
type DirectoryCache = std::collections::HashMap<String, (std::time::Instant, Directories)>;
#[derive(Default)]
struct KnownDirectories(tokio::sync::Mutex<DirectoryCache>);

const DIRECTORY_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// Application Insights resources from each tenant's last check: id → (AppId, name).
/// Searches look the AppId up here, so the page can only name a resource the check found.
#[derive(Default)]
struct KnownLogSources(tokio::sync::Mutex<std::collections::HashMap<String, std::collections::HashMap<String, (String, String)>>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: &'static str,
    /// False in a build without the `local` feature: no Local tab, no SSH code.
    local_enabled: bool,
    /// "mica" once Windows 11 has applied Mica to the window; the page only goes translucent then.
    backdrop: Option<&'static str>,
}

/// Which window backdrop is actually on, decided once at startup.
struct Backdrop(Option<&'static str>);

#[tauri::command]
fn app_info(backdrop: State<'_, Backdrop>) -> AppInfo {
    AppInfo { version: env!("CARGO_PKG_VERSION"), local_enabled: cfg!(feature = "local"), backdrop: backdrop.0 }
}

/// Light, dark or follow the system ("system"): the window's own title bar and, on Windows 11,
/// the Mica tint follow the same choice as the page.
#[tauri::command]
fn set_appearance(app: AppHandle, theme: String, backdrop: State<'_, Backdrop>) -> Result<(), AppError> {
    let chosen = match theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        "system" => None,
        _ => return Err(AppError::new(ErrorKind::InvalidRequest, "set_appearance: unknown theme")),
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_theme(chosen);
        #[cfg(target_os = "windows")]
        if backdrop.0.is_some() {
            let _ = window_vibrancy::apply_mica(&window, chosen.map(|t| t == tauri::Theme::Dark));
        }
    }
    let _ = backdrop;
    Ok(())
}

/// Windows 11: Mica behind the (transparent) window. Windows 10 refuses, and the page stays opaque.
#[cfg(target_os = "windows")]
fn apply_backdrop(app: &AppHandle) -> Option<&'static str> {
    let window = app.get_webview_window("main")?;
    match window_vibrancy::apply_mica(&window, None) {
        Ok(()) => Some("mica"),
        Err(e) => {
            eprintln!("[lamplighter] Mica isn't available here: {e}");
            None
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_backdrop(_app: &AppHandle) -> Option<&'static str> {
    None
}

/// `az account list`, kept for a few minutes: running the Azure CLI takes a moment, and every
/// check needs the list to confirm the tenant. Check All asks for a fresh one.
#[derive(Default)]
struct TenantList(tokio::sync::Mutex<Option<(std::time::Instant, Vec<Tenant>)>>);

const TENANT_TTL: std::time::Duration = std::time::Duration::from_secs(600);
/// A list read this recently counts as fresh: the window and a check asking at once share one `az` call.
const TENANT_JUST_READ: std::time::Duration = std::time::Duration::from_secs(5);

impl TenantList {
    /// The list, read again unless it's younger than `max_age`. The lock is held while `az`
    /// runs, so callers that arrive meanwhile wait for that answer instead of starting another.
    async fn get(&self, cache: &Cache, max_age: std::time::Duration) -> Result<Vec<Tenant>, AppError> {
        let mut slot = self.0.lock().await;
        if let Some((at, list)) = &*slot {
            if at.elapsed() < max_age {
                return Ok(list.clone());
            }
        }
        let list = azure::auth::tenants().await?;
        cache.save_tenants(&list);
        *slot = Some((std::time::Instant::now(), list.clone()));
        Ok(list)
    }

    /// Only tenants the CLI lists are accepted, whatever the page sends.
    async fn find(&self, cache: &Cache, tenant_id: &str, fresh: bool) -> Result<Tenant, AppError> {
        self.get(cache, if fresh { TENANT_JUST_READ } else { TENANT_TTL })
            .await?
            .into_iter()
            .find(|t| t.id == tenant_id)
            .ok_or_else(|| AppError::new(ErrorKind::NotSignedIn, "requested tenant isn't in az account list"))
    }
}

/// What each tenant's last check read, so changing a limit re-scores every card without asking Azure again.
#[derive(Default)]
struct LastChecks(tokio::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<azure::inventory::Raw>>>);

/// The tenants and subscriptions this person's `az login` can use.
#[tauri::command]
async fn azure_tenants(list: State<'_, TenantList>, cache: State<'_, Cache>) -> Result<Vec<Tenant>, AppError> {
    list.get(&cache, TENANT_JUST_READ).await
}

/// The accounts from last time, for the moment the window opens. None the first time.
#[tauri::command]
fn cached_tenants(cache: State<'_, Cache>) -> Option<serde_json::Value> {
    cache.tenants()
}

/// One account's last check, for the moment the window opens (Key Vault item names aren't kept).
#[tauri::command]
fn cached_check(tenant_id: String, cache: State<'_, Cache>) -> Option<serde_json::Value> {
    cache.snapshot(&tenant_id)
}

/// What the window is sent while a check runs: the card list first, then each resource as its reads finish.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckProgress<'a> {
    tenant_id: &'a str,
    check_id: u32,
    /// "listed" or "resource".
    stage: &'static str,
    resources: &'a [model::Resource],
    pending: &'a [String],
    apps_later: bool,
}

/// Sites and slots with actions, from any list of cards.
fn actionable(resources: &[model::Resource]) -> Vec<String> {
    resources
        .iter()
        .filter(|r| !r.actions.is_empty())
        .map(|r| r.id.clone())
        .chain(resources.iter().flat_map(|r| r.targets.iter()).filter(|t| !t.actions.is_empty()).map(|t| t.id.clone()))
        .collect()
}

/// Sites (lower-cased ids) and each one's deployment slots (id, slot name), from any list of cards.
fn listed_sites(resources: &[model::Resource]) -> std::collections::HashMap<String, Vec<(String, String)>> {
    resources
        .iter()
        .filter(|r| r.address.is_some())
        .map(|r| (r.id.to_lowercase(), r.targets.iter().filter_map(|t| Some((t.id.clone(), t.slot.clone()?))).collect()))
        .collect()
}

/// What later commands are allowed to act on, from a finished check.
async fn remember(
    tenant_id: &str,
    subscriptions: &[(String, String)],
    s: &Snapshot,
    known: &KnownSites,
    known_logs: &KnownLogSources,
    known_vaults: &KnownVaultItems,
    known_apps: &KnownApps,
) {
    // Remember which sites and slots this check listed: actions are refused for anything else.
    known.replace(tenant_id, actionable(&s.resources)).await;
    let sources = s.log_sources.iter().filter(|l| l.readable).map(|l| (l.id.to_lowercase(), (l.app_id.clone(), l.name.clone()))).collect();
    known_logs.0.lock().await.insert(tenant_id.to_string(), sources);
    let vault_items = s
        .resources
        .iter()
        .filter_map(|r| {
            let items = r.vault_items.as_ref()?;
            let map: VaultItemMap = items.iter().map(|i| ((i.kind.to_string(), i.name.to_lowercase()), i.uri.clone())).collect();
            Some((r.id.to_lowercase(), map))
        })
        .collect();
    known_vaults.0.lock().await.insert(tenant_id.to_string(), vault_items);
    let sites = listed_sites(&s.resources);
    known_apps.0.lock().await.insert(tenant_id.to_string(), (subscriptions.to_vec(), sites));
}

/// Checks every resource in the tenant's subscriptions (or those on its watch list). Read-only.
/// `check_id` comes back with each progress event, so the window can ignore an older check's.
/// `fresh` (Check All) reads `az account list` again rather than using the copy from a few minutes ago.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn azure_check(
    app: AppHandle,
    tenant_id: String,
    check_id: Option<u32>,
    fresh: Option<bool>,
    tokens: State<'_, TokenCache>,
    tenants: State<'_, TenantList>,
    cache: State<'_, Cache>,
    limits: State<'_, LimitStore>,
    watch: State<'_, WatchStore>,
    last: State<'_, LastChecks>,
    known: State<'_, KnownSites>,
    known_logs: State<'_, KnownLogSources>,
    known_vaults: State<'_, KnownVaultItems>,
    known_apps: State<'_, KnownApps>,
) -> Result<Snapshot, AppError> {
    let check_id = check_id.unwrap_or(0);
    let started = std::time::Instant::now();
    if !azure::secrets::is_guid(&tenant_id) {
        return Err(AppError::new(ErrorKind::NotSignedIn, "azure_check: tenant id isn't a GUID"));
    }
    // The account list and the Resource Manager sign-in are two az calls of about a second each:
    // they run at once, and the token is used only if the list confirms the tenant.
    let (tenant, arm_token) = tokio::join!(tenants.find(&cache, &tenant_id, fresh.unwrap_or(false)), tokens.token(&tenant_id, Audience::Arm));
    let tenant = tenant?;
    let arm = Arm::new(arm_token?).map_err(AppError::from_az)?;
    eprintln!("[lamplighter] signed in to Resource Manager in {:.1}s", started.elapsed().as_secs_f64());
    // Key Vault, Graph and Application Insights are extras: without them the rest of the check still runs.
    // They're fetched at once, while Resource Graph answers.
    let extras = async {
        let optional = |t: Result<String, AppError>| t.ok().and_then(|t| Arm::new(t).ok());
        let (vault, graph, insights) = tokio::join!(
            tokens.token(&tenant.id, Audience::KeyVault),
            tokens.token(&tenant.id, Audience::Graph),
            tokens.token(&tenant.id, Audience::AppInsights)
        );
        azure::inventory::Extras { vault: optional(vault), graph: optional(graph), insights: optional(insights) }
    };
    let subscriptions: Vec<(String, String)> = tenant.subscriptions.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
    let watch_list = watch.get(&tenant.id).await;
    let limit_set = limits.all().await;

    // Progress goes through a channel, so passing it on (and remembering which sites can be
    // restarted) can wait on locks without holding up the check.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<azure::inventory::Progress>();
    let checking = azure::inventory::check(&arm, extras, &tenant.id, &subscriptions, &watch_list, &limit_set, move |p| {
        let _ = tx.send(p);
    });
    let relaying = async {
        while let Some(p) = rx.recv().await {
            let (stage, resources, pending, apps_later) = match &p {
                azure::inventory::Progress::Listed { resources, pending, apps_later } => {
                    // Restart and identity reads work from here on, before the slower reads finish.
                    known.replace(&tenant.id, actionable(resources)).await;
                    let sites = listed_sites(resources);
                    known_apps.0.lock().await.insert(tenant.id.clone(), (subscriptions.clone(), sites));
                    ("listed", resources.clone(), pending.as_slice(), *apps_later)
                }
                azure::inventory::Progress::Resource(r) => ("resource", vec![(**r).clone()], &[][..], false),
            };
            let event = CheckProgress { tenant_id: &tenant.id, check_id, stage, resources: &resources, pending, apps_later };
            if let Err(e) = app.emit("azure-progress", &event) {
                eprintln!("[lamplighter] couldn't send check progress: {e}");
            }
        }
    };
    let (result, ()) = tokio::join!(checking, relaying);
    match result {
        Ok((s, raw)) => {
            let attention = s.resources.iter().filter(|r| r.level >= model::Level::Warning).count();
            eprintln!(
                "[lamplighter] checked {} resources in {} subscriptions in {:.1}s: {attention} need attention, {} note(s)",
                s.resources.len(),
                subscriptions.len(),
                started.elapsed().as_secs_f64(),
                s.notes.len()
            );
            for note in &s.notes {
                eprintln!("[lamplighter] note: {note}");
            }
            #[cfg(debug_assertions)]
            debug_counts(&s);
            remember(&tenant.id, &subscriptions, &s, &known, &known_logs, &known_vaults, &known_apps).await;
            last.0.lock().await.insert(tenant.id.clone(), std::sync::Arc::new(raw));
            cache.save_snapshot(&s);
            Ok(s)
        }
        Err(e) => {
            // A rejected token might be stale (signed out, password change): fetch a new one next time.
            tokens.forget(&tenant.id).await;
            Err(AppError::from_az(e))
        }
    }
}

/// Scores the last check again against the current limits, without asking Azure. None when
/// there's no check to re-score yet (the window then runs a full one).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn azure_rescore(
    tenant_id: String,
    tenants: State<'_, TenantList>,
    cache: State<'_, Cache>,
    limits: State<'_, LimitStore>,
    last: State<'_, LastChecks>,
    known: State<'_, KnownSites>,
    known_logs: State<'_, KnownLogSources>,
    known_vaults: State<'_, KnownVaultItems>,
    known_apps: State<'_, KnownApps>,
) -> Result<Option<Snapshot>, AppError> {
    let Some(raw) = last.0.lock().await.get(&tenant_id).cloned() else { return Ok(None) };
    let tenant = tenants.find(&cache, raw.tenant_id(), false).await?;
    let subscriptions: Vec<(String, String)> = tenant.subscriptions.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
    let s = azure::inventory::build(&raw, &limits.all().await);
    remember(&tenant.id, &subscriptions, &s, &known, &known_logs, &known_vaults, &known_apps).await;
    cache.save_snapshot(&s);
    Ok(Some(s))
}

/// Debug builds only: counts by level, kind and issue type (no names), to spot false alarms.
#[cfg(debug_assertions)]
fn debug_counts(s: &Snapshot) {
    use std::collections::BTreeMap;
    let mut levels: BTreeMap<String, usize> = BTreeMap::new();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut issues: BTreeMap<String, usize> = BTreeMap::new();
    for r in &s.resources {
        *levels.entry(format!("{:?}", r.level)).or_default() += 1;
        *kinds.entry(format!("{:?}", r.kind)).or_default() += 1;
        for i in &r.issues {
            *issues.entry(format!("{:?}/{:?}", i.kind, i.level)).or_default() += 1;
        }
    }
    let mut runtimes: BTreeMap<String, usize> = BTreeMap::new();
    for r in s.resources.iter().filter(|r| r.address.is_some()) {
        let rt = r.subtitle.split(" · ").nth(1).unwrap_or("no runtime read").to_string();
        let flagged = r.issues.iter().any(|i| i.kind == model::IssueKind::UnsupportedRuntime);
        *runtimes.entry(format!("{rt}{}", if flagged { " (flagged)" } else { "" })).or_default() += 1;
    }
    let slots = s.resources.iter().filter(|r| r.address.is_some()).map(|r| r.targets.len()).sum::<usize>();
    let plan_rows = s.resources.iter().filter(|r| r.kind == model::ResourceKind::AppServicePlan).map(|r| r.targets.len()).sum::<usize>();
    eprintln!("[lamplighter] slots under apps {slots}, rows under plans {plan_rows}");
    let readable = s.log_sources.iter().filter(|l| l.readable).count();
    let linked = s.resources.iter().filter(|r| r.logs.is_some()).count();
    let sites = s.resources.iter().filter(|r| r.address.is_some()).count();
    eprintln!("[lamplighter] log sources {readable} readable of {}, apps linked to logs {linked} of {sites}", s.log_sources.len());
    eprintln!("[lamplighter] runtimes {runtimes:?}");
    eprintln!("[lamplighter] levels {levels:?}");
    eprintln!("[lamplighter] kinds {kinds:?}");
    eprintln!("[lamplighter] issues {issues:?}");
    let vaults = s.resources.iter().filter(|r| r.kind == model::ResourceKind::KeyVault).count();
    let listed: Vec<usize> = s.resources.iter().filter_map(|r| r.vault_items.as_ref().map(|v| v.len())).collect();
    eprintln!("[lamplighter] vault items {} listed in {} of {vaults} vaults", listed.iter().sum::<usize>(), listed.len());
}

/// Your limits: the defaults and each resource's own.
#[tauri::command]
async fn get_limits(limits: State<'_, LimitStore>) -> Result<limits::LimitSet, AppError> {
    Ok(limits.all().await)
}

/// New defaults; None goes back to Lamplighter's own. Returns everything, checked, as saved.
#[tauri::command]
async fn set_limits(defaults: Option<limits::Limits>, limits: State<'_, LimitStore>) -> Result<limits::LimitSet, AppError> {
    limits.set_defaults(defaults).await
}

/// One resource's own limits; None goes back to the defaults.
#[tauri::command]
async fn set_resource_limits(resource_id: String, overrides: Option<limits::Overrides>, limits: State<'_, LimitStore>) -> Result<limits::LimitSet, AppError> {
    limits.set_resource(&resource_id, overrides).await
}

/// One account's watch list.
#[tauri::command]
async fn get_watch(tenant_id: String, watch: State<'_, WatchStore>) -> Result<watch::Watch, AppError> {
    Ok(watch.get(&tenant_id).await)
}

/// Saves one account's watch list, checked; returns it as saved. The window runs a check after.
#[tauri::command]
async fn set_watch(tenant_id: String, list: watch::Watch, watch: State<'_, WatchStore>) -> Result<watch::Watch, AppError> {
    watch.set(&tenant_id, list).await
}

/// Common resource types in words ("microsoft.storage/storageaccounts" → "Storage account"), for the watch list.
#[tauri::command]
fn watch_type_names() -> std::collections::BTreeMap<&'static str, &'static str> {
    watch::TYPE_NAMES.iter().copied().collect()
}

/// Finds resource groups, types and resources to add to the watch list, with the person's own access.
#[tauri::command]
async fn azure_find(
    tenant_id: String,
    text: String,
    tokens: State<'_, TokenCache>,
    tenants: State<'_, TenantList>,
    cache: State<'_, Cache>,
) -> Result<watch::Found, AppError> {
    let Some(text) = watch::clean_search(&text) else {
        return Err(AppError::new(ErrorKind::BadSearch, "azure_find: search text must be 2 to 80 letters, digits, spaces or - _ . ( ) /"));
    };
    let tenant = tenants.find(&cache, &tenant_id, false).await?;
    let arm = Arm::new(tokens.token(&tenant.id, Audience::Arm).await?).map_err(AppError::from_az)?;
    let subscriptions: Vec<(String, String)> = tenant.subscriptions.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
    watch::find(&arm, &subscriptions, &text).await.map_err(AppError::from_az)
}

/// Restarts, stops or starts one site or deployment slot. The window asks first; this side
/// accepts only ids the last check listed, and logs each request and its result locally.
#[tauri::command]
async fn site_action(
    tenant_id: String,
    resource_id: String,
    action: String,
    tokens: State<'_, TokenCache>,
    known: State<'_, KnownSites>,
) -> Result<(), AppError> {
    let action = Action::parse(&action).ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "site_action: unknown action"))?;
    if !azure::actions::is_site_id(&resource_id) || !known.contains(&tenant_id, &resource_id).await {
        return Err(AppError::new(ErrorKind::InvalidRequest, "site_action: not a site or slot from the last check"));
    }
    let arm = Arm::new(tokens.token(&tenant_id, Audience::Arm).await?).map_err(AppError::from_az)?;
    let name = resource_id.split("/sites/").nth(1).unwrap_or(&resource_id);
    eprintln!("[lamplighter] {} requested for {name}", action.verb());
    match azure::actions::run(&arm, &resource_id, action).await {
        Ok(()) => {
            eprintln!("[lamplighter] {} accepted for {name}", action.verb());
            Ok(())
        }
        Err(e) => Err(AppError::from_action(e)),
    }
}

/// Searches one Application Insights resource with the person's own access. The page sends
/// choices, not a query (see azure/logs.rs). Neither the search text nor any log line is
/// written to Lamplighter's log: only the resource name, the row count and the time taken.
#[tauri::command]
async fn search_logs(
    tenant_id: String,
    source_id: String,
    query: LogQuery,
    tokens: State<'_, TokenCache>,
    known_logs: State<'_, KnownLogSources>,
) -> Result<LogResult, AppError> {
    let (app_id, name) = known_logs
        .0
        .lock()
        .await
        .get(&tenant_id)
        .and_then(|m| m.get(&source_id.to_lowercase()).cloned())
        .ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "search_logs: not a readable source from the last check"))?;
    let client = Arm::new(tokens.token(&tenant_id, Audience::AppInsights).await?).map_err(AppError::from_az)?;
    let started = std::time::Instant::now();
    match azure::logs::search(&client, &app_id, &query).await {
        Ok(Ok(result)) => {
            eprintln!("[lamplighter] log search in {name}: {} rows in {} ms", result.rows.len(), started.elapsed().as_millis());
            Ok(result)
        }
        Ok(Err(why)) => Err(AppError::new(ErrorKind::InvalidRequest, format!("search_logs: {why}"))),
        Err(e) => Err(AppError::from_logs(e)),
    }
}

/// The KQL editor's starting point for a set of Log Search choices (see azure::logs::starter).
/// Builds text only: nothing is sent to Azure.
#[tauri::command]
fn kql_starter(query: LogQuery) -> Result<String, AppError> {
    azure::logs::starter(&query).map_err(|why| AppError::new(ErrorKind::InvalidRequest, format!("kql_starter: {why}")))
}

/// Runs a KQL query the person wrote on one Application Insights resource from the last check,
/// with their own access. Read-only (see azure/kql.rs). Neither the query nor anything it finds
/// is written to Lamplighter's log: only the resource name, the row and column counts and the
/// time taken.
#[tauri::command]
async fn run_kql(
    tenant_id: String,
    source_id: String,
    query: String,
    range: String,
    tokens: State<'_, TokenCache>,
    known_logs: State<'_, KnownLogSources>,
) -> Result<azure::kql::KqlResult, AppError> {
    let span = azure::kql::timespan(&range).ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "run_kql: unknown time range"))?;
    let (app_id, name) = known_logs
        .0
        .lock()
        .await
        .get(&tenant_id)
        .and_then(|m| m.get(&source_id.to_lowercase()).cloned())
        .ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "run_kql: not a readable source from the last check"))?;
    let token = tokens.token(&tenant_id, Audience::AppInsights).await?;
    let client = Arm::with_timeout(token, azure::kql::WAIT + std::time::Duration::from_secs(10)).map_err(AppError::from_az)?;
    let started = std::time::Instant::now();
    match azure::kql::run(&client, &app_id, &query, span).await {
        Ok(result) => {
            let outcome = match &result.problem {
                Some(_) if result.rows.is_empty() => "didn’t run".to_string(),
                Some(_) => format!("{} rows (partial), {} columns", result.total, result.columns.len()),
                None => format!("{} rows, {} columns", result.total, result.columns.len()),
            };
            eprintln!("[lamplighter] KQL query in {name}: {outcome} in {} ms", started.elapsed().as_millis());
            Ok(result)
        }
        Err(e) => Err(AppError::from_logs(e)),
    }
}

/// Finds the request(s) a correlation ID belongs to and returns everything they recorded,
/// for the request flow view. With no `source_id`, every readable Application Insights
/// resource from the last check is searched, since people rarely know which one an ID is in.
/// Neither the ID nor anything found is written to the log: only counts and the time taken.
#[tauri::command]
async fn search_correlation(
    tenant_id: String,
    correlation_id: String,
    range: Option<String>,
    source_id: Option<String>,
    tokens: State<'_, TokenCache>,
    known_logs: State<'_, KnownLogSources>,
) -> Result<azure::flow::FlowResult, AppError> {
    if !azure::flow::valid_id(&correlation_id) {
        return Err(AppError::new(ErrorKind::InvalidRequest, "search_correlation: bad correlation id"));
    }
    let sources: Vec<(String, String)> = {
        let known = known_logs.0.lock().await;
        let all = known.get(&tenant_id).cloned().unwrap_or_default();
        match &source_id {
            Some(id) => all.get(&id.to_lowercase()).map(|(app, name)| vec![(name.clone(), app.clone())]).unwrap_or_default(),
            None => all.into_values().map(|(app, name)| (name, app)).collect(),
        }
    };
    if sources.is_empty() {
        return Err(AppError::new(ErrorKind::InvalidRequest, "search_correlation: no readable sources from the last check"));
    }
    let client = Arm::new(tokens.token(&tenant_id, Audience::AppInsights).await?).map_err(AppError::from_az)?;
    let started = std::time::Instant::now();
    match azure::flow::search(&client, sources, &correlation_id, range.as_deref().unwrap_or("7d")).await {
        Ok(Ok(result)) => {
            eprintln!(
                "[lamplighter] correlation search: {} flow(s) across {} resource(s), {} failed, in {} ms",
                result.flows.len(),
                result.searched,
                result.failed,
                started.elapsed().as_millis()
            );
            Ok(result)
        }
        Ok(Err(why)) => Err(AppError::new(ErrorKind::InvalidRequest, format!("search_correlation: {why}"))),
        Err(e) => Err(AppError::from_logs(e)),
    }
}

/// Your own display names, keyed by lower-cased resource id.
#[tauri::command]
async fn get_nicknames(names: State<'_, Nicknames>) -> Result<BTreeMap<String, String>, AppError> {
    Ok(names.all().await)
}

/// Sets a display name; a blank or missing name goes back to the Azure name.
#[tauri::command]
async fn set_nickname(resource_id: String, name: Option<String>, names: State<'_, Nicknames>) -> Result<BTreeMap<String, String>, AppError> {
    names.set(&resource_id, name.as_deref()).await
}

/// Opens a resource in the Azure portal, or a site in the browser. The page names the
/// resource and which view; the URL itself is built here, so the page can't open anything else.
#[tauri::command]
fn open_link(app: AppHandle, tenant_id: String, resource_id: String, link: String, address: Option<String>) -> Result<(), AppError> {
    let url = link_url(&tenant_id, &resource_id, &link, address)?;
    app.opener().open_url(url, None::<&str>).map_err(|e| AppError::new(ErrorKind::Unexpected, e))
}

/// Where a button goes: a page of the Azure portal for the resource, or an app's own site. Every
/// part that comes from the page is checked, so nothing else can be opened.
fn link_url(tenant_id: &str, resource_id: &str, link: &str, address: Option<String>) -> Result<String, AppError> {
    let invalid = |what: &str| AppError::new(ErrorKind::InvalidRequest, what.to_string());
    let arm_id = resource_id.starts_with("/subscriptions/")
        && resource_id.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.()".contains(c));
    let safe_tenant = !tenant_id.is_empty() && tenant_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !safe_tenant || (!arm_id && !["credentials", "apiPermissions", "exposeApi"].contains(&link)) {
        return Err(invalid("open_link: bad resource or tenant id"));
    }
    let url = match link {
        "portal" => format!("https://portal.azure.com/#@{tenant_id}/resource{resource_id}/overview"),
        "logStream" => format!("https://portal.azure.com/#@{tenant_id}/resource{resource_id}/logStream"),
        "metrics" => format!("https://portal.azure.com/#@{tenant_id}/resource{resource_id}/metrics"),
        "secrets" => format!("https://portal.azure.com/#@{tenant_id}/resource{resource_id}/secrets"),
        // "Diagnose and solve problems"
        "diagnose" => format!("https://portal.azure.com/#@{tenant_id}/resource{resource_id}/troubleshoot"),
        "credentials" => {
            let app_id = resource_id.strip_prefix("/applications/").unwrap_or_default();
            let guid = app_id.len() == 36 && app_id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            if !guid {
                return Err(invalid("open_link: bad application id"));
            }
            format!("https://portal.azure.com/#@{tenant_id}/view/Microsoft_AAD_RegisteredApps/ApplicationMenuBlade/~/Credentials/appId/{app_id}")
        }
        "apiPermissions" => {
            let app_id = resource_id.strip_prefix("/applications/").unwrap_or_default();
            let guid = app_id.len() == 36 && app_id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            if !guid {
                return Err(invalid("open_link: bad application id"));
            }
            format!("https://portal.azure.com/#@{tenant_id}/view/Microsoft_AAD_RegisteredApps/ApplicationMenuBlade/~/CallAnAPI/appId/{app_id}")
        }
        "exposeApi" => {
            let app_id = resource_id.strip_prefix("/applications/").unwrap_or_default();
            let guid = app_id.len() == 36 && app_id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            if !guid {
                return Err(invalid("open_link: bad application id"));
            }
            format!("https://portal.azure.com/#@{tenant_id}/view/Microsoft_AAD_RegisteredApps/ApplicationMenuBlade/~/ProtectAnAPI/appId/{app_id}")
        }
        "site" => {
            let host = address.unwrap_or_default();
            let safe_host = !host.is_empty() && host.len() < 254 && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
            if !safe_host {
                return Err(invalid("open_link: bad host name"));
            }
            format!("https://{host}/")
        }
        _ => return Err(invalid("open_link: unknown link")),
    };
    Ok(url)
}

/// The B2C directories in the tenant's subscriptions, and the ones your account belongs to (an
/// invitation is enough, without Reader on the directory's Azure resource), each read with your
/// own sign-in to it.
async fn b2c_directories(
    tenant_id: &str,
    subscriptions: &[(String, String)],
    arm: &Arm,
    tokens: &TokenCache,
    known: &KnownDirectories,
    refresh: bool,
) -> Directories {
    let mut cache = known.0.lock().await;
    if let Some((at, dirs)) = cache.get(tenant_id) {
        if !refresh && at.elapsed() < DIRECTORY_TTL {
            return dirs.clone();
        }
    }
    let started = std::time::Instant::now();
    let ids: Vec<String> = subscriptions.iter().map(|(id, _)| id.clone()).collect();
    let (by_resource, by_membership) = tokio::join!(arm.graph(&ids, azure::directory::DIRECTORY_QUERY), arm.get(azure::directory::TENANTS_PATH));
    let by_resource = by_resource.map(|rows| azure::directory::parse_directories(&rows)).unwrap_or_default();
    let by_membership = by_membership.map(|v| azure::directory::parse_member_tenants(&v)).unwrap_or_default();
    let (from_resources, from_membership) = (by_resource.len(), by_membership.len());
    let refs = azure::directory::merge_directories(by_resource, by_membership, tenant_id);
    let dirs: Vec<_> = futures::future::join_all(refs.into_iter().map(|r| async move {
        let graph = tokens.token(&r.tenant_id, Audience::Graph).await.ok().and_then(|t| Arm::new(t).ok());
        azure::directory::load(r, graph).await
    }))
    .await;
    eprintln!(
        "[lamplighter] B2C directories read in {:.1}s: {} found ({} by their Azure resource, {} you belong to), {} readable, {} app registrations",
        started.elapsed().as_secs_f64(),
        dirs.len(),
        from_resources,
        from_membership,
        dirs.iter().filter(|d| d.problem.is_none()).count(),
        dirs.iter().map(|d| d.apps.len()).sum::<usize>()
    );
    let dirs = std::sync::Arc::new(dirs);
    cache.insert(tenant_id.to_string(), (std::time::Instant::now(), dirs.clone()));
    dirs
}

/// A B2C app registration chosen by hand for an app. Only one the directory listing holds is used.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChosenApp {
    directory_id: String,
    app_id: String,
}

/// One app's sign-in, managed identities, API permissions and Azure roles, and its app
/// registrations in B2C directories. Read when the app is opened, only for sites the last check
/// listed. Only counts go into the log.
#[tauri::command]
async fn app_identity(
    tenant_id: String,
    site_id: String,
    chosen: Option<ChosenApp>,
    refresh: Option<bool>,
    tokens: State<'_, TokenCache>,
    known_apps: State<'_, KnownApps>,
    known_dirs: State<'_, KnownDirectories>,
) -> Result<azure::identity::AppIdentity, AppError> {
    let subscriptions = known_apps
        .0
        .lock()
        .await
        .get(&tenant_id)
        .filter(|(_, sites)| sites.contains_key(&site_id.to_lowercase()))
        .map(|(subs, _)| subs.clone())
        .ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "app_identity: not a site from the last check"))?;
    let arm = Arm::new(tokens.token(&tenant_id, Audience::Arm).await?).map_err(AppError::from_az)?;
    let graph = tokens.token(&tenant_id, Audience::Graph).await.ok().and_then(|t| Arm::new(t).ok());
    let started = std::time::Instant::now();
    let (mut found, dirs) = tokio::join!(
        azure::identity::read(&arm, graph.as_ref(), &site_id, &subscriptions),
        b2c_directories(&tenant_id, &subscriptions, &arm, &tokens, &known_dirs, refresh.unwrap_or(false))
    );
    let chosen = chosen.as_ref().map(|c| (c.directory_id.as_str(), c.app_id.as_str()));
    azure::directory::add_to(&mut found, &dirs, chosen).await;
    eprintln!(
        "[lamplighter] app identity read in {:.1}s: sign-in {}, {} identities, {} Azure roles, {} API permissions, {} sign-in permissions, {} B2C registrations ({} permissions offered, {} grants), {} note(s)",
        started.elapsed().as_secs_f64(),
        match found.sign_in.enabled { Some(true) => "on", Some(false) => "off", None => "unread" },
        found.identities.len(),
        found.azure_roles.len(),
        found.api_permissions.len(),
        found.client_permissions.len(),
        found.directory_apps.len(),
        found.directory_apps.iter().map(|a| a.offers.len()).sum::<usize>(),
        found.directory_apps.iter().flat_map(|a| &a.offers).map(|o| o.granted_to.len()).sum::<usize>(),
        found.notes.len() + found.directory_notes.len()
    );
    Ok(found)
}

/// One app's app settings and connection strings, for production and each deployment slot, by
/// name only: Azure sends the values too, and azure::appsettings drops them before anything comes
/// back here. Only for sites the last check listed, and only the slots it listed for them. Only
/// counts go into the log, never names.
#[tauri::command]
async fn app_settings(
    tenant_id: String,
    site_id: String,
    tokens: State<'_, TokenCache>,
    known_apps: State<'_, KnownApps>,
) -> Result<azure::appsettings::AppSettings, AppError> {
    let slots = known_apps
        .0
        .lock()
        .await
        .get(&tenant_id)
        .and_then(|(_, sites)| sites.get(&site_id.to_lowercase()).cloned())
        .filter(|_| azure::actions::is_site_id(&site_id))
        .ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "app_settings: not a site from the last check"))?;
    let arm = Arm::new(tokens.token(&tenant_id, Audience::Arm).await?).map_err(AppError::from_az)?;
    let started = std::time::Instant::now();
    let found = azure::appsettings::read(&arm, &site_id, &slots).await;
    if found.slots.iter().all(|s| s.forbidden) {
        return Err(AppError::new(ErrorKind::SettingsForbidden, "app_settings: listing settings was refused (HTTP 403)"));
    }
    let count = |pick: fn(&azure::appsettings::SlotSettings) -> Option<&Vec<azure::appsettings::Setting>>| {
        found.slots.iter().filter_map(pick).map(Vec::len).sum::<usize>()
    };
    eprintln!(
        "[lamplighter] app settings read in {:.1}s: {} slot(s), {} settings, {} connection strings, slot settings {}, {} note(s)",
        started.elapsed().as_secs_f64(),
        found.slots.len(),
        count(|s| s.settings.as_ref()),
        count(|s| s.connection_strings.as_ref()),
        if found.sticky_known { "read" } else { "unread" },
        found.slots.iter().filter(|s| s.note.is_some()).count()
    );
    Ok(found)
}

/// Opens one Key Vault secret, key or certificate in the Azure portal. Only items the last check
/// listed are accepted, and the address comes from that list, not from the page.
#[tauri::command]
async fn open_vault_item(
    app: AppHandle,
    tenant_id: String,
    vault_id: String,
    kind: String,
    name: String,
    known_vaults: State<'_, KnownVaultItems>,
) -> Result<(), AppError> {
    let uri = known_vaults
        .0
        .lock()
        .await
        .get(&tenant_id)
        .and_then(|vaults| vaults.get(&vault_id.to_lowercase()))
        .and_then(|items| items.get(&(kind.clone(), name.to_lowercase())))
        .cloned()
        .ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "open_vault_item: not an item from the last check"))?;
    let url = azure::secrets::vault_item_url(&tenant_id, &kind, &uri)
        .ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "open_vault_item: bad item address"))?;
    app.opener().open_url(url, None::<&str>).map_err(|e| AppError::new(ErrorKind::Unexpected, e))
}

/// Shows the number of resources needing attention in the menu bar (macOS) and tray tooltip.
#[tauri::command]
fn set_attention(app: AppHandle, count: u32) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tip = match count {
            0 => "Lamplighter: all good".to_string(),
            1 => "Lamplighter: 1 resource needs attention".to_string(),
            n => format!("Lamplighter: {n} resources need attention"),
        };
        let _ = tray.set_tooltip(Some(tip));
        #[cfg(target_os = "macos")]
        let _ = tray.set_title(if count > 0 { Some(count.to_string()) } else { None });
    }
}

/// Shows one desktop alert about a new issue. The page writes the words and picks the target;
/// the target comes back in an `alert-open` event if the alert is clicked. Neither goes into
/// the log.
#[tauri::command]
async fn show_alert(app: AppHandle, title: String, body: String, target: String) -> Result<alerts::Outcome, AppError> {
    if target.len() > alerts::TARGET_MAX || target.chars().any(char::is_control) {
        return Err(AppError::new(ErrorKind::InvalidRequest, "show_alert: bad target"));
    }
    Ok(alerts::show(&app, &title, &body, &target).await)
}

/// The page has loaded: the target of an alert clicked before then (one that brought
/// Lamplighter up), if any. Later clicks arrive as `alert-open` events.
#[tauri::command]
fn take_alert_target(clicks: State<'_, alerts::Clicks>) -> Option<String> {
    clicks.take()
}

/// Whether there's a newer Lamplighter on GitHub Releases. Settings → About asks when it opens.
#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<updates::UpdateStatus, AppError> {
    updates::check(&app).await
}

/// Downloads, verifies and installs the newer version, then restarts into it. Progress arrives
/// as `update-progress` events. Returns only if there turned out to be nothing to install.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<updates::UpdateStatus, AppError> {
    updates::install(&app).await
}

pub(crate) fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Lamplighter", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "Check Now", true, None::<&str>)?;
    // Windows has no app menu with an About item, so Settings is where the version shows.
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Lamplighter", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &check, &settings, &separator, &quit])?;

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Lamplighter")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "check" => {
                show_main(app);
                let _ = app.emit("check-now", ());
            }
            "settings" => {
                show_main(app);
                let _ = app.emit("open-settings", ());
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// The commands every build has, plus any extra ones (the Local tab's, in a `local` build).
macro_rules! handlers {
    ($($extra:path),*) => {
        tauri::generate_handler![
            app_info,
            set_appearance,
            azure_tenants,
            cached_tenants,
            cached_check,
            azure_check,
            azure_rescore,
            azure_find,
            get_limits,
            set_limits,
            set_resource_limits,
            get_watch,
            set_watch,
            watch_type_names,
            site_action,
            search_logs,
            run_kql,
            kql_starter,
            search_correlation,
            get_nicknames,
            set_nickname,
            open_link,
            open_vault_item,
            app_identity,
            app_settings,
            set_attention,
            show_alert,
            take_alert_target,
            check_for_update,
            install_update
            $(, $extra)*
        ]
    };
}

pub fn run() {
    let builder = tauri::Builder::default();
    // Windows: starting Lamplighter again shows the copy that's running (it has to be the first plugin).
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)));
    let builder = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(alerts::Clicks::default())
        .manage(TokenCache::default())
        .manage(TenantList::default())
        .manage(LastChecks::default())
        .manage(KnownSites::default())
        .manage(KnownLogSources::default())
        .manage(KnownVaultItems::default())
        .manage(KnownApps::default())
        .manage(KnownDirectories::default());

    // SSH servers exist only in a build made with `--features local`.
    #[cfg(feature = "local")]
    let builder = builder
        .manage(local::Running::default())
        .manage(local::WordPressLatest::default())
        .manage(local::WpCliLatest::default())
        .invoke_handler(handlers![
            local::local_info,
            local::local_servers,
            local::local_check,
            local::local_action,
            local::local_connect,
            local::local_activity,
            local::local_open_log,
            local::local_show_logs
        ]);
    #[cfg(not(feature = "local"))]
    let builder = builder.invoke_handler(handlers![]);

    builder
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(Nicknames::load(dir.join("nicknames.json")));
            app.manage(LimitStore::load(dir.join("limits.json")));
            app.manage(WatchStore::load(dir.join("watch.json")));
            app.manage(Cache::new(dir.join("cache")));
            let backdrop = apply_backdrop(app.handle());
            app.manage(Backdrop(backdrop));
            build_tray(app.handle())?;
            alerts::init(app.handle());
            updates::start(app.handle());
            Ok(())
        })
        // Closing the window keeps Lamplighter running in the menu bar / system tray.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("error while starting Lamplighter")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_main(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::link_url;

    const TENANT: &str = "00000000-0000-0000-0000-0000000000a1";
    const SITE: &str = "/subscriptions/s1/resourceGroups/rg-sample/providers/Microsoft.Web/sites/tuition-api";

    #[test]
    fn diagnose_opens_diagnose_and_solve_problems() {
        assert_eq!(
            link_url(TENANT, SITE, "diagnose", None).unwrap(),
            format!("https://portal.azure.com/#@{TENANT}/resource{SITE}/troubleshoot")
        );
        assert!(link_url(TENANT, SITE, "portal", None).unwrap().ends_with("/overview"));
    }

    #[test]
    fn only_checked_ids_and_known_pages_open() {
        assert!(link_url(TENANT, "/subscriptions/s1/../../evil?x=1", "diagnose", None).is_err());
        assert!(link_url("tenant/../x", SITE, "diagnose", None).is_err());
        assert!(link_url(TENANT, SITE, "somewhere", None).is_err());
        assert!(link_url(TENANT, SITE, "site", Some("evil.example/path".into())).is_err());
        assert_eq!(link_url(TENANT, SITE, "site", Some("tuition-api.azurewebsites.net".into())).unwrap(), "https://tuition-api.azurewebsites.net/");
    }
}
