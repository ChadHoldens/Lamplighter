// The bridge to the Rust side. Opened outside the app (npm run preview), it serves
// made-up sample data instead, so the design can be checked in a plain browser.
import { SAMPLE_TENANTS, sampleSnapshot, sampleFind, DEFAULT_LIMITS, SAMPLE_TYPE_NAMES, sampleLogs, sampleKql, sampleKqlStarter, sampleFlow, sampleIdentity, sampleAppSettings, SAMPLE_SERVERS, sampleServerHealth, SAMPLE_ACTION_LINES, SAMPLE_ACTION_RESULTS, sampleActivity } from './sample-data.js';

const tauri = window.__TAURI__;
export const isApp = Boolean(tauri?.core?.invoke);

const call = (command, args) => tauri.core.invoke(command, args);
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function appInfo() {
  // For screenshots of the Azure-only build, the preview takes ?local=0.
  return isApp ? call('app_info') : { version: 'preview', localEnabled: new URLSearchParams(location.search).get('local') !== '0' };
}

/** "system", "light" or "dark": also sets the window's own title bar (and Windows 11's Mica tint). */
export function setAppearance(theme) {
  if (isApp) call('set_appearance', { theme }).catch(() => {});
}

// ---------- The preview's stand-ins for the app-data folder ----------

const PREVIEW_CACHE = 'lamplighter.preview.cache.';
const PREVIEW_LIMITS = 'lamplighter.preview.limits';
const PREVIEW_WATCH = 'lamplighter.preview.watch.';

function previewRead(key, fallback) {
  try {
    return JSON.parse(localStorage.getItem(key)) ?? fallback;
  } catch {
    return fallback;
  }
}

function previewWrite(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* preview only */
  }
}

export async function tenants() {
  if (isApp) return call('azure_tenants');
  // ?slow in the preview's address makes the account list (and the check) take as long as a real first start.
  if (previewSlow) await pause(900);
  previewWrite(`${PREVIEW_CACHE}tenants`, SAMPLE_TENANTS);
  return SAMPLE_TENANTS;
}

/** The accounts from last time, kept on this computer: null the very first time. */
export async function cachedTenants() {
  return isApp ? call('cached_tenants') : previewRead(`${PREVIEW_CACHE}tenants`, null);
}

/** One account's last check, kept on this computer (without Key Vault item names): null if there isn't one. */
export async function cachedCheck(tenantId) {
  return isApp ? call('cached_check', { tenantId }) : previewRead(PREVIEW_CACHE + tenantId, null);
}

const previewSlow = !isApp && new URLSearchParams(globalThis.location?.search ?? '').has('slow');
const progressHandlers = [];

/**
 * Each check's progress: { tenantId, checkId, stage, resources, pending, appsLater }. First
 * stage "listed" (every card, as far as Resource Graph tells, with the ids still being read in
 * `pending`), then "resource" with one finished card at a time.
 */
export function onCheckProgress(handler) {
  if (isApp) tauri.event.listen('azure-progress', (e) => handler(e.payload));
  else progressHandlers.push(handler);
}

function previewSnapshot(tenantId) {
  return sampleSnapshot(tenantId, { limits: previewLimits(), watch: previewRead(PREVIEW_WATCH + tenantId, { only: false, rules: [] }) });
}

/** Checks the account; progress arrives through onCheckProgress tagged with `checkId`. `fresh` re-reads az account list. */
export async function check(tenantId, checkId = 0, fresh = false) {
  if (isApp) return call('azure_check', { tenantId, checkId, fresh });
  // The preview plays a check out as the app does: the list first, then each card as it's read.
  const final = previewSnapshot(tenantId);
  const send = (event) => progressHandlers.forEach((fn) => fn({ tenantId, checkId, pending: [], appsLater: false, ...event }));
  const slowKinds = new Set(['appService', 'functionApp', 'appServicePlan', 'sqlManagedInstance', 'keyVault']);
  const slow = final.resources.filter((r) => slowKinds.has(r.kind));
  await pause(previewSlow ? 1600 : 450);
  send({
    stage: 'listed',
    resources: final.resources.filter((r) => r.kind !== 'appRegistration').map((r) => (slowKinds.has(r.kind) ? { ...r, stats: r.stats.map((st) => ({ ...st, value: '—', level: 'ok' })), rings: [], hourly: [], vaultItems: undefined } : r)),
    pending: slow.map((r) => r.id),
    appsLater: final.resources.some((r) => r.kind === 'appRegistration'),
  });
  for (const r of [...slow].sort(() => Math.random() - 0.5)) {
    await pause((previewSlow ? 400 : 120) + Math.random() * (previewSlow ? 900 : 380));
    send({ stage: 'resource', resources: [r] });
  }
  await pause(250);
  previewWrite(PREVIEW_CACHE + tenantId, { ...final, resources: final.resources.map(({ vaultItems, ...r }) => r) });
  return final;
}

/** The last check scored again against your limits, without asking Azure; null if there's nothing to re-score yet. */
export async function rescore(tenantId) {
  if (isApp) return call('azure_rescore', { tenantId });
  return previewSnapshot(tenantId);
}

// ---------- Your limits ----------

const whole = (v, low, high) => (Number.isFinite(v) ? Math.min(high, Math.max(low, Math.round(v))) : low);
const band = (b, low, high) => {
  const [a, z] = [whole(b.warning, low, high), whole(b.urgent, low, high)];
  return { warning: Math.min(a, z), urgent: Math.max(a, z) };
};
const errorBand = (b) => {
  const warning = whole(b.warning, 1, 1e6);
  if (b.urgent == null) return { warning, urgent: null };
  const urgent = whole(b.urgent, 1, 1e6);
  return { warning: Math.min(warning, urgent), urgent: Math.max(warning, urgent) };
};
const dayBand = (b) => {
  const [a, z] = [whole(b.warning, 1, 90), whole(b.urgent, 1, 90)];
  return { warning: Math.max(a, z), urgent: Math.min(a, z) };
};

function previewLimits() {
  return previewRead(PREVIEW_LIMITS, { defaults: DEFAULT_LIMITS, resources: {} });
}

/** { defaults: { cpu, memory, storage, errors, expiry }, resources: { lower-cased id: overrides } } */
export async function limits() {
  return isApp ? call('get_limits') : previewLimits();
}

/** New defaults (null for Lamplighter's own). Resolves to every limit, checked, as saved. */
export async function setLimits(defaults) {
  if (isApp) return call('set_limits', { defaults });
  const d = defaults ?? DEFAULT_LIMITS;
  const set = { ...previewLimits(), defaults: { cpu: band(d.cpu, 1, 100), memory: band(d.memory, 1, 100), storage: band(d.storage, 1, 100), errors: errorBand(d.errors), expiry: dayBand(d.expiry) } };
  previewWrite(PREVIEW_LIMITS, set);
  return set;
}

/** One resource's own limits ({ cpu?, memory?, storage?, errors? }), or null to use the defaults. */
export async function setResourceLimits(resourceId, overrides) {
  if (isApp) return call('set_resource_limits', { resourceId, overrides });
  const set = previewLimits();
  const key = resourceId.toLowerCase();
  const clean = {};
  for (const k of ['cpu', 'memory', 'storage']) if (overrides?.[k]) clean[k] = band(overrides[k], 1, 100);
  if (overrides?.errors) clean.errors = errorBand(overrides.errors);
  if (Object.keys(clean).length) set.resources[key] = clean;
  else delete set.resources[key];
  previewWrite(PREVIEW_LIMITS, set);
  return set;
}

// ---------- Your watch list ----------

/** { only, rules: [{ kind: 'group' | 'type' | 'resource', … }] } for one account. */
export async function watchList(tenantId) {
  return isApp ? call('get_watch', { tenantId }) : previewRead(PREVIEW_WATCH + tenantId, { only: false, rules: [] });
}

/** Saves one account's watch list; resolves to it as saved (checked, without repeats). */
export async function setWatchList(tenantId, list) {
  if (isApp) return call('set_watch', { tenantId, list });
  const seen = new Set();
  const rules = list.rules.filter((r) => {
    const key = JSON.stringify([r.kind, (r.subscriptionId ?? '').toLowerCase(), (r.resourceGroup ?? r.resourceType ?? r.id ?? '').toLowerCase()]);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  const saved = { only: Boolean(list.only), rules };
  previewWrite(PREVIEW_WATCH + tenantId, saved);
  return saved;
}

/** Common resource types in words: { 'microsoft.storage/storageaccounts': 'Storage account', … }. */
export async function typeNames() {
  return isApp ? call('watch_type_names') : SAMPLE_TYPE_NAMES;
}

/** Resource groups, types and resources matching `text`, with your own access: { groups, types, resources }. */
export async function findResources(tenantId, text) {
  if (isApp) return call('azure_find', { tenantId, text });
  await pause(350);
  return sampleFind(tenantId, text);
}

export async function openLink(tenantId, resource, link) {
  if (!isApp) return;
  return call('open_link', { tenantId, resourceId: resource.id, link, address: resource.address ?? null });
}

/** One app's sign-in, managed identities, API permissions, Azure roles and B2C registrations (read when the app is opened). */
export async function appIdentity(tenantId, siteId, chosen = null, refresh = false) {
  if (isApp) return call('app_identity', { tenantId, siteId, chosen, refresh });
  await pause(500);
  return sampleIdentity(siteId, chosen);
}

/**
 * An app's app settings and connection strings, for production and each deployment slot the last
 * check listed: names, where each value comes from, and slot settings. Never values.
 */
export async function appSettings(tenantId, site) {
  if (isApp) return call('app_settings', { tenantId, siteId: site.id });
  await pause(previewSlow ? 1500 : 500);
  return sampleAppSettings(site.id, site.targets, new URLSearchParams(location.search).get('settings'));
}

/** Opens one Key Vault secret, key or certificate in the Azure portal (only items the last check listed). */
export async function openVaultItem(tenantId, vaultId, item) {
  if (!isApp) return;
  return call('open_vault_item', { tenantId, vaultId, kind: item.kind, name: item.name });
}

/** Searches one Application Insights resource. `query` holds choices only; Rust builds the KQL. */
export async function searchLogs(tenantId, sourceId, query) {
  if (isApp) return call('search_logs', { tenantId, sourceId, query });
  await pause(500);
  return sampleLogs(sourceId, query);
}

/** Runs a KQL query the person wrote on one resource, read-only, with their access. `range` is 1h, 24h, 7d or 30d. */
export async function runKql(tenantId, sourceId, query, range) {
  if (isApp) return call('run_kql', { tenantId, sourceId, query, range });
  await pause(700);
  return sampleKql(sourceId, query);
}

/** A readable query for the filters' choices, to start the KQL editor from. Nothing is sent to Azure. */
export async function kqlStarter(query) {
  if (isApp) return call('kql_starter', { query });
  return sampleKqlStarter(query);
}

/** Everything recorded for the request(s) a correlation ID belongs to. No `sourceId` searches every readable resource. */
export async function searchCorrelation(tenantId, correlationId, range, sourceId) {
  if (isApp) return call('search_correlation', { tenantId, correlationId, range, sourceId: sourceId ?? null });
  await pause(600);
  return sampleFlow(correlationId);
}

/** Restart, stop or start a site or slot. In the preview it just pretends. */
export async function siteAction(tenantId, resourceId, action) {
  if (isApp) return call('site_action', { tenantId, resourceId, action });
  await pause(900);
}

// Display names. The app keeps them in its own app-data folder; the preview uses localStorage.
const PREVIEW_NAMES = 'lamplighter.preview.nicknames';

function previewNames() {
  try {
    return JSON.parse(localStorage.getItem(PREVIEW_NAMES)) ?? {};
  } catch {
    return {};
  }
}

export async function nicknames() {
  return isApp ? call('get_nicknames') : previewNames();
}

export async function setNickname(resourceId, name) {
  if (isApp) return call('set_nickname', { resourceId, name });
  const names = previewNames();
  const clean = (name ?? '').trim().slice(0, 80);
  if (clean) names[resourceId.toLowerCase()] = clean;
  else delete names[resourceId.toLowerCase()];
  try {
    localStorage.setItem(PREVIEW_NAMES, JSON.stringify(names));
  } catch {
    /* preview only */
  }
  return names;
}

// ---------- Local tab (SSH servers; only in builds made with --features local) ----------

/**
 * The Local tab's facts about this computer: whether hosts.conf exists (the tab stays hidden
 * without it), what to call that file and the file manager, and the terminals SSH can open,
 * the default first. In the preview, those of the look being shown.
 */
export async function localInfo() {
  return isApp ? call('local_info') : null;
}

export function previewLocalInfo(mac) {
  return mac
    ? { hostsFound: true, hostsFile: '~/.ssh/hosts.conf', fileManager: 'Finder', terminals: [{ id: 'ghostty', name: 'Ghostty' }, { id: 'iterm', name: 'iTerm2' }, { id: 'terminal', name: 'Terminal' }] }
    : { hostsFound: true, hostsFile: '%USERPROFILE%\\.ssh\\hosts.conf', fileManager: 'File Explorer', terminals: [{ id: 'windowsTerminal', name: 'Windows Terminal' }, { id: 'console', name: 'Console window' }] };
}

export async function localServers() {
  return isApp ? call('local_servers') : SAMPLE_SERVERS;
}

export async function localCheck(alias) {
  if (isApp) return call('local_check', { alias });
  await pause(400 + Math.random() * 900);
  return sampleServerHealth(alias);
}

const outputHandlers = [];

/** Runs a maintenance action; its output arrives through onLocalOutput as it happens. */
export async function localAction(alias, action) {
  if (isApp) return call('local_action', { alias, action });
  for (const text of SAMPLE_ACTION_LINES[action] ?? ['Done.']) {
    await pause(350);
    outputHandlers.forEach((fn) => fn({ alias, text }));
  }
  const result = { ok: true, summary: action === 'reboot' ? 'Restarted' : 'Finished', detail: null, licence: null, ...SAMPLE_ACTION_RESULTS[action] };
  previewRuns.unshift({ alias, at: new Date().toISOString(), action, ok: result.ok });
  return result;
}

/** In the preview, what's been run this session, shown in Recent activity. */
const previewRuns = [];

/** A server's last few commands, from the log folder (on a Mac, shared with Lamplighter for Mac). */
export async function localActivity(alias) {
  if (isApp) return call('local_activity', { alias });
  await pause(200);
  return sampleActivity(alias, previewRuns.filter((r) => r.alias === alias));
}

/** Opens one run's saved output (a file name from localActivity). */
export async function localOpenLog(file) {
  if (isApp) return call('local_open_log', { file });
}

/** Shows the log folder in Finder or File Explorer. */
export async function localShowLogs() {
  if (isApp) return call('local_show_logs');
}

export function onLocalOutput(handler) {
  if (isApp) tauri.event.listen('local-output', (e) => handler(e.payload));
  else outputHandlers.push(handler);
}

/** Opens `ssh <alias>` in `terminal` (an id from localInfo), or the default one if that's null. */
export async function localConnect(alias, terminal) {
  if (isApp) return call('local_connect', { alias, terminal: terminal ?? null });
}

/**
 * Shows a desktop alert (a Mac notification or a Windows toast). `target` comes back through
 * onAlertOpen if it's clicked. Resolves to "shown", "blocked" (the system has Lamplighter's
 * alerts turned off) or "unavailable"; in the browser preview, always "preview".
 */
export async function showAlert(title, body, target) {
  if (isApp) return call('show_alert', { title, body, target });
  return 'preview';
}

/** Each clicked alert's target, including one clicked before the page had loaded. */
export async function onAlertOpen(handler) {
  if (!isApp) return;
  await tauri.event.listen('alert-open', (e) => handler(e.payload));
  const early = await call('take_alert_target');
  if (early) handler(early);
}

export function setAttention(count) {
  if (isApp) call('set_attention', { count }).catch(() => {});
}

/** The tray menu's Settings item. */
export function onOpenSettings(handler) {
  if (isApp) tauri.event.listen('open-settings', handler);
}

export function onCheckNow(handler) {
  if (isApp) tauri.event.listen('check-now', handler);
}

// ---------- Updates ----------
// The preview is up to date. Open it with ?update in the address to pretend a newer version is
// out: Settings → About offers it, and the "available" toast appears after a few seconds.

const previewWantsUpdate = !isApp && new URLSearchParams(globalThis.location?.search ?? '').has('update');
let previewInstalled = false;
const PREVIEW_UPDATE = {
  status: 'available',
  current: '0.1.9',
  version: '0.2.0',
  date: '2026-12-10T15:00:00+00:00',
  notes: 'Lamplighter now updates itself: Settings → About says when a newer version is out.\nBuilds are published on GitHub Releases.',
};

/** { status: 'upToDate' | 'available' | 'off', current, version?, date?, notes? }; 'off' in your own build (only published builds update). */
export async function checkForUpdate() {
  if (isApp) return call('check_for_update');
  await pause(500);
  if (previewWantsUpdate && !previewInstalled) return PREVIEW_UPDATE;
  return { status: 'upToDate', current: previewInstalled ? PREVIEW_UPDATE.version : '0.1.9' };
}

/**
 * Downloads, verifies and installs the newer version, then Lamplighter restarts into it, so
 * this resolves only if there was nothing to install. `onProgress` gets 0 to 100.
 */
export async function installUpdate(onProgress) {
  if (isApp) {
    const unlisten = await tauri.event.listen('update-progress', (e) => onProgress(e.payload));
    try {
      return await call('install_update');
    } finally {
      unlisten();
    }
  }
  for (let percent = 0; percent <= 100; percent += 10) {
    onProgress(percent);
    await pause(150);
  }
  previewInstalled = true;
  return { status: 'upToDate', current: PREVIEW_UPDATE.version };
}

/** The background check found a newer version: once per version, a few seconds after start-up at the earliest. */
export function onUpdateAvailable(handler) {
  if (isApp) tauri.event.listen('update-available', (e) => handler(e.payload));
  else if (previewWantsUpdate) setTimeout(() => handler(PREVIEW_UPDATE), 3000);
}
