import { h, s } from './dom.js';
import { morph } from './morph.js';
import { icon, kindIcon } from './icons.js';
import * as api from './api.js';
import { lighthouse } from './lighthouse.js';
import { setUpTips } from './tips.js';

const RANK = { unknown: 0, ok: 1, warning: 2, error: 3 };
const BADGE = { ok: 'Healthy', warning: 'Needs Attention', error: 'Down', unknown: 'Not Checked' };
const DOT_LABEL = { ok: 'Healthy', warning: 'Needs attention', error: 'Down', unknown: 'Not checked', info: 'For information' };
const KINDS = [
  ['appService', 'App Services'],
  ['functionApp', 'Function Apps'],
  ['appServicePlan', 'App Service Plans'],
  ['sqlManagedInstance', 'SQL Managed Instances'],
  ['logicApp', 'Logic Apps'],
  ['dataFactory', 'Data Factories'],
  ['keyVault', 'Key Vaults'],
  ['certificate', 'Certificates'],
  ['other', 'Other Resources'],
  ['appRegistration', 'App Registrations'],
];
const STATUSES = [
  ['all', 'All Resources'],
  ['ok', 'Healthy'],
  ['warning', 'Needs Attention'],
  ['error', 'Down'],
];
const LINKS = {
  site: ['Site', 'external'],
  logStream: ['Log Stream', 'terminal'],
  metrics: ['Metrics', 'metrics'],
  portal: ['Portal', 'portal'],
  diagnose: ['Diagnose', 'wrench'],
  secrets: ['Secrets', 'key'],
  credentials: ['Credentials', 'key'],
  apiPermissions: ['API permissions', 'portal'],
  exposeApi: ['Expose an API', 'portal'],
};
/** Restart and Stop ask first; Start (bringing something back) doesn't. */
const ACTIONS = {
  restart: {
    label: 'Restart',
    glyph: 'restart',
    running: 'Restarting…',
    sent: 'Restart sent to',
    confirm: (name) => ({
      title: `Restart ${name}?`,
      body: 'Every instance restarts. Requests in progress may fail for a few seconds while it comes back.',
      button: 'Restart',
    }),
  },
  stop: {
    label: 'Stop',
    glyph: 'stop',
    running: 'Stopping…',
    sent: 'Stop sent to',
    confirm: (name) => ({
      title: `Stop ${name}?`,
      body: 'It stops serving until someone starts it again. Anyone using it in the meantime gets an error page.',
      button: 'Stop',
      destructive: true,
    }),
  },
  start: { label: 'Start', glyph: 'play', running: 'Starting…', sent: 'Start sent to', confirm: null },
};
const EXPIRY_STATE = { expired: 'Expired', soon: 'Soon', later: 'Within 90 days', stale: 'Stale', replaced: 'Replaced' };
const LOG_KINDS = [
  ['request', 'Requests'],
  ['exception', 'Exceptions'],
  ['trace', 'Traces'],
  ['dependency', 'Dependencies'],
];
const LOG_KIND_LABEL = { request: 'Request', exception: 'Exception', trace: 'Trace', dependency: 'Dependency' };
const LOG_RANGES = [
  ['1h', 'Last hour'],
  ['24h', 'Last 24 hours'],
  ['7d', 'Last 7 days'],
];
const SEVERITY = ['Verbose', 'Information', 'Warning', 'Error', 'Critical'];
/** Inputs whose focus survives a re-render (typing, then pressing Return). */
const KEEP_FOCUS = ['log-text', 'kql-text', 'flow-id', 'flow-id-again', 'vault-filter', 'watch-text'];
const KQL_RANGES = [...LOG_RANGES, ['30d', 'Last 30 days']];
/** Kusto types shown right-aligned. */
const KQL_NUMBERS = new Set(['long', 'int', 'real', 'decimal']);
const FLOW_RANGES = [
  ['24h', 'Last 24 hours'],
  ['7d', 'Last 7 days'],
  ['30d', 'Last 30 days'],
];
const FLOW_TYPE = {
  request: { label: 'Request', glyph: 'globe' },
  dependency: { label: 'Dependency', glyph: 'database' },
  trace: { label: 'Log', glyph: 'logs' },
  exception: { label: 'Exception', glyph: 'alert' },
  event: { label: 'Event', glyph: 'bolt' },
};
const FRAMES_SHOWN = 10;

function freshFlow() {
  return {
    id: '',
    range: '7d',
    sourceId: null,
    result: null,
    loading: false,
    error: null,
    index: 0,
    /** Timeline items whose properties are open, by index. */
    expanded: new Set(),
    /** Exceptions whose full stack is shown, by item index. */
    allFrames: new Set(),
    /** Sections the person has collapsed. */
    closed: new Set(),
  };
}

function freshLogs() {
  return {
    sourceId: null,
    role: '',
    kinds: [],
    errorsOnly: false,
    range: '24h',
    text: '',
    operationId: null,
    result: null,
    loading: false,
    error: null,
    expanded: new Set(),
    searchedAt: null,
    /** 'filters' or 'kql'. */
    mode: 'filters',
    kql: freshKql(),
  };
}

function freshKql() {
  return { text: '', starter: null, range: '24h', result: null, loading: false, error: null, ranAt: null, open: new Set() };
}
const CHECK_EVERY_MINUTES = 15;
/** How long after an action to check again: long enough for Azure to show the new state. */
const RECHECK_AFTER_MS = 15000;
const TENANT_KEY = 'lamplighter.tenant';
/** Cards as a grid, or as a card list (one wide card per row). One choice for both tabs. */
const LAYOUT_KEY = 'lamplighter.layout';
const LAYOUTS = [
  ['grid', 'Grid', 'grid'],
  ['list', 'Card list', 'rows'],
];

const state = {
  info: { version: '', localEnabled: false },
  /** From local_info, in a build with the Local tab: hosts.conf, names, terminals. */
  localInfo: null,
  source: 'azure',
  tenants: [],
  tenantId: null,
  /** One subscription's lower-cased id (or TENANT_WIDE) to show only that; null shows them all. */
  subscription: null,
  snapshot: null,
  checking: false,
  /** Lower-cased ids of cards still being read in this check: each shows a small loader. */
  pending: new Set(),
  /** The cards on screen are last time's, kept on this computer, and this check hasn't listed yet. */
  fromCache: false,
  /** A check of this account finished in this session (Log Search knows its sources). */
  live: false,
  error: null,
  /** Your limits: { defaults, resources: { lower-cased id: overrides } }. */
  limits: null,
  /** This account's watch list: { only, rules }. */
  watch: { only: false, rules: [] },
  /** Resource types in words, for the watch list. */
  typeNames: {},
  /** The watch list's search: { text, loading, result, error }. */
  watchFind: freshWatchFind(),
  status: 'all',
  kind: null,
  search: '',
  selectedId: null,
  /** Lower-cased resource id → your own name for it. */
  nicknames: {},
  /** Resource id → the action in flight. */
  running: {},
  /** The resource whose name is being edited. */
  renaming: null,
  /** Site id → { status: 'loading' | 'ready' | 'error', data, error }: identity and permissions, read on open. */
  identity: {},
  /** Filter text for the selected Key Vault's item list. */
  vaultFilter: '',
  /** 'grid' or 'list', remembered on this computer. */
  layout: recall(LAYOUT_KEY) === 'list' ? 'list' : 'grid',
  /** 'resources' (the cards) or 'logs' (Log Search). */
  view: 'resources',
  logs: freshLogs(),
  /** The request flow view: one correlation ID's requests, laid out like a Sentry issue. */
  flow: freshFlow(),
};
let searchSeq = 0;
let checkSeq = 0;
/** The check whose progress the window is showing: { id, tenantId }. */
let activeCheck = null;
let kqlSeq = 0;
let flowSeq = 0;

const root = document.getElementById('app');
let toolbarEl = null;
let layoutEl = null;
let resetDetailScroll = false;
let recheckTimer = null;

// ---------- Small helpers ----------

function remember(key, value) {
  try { localStorage.setItem(key, value); } catch { /* storage unavailable: fine */ }
}

function recall(key) {
  try { return localStorage.getItem(key); } catch { return null; }
}

/** Errors from Rust arrive as { code, message, correlationId }; anything else gets a generic message. */
function asError(e) {
  if (e && typeof e === 'object' && typeof e.message === 'string' && e.correlationId) {
    return { message: e.message, ref: e.correlationId };
  }
  console.error(e);
  return { message: 'Something went wrong.', ref: null };
}

function errorText(err) {
  return err.ref ? `${err.message} (ref ${err.ref})` : err.message;
}

function nicknameFor(id) {
  return state.nicknames[id?.toLowerCase()] ?? null;
}

/** Your name for a resource if you've given it one, else its Azure name. */
function nameOf(r) {
  return nicknameFor(r.id) ?? r.name;
}

/** A slot or plan row: "Tuition API · staging". */
function targetLabel(t, withSite) {
  const site = nicknameFor(t.siteId) ?? t.siteName;
  if (!t.slot) return site;
  return withSite ? `${site} · ${t.slot}` : t.slot;
}

function needsAttention(r) {
  return r.level === 'warning' || r.level === 'error';
}

/** Problems first, then by name, like Lamplighter for Mac. */
function sorted(list) {
  return [...list].sort((a, b) => {
    const la = RANK[a.level];
    const lb = RANK[b.level];
    if (la !== lb && (la >= 2 || lb >= 2)) return lb - la;
    return nameOf(a).localeCompare(nameOf(b), undefined, { numeric: true, sensitivity: 'base' });
  });
}

function resources() {
  return state.snapshot?.resources ?? [];
}

// ---------- Subscriptions ----------

/** App registrations live in the tenant itself, not in a subscription. */
const TENANT_WIDE = 'tenant';
const SUBSCRIPTION_KEY = 'lamplighter.subscription.';

function currentTenant() {
  return state.tenants.find((t) => t.id === state.tenantId) ?? null;
}

function subscriptionKey(r) {
  return (r.subscriptionId ?? '').toLowerCase() || TENANT_WIDE;
}

function hasManySubscriptions() {
  return (currentTenant()?.subscriptions.length ?? 0) > 1;
}

/**
 * The tenant's subscriptions in its own order (by name), each with this check's resources,
 * then a "Tenant-wide" group for app registrations when there are any.
 */
function subscriptionGroups(list = resources()) {
  const groups = (currentTenant()?.subscriptions ?? []).map((s) => ({ id: s.id.toLowerCase(), name: s.name, items: [] }));
  const byId = new Map(groups.map((g) => [g.id, g]));
  const tenantWide = { id: TENANT_WIDE, name: 'Tenant-wide', items: [] };
  for (const r of list) {
    const key = subscriptionKey(r);
    if (key === TENANT_WIDE) {
      tenantWide.items.push(r);
      continue;
    }
    let group = byId.get(key);
    if (!group) {
      // A subscription the tenant list doesn't name (rare): show its ID's first part.
      group = { id: key, name: `Subscription ${key.slice(0, 8)}…`, items: [] };
      byId.set(key, group);
      groups.push(group);
    }
    group.items.push(r);
  }
  return tenantWide.items.length ? [...groups, tenantWide] : groups;
}

/** The chosen subscription, or null for all of them. Forgets a choice that no longer exists. */
function chosenSubscription() {
  if (!state.subscription || !hasManySubscriptions()) return null;
  const known = state.subscription === TENANT_WIDE
    ? resources().some((r) => subscriptionKey(r) === TENANT_WIDE)
    : currentTenant().subscriptions.some((s) => s.id.toLowerCase() === state.subscription);
  return known ? state.subscription : null;
}

function subscriptionName(key) {
  if (key === TENANT_WIDE) return 'Tenant-wide';
  return currentTenant()?.subscriptions.find((s) => s.id.toLowerCase() === key)?.name ?? `Subscription ${key.slice(0, 8)}…`;
}

/** This tenant's resources in the chosen subscription (all of them when none is chosen). */
function inScope() {
  const sub = chosenSubscription();
  return sub ? resources().filter((r) => subscriptionKey(r) === sub) : resources();
}

function savedSubscription(tenantId) {
  return recall(SUBSCRIPTION_KEY + tenantId) || null;
}

function chooseSubscription(id) {
  state.subscription = id || null;
  remember(SUBSCRIPTION_KEY + state.tenantId, state.subscription ?? '');
  state.view = 'resources';
  selectionInView();
  render();
}

/** After a filter changes: if the selected card is no longer shown, the first one that is gets
 *  selected, so the detail panel never shows a resource the cards don't. */
function selectionInView() {
  const list = visible();
  if (!list.length || list.some((r) => r.id === state.selectedId)) return;
  state.selectedId = list[0].id;
  state.renaming = null;
  state.vaultFilter = '';
  resetDetailScroll = true;
}

function visible() {
  const q = state.search.trim().toLowerCase();
  return sorted(inScope()).filter((r) => {
    if (state.status !== 'all' && r.level !== state.status) return false;
    if (state.kind && r.kind !== state.kind) return false;
    if (!q) return true;
    if ([nameOf(r), r.name, r.subtitle, r.resourceGroup, r.typeLabel, subscriptionName(subscriptionKey(r))].some((v) => v?.toLowerCase().includes(q))) return true;
    return matchingItems(r, q).length > 0;
  });
}

// ---------- Key Vault items ----------

const ITEM_KIND = { secret: ['Secret', 'lock'], key: ['Key', 'key'], certificate: ['Certificate', 'certificate'] };
/** Rows drawn at once in a vault's item list; typing narrows the rest. */
const ITEM_LIMIT = 200;

/** Everything an item can be found by: name, type, content type and tags (never a value: there isn't one). */
function itemText(item) {
  return [item.name, ITEM_KIND[item.kind]?.[0], item.contentType, ...(item.tags ?? [])].filter(Boolean).join(' ').toLowerCase();
}

function matchingItems(r, q) {
  if (!r.vaultItems || !q) return [];
  return r.vaultItems.filter((item) => itemText(item).includes(q));
}

/** "api-key" with "key" marked: text nodes and <mark>, no HTML parsing. */
function highlighted(text, q) {
  if (!q) return text;
  const lower = text.toLowerCase();
  const parts = [];
  let from = 0;
  for (let at = lower.indexOf(q); at !== -1 && q.length; at = lower.indexOf(q, from)) {
    if (at > from) parts.push(text.slice(from, at));
    parts.push(h('mark', {}, text.slice(at, at + q.length)));
    from = at + q.length;
  }
  if (from < text.length) parts.push(text.slice(from));
  return parts;
}

function ago(iso) {
  if (!iso) return '';
  const minutes = Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60000));
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 36) return hours === 1 ? '1 hour ago' : `${hours} hours ago`;
  const days = Math.round(hours / 24);
  return days === 1 ? 'yesterday' : `${days} days ago`;
}

/** "1 needs attention", "3 need attention". */
function needAttention(n) {
  return `${n} ${n === 1 ? 'needs' : 'need'} attention`;
}

function plural(n, one, many) {
  return `${n} ${n === 1 ? one : many}`;
}

function dot(level, big = false) {
  return h('span', { class: `dot ${level}${big ? ' big' : ''}`, role: 'img', 'aria-label': DOT_LABEL[level] ?? 'Unknown' });
}

// Toasts: short messages at the bottom of the window, newest at the bottom, three at most. They
// wait while the pointer is over them. The stack is a popover, so it shows above a dialog too.

const TOAST_MAX = 3;
const TOAST_MS = 6000;
const TOAST_ACTION_MS = 12000;
let toastStack = null;
let toastsPaused = false;

function toastHolder() {
  if (toastStack?.isConnected) return toastStack;
  toastStack = h('div', { class: 'toasts', 'aria-live': 'polite' });
  if ('popover' in HTMLElement.prototype) toastStack.popover = 'manual';
  toastStack.addEventListener('pointerenter', () => {
    toastsPaused = true;
    for (const t of toastStack.children) t.pause?.();
  });
  toastStack.addEventListener('pointerleave', () => {
    toastsPaused = false;
    for (const t of toastStack.children) t.resume?.();
  });
  document.body.append(toastStack);
  return toastStack;
}

function dismissToast(el) {
  if (!el.isConnected || el.classList.contains('leaving')) return;
  clearTimeout(el.timer);
  if (!motionOk()) {
    el.remove();
    return;
  }
  el.classList.add('leaving');
  setTimeout(() => el.remove(), 180);
}

/** A short message. With `action` ({ label, onClick }), a button too (Undo, say), and longer to read it. */
function toast(text, action = null) {
  const stack = toastHolder();
  // The same message again replaces the one showing.
  for (const t of stack.children) if (t.dataset.text === text) t.remove();
  const el = h('div', { class: `toast${action ? ' with-action' : ''}`, role: 'status', 'data-text': text }, h('span', { class: 'toast-text' }, text));
  if (action) {
    el.append(h('button', {
      type: 'button',
      class: 'secondary-btn small',
      onClick: () => {
        dismissToast(el);
        action.onClick();
      },
    }, action.label));
  }
  el.append(h('button', { type: 'button', class: 'toast-close', 'aria-label': 'Dismiss', onClick: () => dismissToast(el) }, icon('close', 12)));
  let left = action ? TOAST_ACTION_MS : TOAST_MS;
  let since = Date.now();
  el.pause = () => {
    clearTimeout(el.timer);
    left -= Date.now() - since;
  };
  el.resume = () => {
    since = Date.now();
    clearTimeout(el.timer);
    el.timer = setTimeout(() => dismissToast(el), Math.max(left, 1500));
  };
  stack.append(el);
  const live = [...stack.children].filter((t) => !t.classList.contains('leaving'));
  for (const old of live.slice(0, Math.max(0, live.length - TOAST_MAX))) dismissToast(old);
  if (toastsPaused) el.pause();
  else el.resume();
  // Back on top of anything opened since (a dialog).
  if (stack.popover) {
    if (stack.matches(':popover-open')) stack.hidePopover();
    stack.showPopover();
  }
}

/** A modal "are you sure?". Cancel has focus, so Return or Escape never does the risky thing by accident. */
function confirmDialog({ title, body, button, destructive }) {
  return new Promise((resolve) => {
    const dialog = h('dialog', { class: 'confirm', 'aria-labelledby': 'confirm-title', 'aria-describedby': 'confirm-body' });
    const finish = (ok) => {
      dialog.close();
      dialog.remove();
      resolve(ok);
    };
    const cancel = h('button', { type: 'button', class: 'secondary-btn', onClick: () => finish(false) }, 'Cancel');
    const ok = h('button', { type: 'button', class: destructive ? 'danger-btn' : 'primary-btn', onClick: () => finish(true) }, button);
    // Mac: Cancel, then the action. Windows: the action first, then Cancel.
    const buttons = document.documentElement.dataset.platform === 'windows' ? [ok, cancel] : [cancel, ok];
    dialog.append(h('h2', { id: 'confirm-title' }, title), h('p', { id: 'confirm-body' }, body), h('div', { class: 'confirm-actions' }, buttons));
    dialog.addEventListener('cancel', (e) => {
      e.preventDefault();
      finish(false);
    });
    document.body.append(dialog);
    dialog.showModal();
    cancel.focus();
  });
}

// ---------- Menus ----------

/** The open menu, if any. It lives in <body>, so redrawing the layout doesn't close it. */
let openMenuState = null;

function closeMenu({ restoreFocus = true } = {}) {
  if (!openMenuState) return;
  const { el, anchor, anchorId, cleanup } = openMenuState;
  openMenuState = null;
  cleanup();
  el.remove();
  // The layout may have been redrawn while it was open: find its button again by id.
  const button = anchor.isConnected ? anchor : document.getElementById(anchorId);
  if (button) {
    button.setAttribute('aria-expanded', 'false');
    if (restoreFocus) button.focus();
  }
}

/**
 * A button that opens a menu. Items: { label, glyph, onSelect, disabled, danger, hint }, 'separator',
 * or { heading }. Arrow keys move through it, Return chooses, Escape closes.
 */
function menuButton({ id, label, glyph, items, className, ariaLabel, tip, focusOnOpen = 'first' }) {
  const btn = h('button', {
    id,
    type: 'button',
    class: className,
    'aria-haspopup': 'menu',
    'aria-expanded': 'false',
    'aria-label': ariaLabel,
    title: tip ?? ariaLabel,
    // The button on screen, not `btn`: a redraw keeps the one on screen and drops the one just built.
    onClick: (e) => {
      e.stopPropagation();
      if (openMenuState?.anchorId === id) closeMenu();
      else openMenu(e.currentTarget, id, items, focusOnOpen);
    },
    onKeydown: (e) => {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      e.preventDefault();
      openMenu(e.currentTarget, id, items, focusOnOpen === 'checked' ? 'checked' : e.key === 'ArrowUp' ? 'last' : 'first');
    },
  }, glyph ? icon(glyph, 16) : null, label);
  return btn;
}

function openMenu(anchor, anchorId, items, focus) {
  closeMenu({ restoreFocus: false });
  const choices = [];
  let checkedChoice = null;
  const el = h('div', { class: 'menu', role: 'menu', 'aria-label': anchor.getAttribute('aria-label') || anchor.textContent.trim() },
    items.filter(Boolean).map((item) => {
      if (item === 'separator') return h('div', { class: 'menu-sep', role: 'separator' });
      if (item.heading) return h('div', { class: 'menu-heading', role: 'presentation' }, item.heading);
      const radio = item.checked != null;
      const b = h('button', {
        type: 'button',
        class: `menu-item${item.danger ? ' danger' : ''}${item.sub ? ' two-line' : ''}`,
        role: radio ? 'menuitemradio' : 'menuitem',
        'aria-checked': radio ? String(Boolean(item.checked)) : null,
        tabindex: '-1',
        title: item.hint,
        'aria-disabled': item.disabled ? 'true' : null,
        'data-label': item.label.toLowerCase(),
        onClick: (e) => {
          e.stopPropagation();
          if (item.disabled) return;
          closeMenu();
          item.onSelect();
        },
      },
      radio ? h('span', { class: 'menu-check' }, item.checked ? icon('check', 14) : null) : item.glyph ? icon(item.glyph, 15) : h('span', { class: 'menu-glyph-space' }),
      h('span', { class: 'menu-label' }, h('span', { class: 'menu-name' }, item.label), item.sub ? h('span', { class: 'menu-sub' }, item.sub) : null),
      item.badge ? h('span', { class: `pill${item.badgeLevel === 'error' ? ' error' : ''}` }, item.badge) : null,
      item.count != null ? h('span', { class: 'menu-count' }, String(item.count)) : null);
      if (!item.disabled) choices.push(b);
      if (item.checked) checkedChoice = b;
      return b;
    }));
  document.body.append(el);
  // Under the button, kept inside the window; above it if there's no room below.
  const r = anchor.getBoundingClientRect();
  const left = Math.max(8, Math.min(r.left, window.innerWidth - el.offsetWidth - 8));
  const below = r.bottom + 4;
  const top = below + el.offsetHeight > window.innerHeight - 8 ? Math.max(8, r.top - el.offsetHeight - 4) : below;
  Object.assign(el.style, { left: `${left}px`, top: `${top}px` });

  const move = (by) => {
    if (!choices.length) return;
    const i = choices.indexOf(document.activeElement);
    choices[(i + by + choices.length) % choices.length].focus();
  };
  // Typing goes to the first item that starts with what's been typed in the last moment.
  let typed = '';
  let typedTimer = null;
  const typeAhead = (ch) => {
    clearTimeout(typedTimer);
    typedTimer = setTimeout(() => { typed = ''; }, 700);
    typed += ch.toLowerCase();
    // The same letter again moves on to the next item starting with it.
    const same = [...typed].every((c) => c === typed[0]);
    const needle = same ? typed[0] : typed;
    const from = Math.max(0, choices.indexOf(document.activeElement)) + (same ? 1 : 0);
    const order = [...choices.slice(from), ...choices.slice(0, from)];
    order.find((c) => c.dataset.label?.startsWith(needle))?.focus();
  };
  const onKey = (e) => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeMenu(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); move(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1); }
    else if (e.key === 'Home') { e.preventDefault(); choices[0]?.focus(); }
    else if (e.key === 'End') { e.preventDefault(); choices.at(-1)?.focus(); }
    else if (e.key === 'Tab') closeMenu({ restoreFocus: false });
    else if (e.key.length === 1 && e.key !== ' ' && !e.metaKey && !e.ctrlKey && !e.altKey) { e.preventDefault(); typeAhead(e.key); }
  };
  const away = () => closeMenu({ restoreFocus: false });
  const onDown = (e) => {
    const button = document.getElementById(anchorId);
    if (!el.contains(e.target) && !button?.contains(e.target)) away();
  };
  // Only scrolling by hand closes it: a redraw puts scroll positions back, which fires scroll events too.
  const onWheel = (e) => { if (!el.contains(e.target)) away(); };
  el.addEventListener('keydown', onKey);
  document.addEventListener('pointerdown', onDown, true);
  document.addEventListener('wheel', onWheel, { capture: true, passive: true });
  document.addEventListener('touchmove', onWheel, { capture: true, passive: true });
  window.addEventListener('resize', away);
  window.addEventListener('blur', away);
  openMenuState = {
    el,
    anchor,
    anchorId,
    cleanup: () => {
      document.removeEventListener('pointerdown', onDown, true);
      document.removeEventListener('wheel', onWheel, { capture: true });
      document.removeEventListener('touchmove', onWheel, { capture: true });
      window.removeEventListener('resize', away);
      window.removeEventListener('blur', away);
    },
  };
  anchor.setAttribute('aria-expanded', 'true');
  (focus === 'checked' ? checkedChoice ?? choices[0] : focus === 'last' ? choices.at(-1) : choices[0])?.focus();
  checkedChoice?.scrollIntoView({ block: 'nearest' });
}

// ---------- Data ----------

/** Which account to show: the one a clicked alert is about, then your last choice, then az's default. */
function pickTenant(list) {
  const saved = recall(TENANT_KEY);
  const wanted = revealAfterCheck?.tenantId;
  return list.find((t) => t.id === wanted) ?? list.find((t) => t.id === saved) ?? list.find((t) => t.isDefault) ?? list[0] ?? null;
}

/** Last time's cards, kept on this computer, on screen until each fresh one arrives. */
function showFromCache(snapshot) {
  state.snapshot = snapshot;
  state.fromCache = true;
  state.pending = new Set(snapshot.resources.map((r) => r.id.toLowerCase()));
  if (!visible().some((r) => r.id === state.selectedId)) {
    state.selectedId = visible()[0]?.id ?? null;
    resetDetailScroll = true;
  }
}

/**
 * The accounts and the last check kept on this computer, shown the moment the window opens.
 * Resolves to true when there's an account to start checking straight away.
 */
async function showCached() {
  try {
    const tenants = await api.cachedTenants();
    const pick = Array.isArray(tenants) ? pickTenant(tenants) : null;
    if (!pick) return false;
    state.tenants = tenants;
    state.tenantId = pick.id;
    state.subscription = savedSubscription(pick.id);
    loadWatch(pick.id);
    const snapshot = await api.cachedCheck(pick.id);
    if (snapshot?.resources && state.tenantId === pick.id && !state.snapshot) showFromCache(snapshot);
    render();
    return true;
  } catch (e) {
    console.error(e);
    return false;
  }
}

/** Fresh accounts from az. `check`: then check the chosen one (a check already under way isn't repeated). */
async function loadTenants({ check = true } = {}) {
  let switched = false;
  try {
    const list = await api.tenants();
    state.tenants = list;
    if (!list.some((t) => t.id === state.tenantId)) {
      // The first start, or last time's account isn't signed in any more.
      switched = Boolean(state.tenantId);
      showTenant(pickTenant(list)?.id ?? null);
    } else if (!state.checking) {
      state.error = null;
    }
  } catch (e) {
    if (!state.snapshot) state.error = asError(e);
  }
  render();
  if ((check || switched) && state.tenantId) await runCheck();
}

/** One finished check (or the last one scored again against your limits). */
function showSnapshot(snapshot) {
  state.snapshot = snapshot;
  state.fromCache = false;
  state.live = true;
  state.error = null;
  if (state.logs.sourceId && !snapshot.logSources.some((s) => s.id === state.logs.sourceId && s.readable)) {
    state.logs = freshLogs();
  }
  if (!visible().some((r) => r.id === state.selectedId)) {
    state.selectedId = visible()[0]?.id ?? sorted(snapshot.resources)[0]?.id ?? null;
    resetDetailScroll = true;
  }
  api.setAttention(attentionTotal());
}

/** After a watch list change, resources it brings in remember their issues instead of alerting. */
let quietNewOnes = false;
/** Your limits changed while a check was running: score it again once it's done. */
let rescoreAfterCheck = false;
/** The watch list changed while a check was running: check again once it's done. */
let checkAgain = false;

/** `fresh`: read az account list again too, as Check All does. */
async function runCheck({ fresh = false } = {}) {
  if (!state.tenantId) {
    await loadTenants();
    return;
  }
  if (state.checking) return;
  const tenantId = state.tenantId;
  const checkId = ++checkSeq;
  const known = quietNewOnes ? new Set(resources().map((r) => r.id.toLowerCase())) : null;
  quietNewOnes = false;
  activeCheck = { id: checkId, tenantId };
  state.checking = true;
  state.listed = false;
  state.checkTotal = 0;
  // Every card on screen is being read again: each shows a small loader until its fresh copy arrives.
  state.pending = new Set(resources().map((r) => r.id.toLowerCase()));
  render();
  try {
    const snapshot = await api.check(tenantId, checkId, fresh);
    if (tenantId === state.tenantId) {
      state.running = {};
      showSnapshot(snapshot);
      alertAzure(snapshot, tenantId, { known });
    }
  } catch (e) {
    if (tenantId === state.tenantId) state.error = asError(e);
  } finally {
    activeCheck = null;
    state.checking = false;
    if (tenantId === state.tenantId) state.pending = new Set();
    render();
    if (tenantId !== state.tenantId) runCheck(); // switched accounts mid-check
    else if (checkAgain) {
      checkAgain = false;
      rescoreAfterCheck = false;
      runCheck();
    } else {
      if (rescoreAfterCheck) {
        rescoreAfterCheck = false;
        rescore();
      }
      if (revealAfterCheck?.tenantId === tenantId) {
        const { id, summary } = revealAfterCheck;
        revealAfterCheck = null;
        revealResource(id, summary);
      }
    }
  }
}

// ---------- A check, as it streams in ----------

/** Progress from the running check: the card list first, then one finished card at a time. */
function onCheckProgress(p) {
  if (!activeCheck || p.checkId !== activeCheck.id || p.tenantId !== activeCheck.tenantId || p.tenantId !== state.tenantId) return;
  if (p.stage === 'listed') applyListed(p);
  else if (p.stage === 'resource') p.resources.forEach(applyResource);
  scheduleCheckRender();
}

/** Resource Graph has answered: every card, with the ones still being read keeping last time's look until they're done. */
function applyListed({ resources: listed, pending, appsLater }) {
  const before = new Map(resources().map((r) => [r.id.toLowerCase(), r]));
  const waiting = new Set(pending.map((id) => id.toLowerCase()));
  const list = listed.map((r) => (waiting.has(r.id.toLowerCase()) ? before.get(r.id.toLowerCase()) ?? r : r));
  // App registrations come from Microsoft Graph at the end: last time's stay until then.
  if (appsLater) {
    for (const r of before.values()) {
      if (r.kind === 'appRegistration') {
        list.push(r);
        waiting.add(r.id.toLowerCase());
      }
    }
  }
  const tenant = currentTenant();
  state.snapshot = {
    ...(state.snapshot ?? { tenantId: state.tenantId, checkedAt: null, subscriptionCount: tenant?.subscriptions.length ?? 0, logSources: [], notes: [] }),
    resources: list,
  };
  state.pending = waiting;
  state.listed = true;
  state.checkTotal = list.length;
  state.fromCache = false;
  if (!visible().some((r) => r.id === state.selectedId)) {
    state.selectedId = visible()[0]?.id ?? null;
    resetDetailScroll = true;
  }
}

/** One resource's reads have finished. */
function applyResource(fresh) {
  if (!state.snapshot) return;
  const key = fresh.id.toLowerCase();
  const list = [...state.snapshot.resources];
  const at = list.findIndex((r) => r.id.toLowerCase() === key);
  const before = at === -1 ? null : list[at];
  // A plan's app list and an app's log link are filled in when the whole check is done: keep last time's until then.
  const card = { ...fresh, targets: fresh.targets.length ? fresh.targets : before?.targets ?? [], logs: fresh.logs ?? before?.logs ?? null };
  if (at === -1) list.push(card);
  else list[at] = card;
  state.snapshot = { ...state.snapshot, resources: list };
  state.pending.delete(key);
}

let checkRenderTimer = null;
/** Cards arrive one at a time: the window is redrawn at most every 80 ms, and not while you're renaming something. */
function scheduleCheckRender() {
  if (checkRenderTimer) return;
  checkRenderTimer = setTimeout(() => {
    checkRenderTimer = null;
    if (state.source !== 'azure' || state.renaming) return;
    renderLayout();
  }, 80);
}

function isPending(r) {
  return state.pending.has(r.id.toLowerCase());
}

/** A small loader in place of a card's status dot while it's being read. */
function loader(label = 'Checking…') {
  return h('span', { class: 'spinner small loader', role: 'img', 'aria-label': label, title: label });
}

/** Everything that belongs to one account, cleared when you switch to another. */
function showTenant(id) {
  state.tenantId = id;
  state.subscription = id ? savedSubscription(id) : null;
  state.snapshot = null;
  state.fromCache = false;
  state.live = false;
  state.pending = new Set();
  state.selectedId = null;
  state.error = null;
  state.running = {};
  state.renaming = null;
  if (state.view !== 'watch') state.view = 'resources';
  state.logs = freshLogs();
  state.flow = freshFlow();
  state.identity = {};
  state.watch = { only: false, rules: [] };
  state.watchFind = freshWatchFind();
  api.setAttention(0);
  if (id) loadWatch(id);
}

async function chooseTenant(id) {
  remember(TENANT_KEY, id);
  showTenant(id);
  render();
  runCheck();
  // Last time's cards for this account, while it's checked.
  try {
    const cached = await api.cachedCheck(id);
    if (cached?.resources && state.tenantId === id && !state.snapshot) {
      showFromCache(cached);
      render();
    }
  } catch (e) {
    console.error(e);
  }
}

function readableSources() {
  return (state.snapshot?.logSources ?? []).filter((s) => s.readable);
}

/** Opens Log Search, optionally for one app ({ sourceId, role }), and searches. */
function openLogs(preset) {
  // Log Search only searches sources a check found in this session.
  if (!state.live) {
    toast(state.checking ? 'Log Search opens once this check has finished.' : 'Log Search opens once Lamplighter has checked this account.');
    return;
  }
  const previous = state.logs;
  state.view = 'logs';
  state.renaming = null;
  if (preset) {
    state.logs = { ...freshLogs(), range: previous.range, kinds: previous.kinds, errorsOnly: previous.errorsOnly, sourceId: preset.sourceId, role: preset.role ?? '', kql: previous.kql };
  } else if (!previous.sourceId) {
    state.logs = { ...previous, sourceId: readableSources()[0]?.id ?? null };
  }
  renderLayout();
  if (state.logs.sourceId && (preset || !state.logs.result)) runSearch();
}

async function runSearch() {
  const logs = state.logs;
  if (!logs.sourceId) return;
  const seq = ++searchSeq;
  logs.loading = true;
  logs.error = null;
  renderLayout();
  try {
    const result = await api.searchLogs(state.tenantId, logs.sourceId, filterChoices());
    if (seq !== searchSeq) return;
    logs.result = result;
    logs.expanded = new Set();
    logs.searchedAt = new Date().toISOString();
  } catch (e) {
    if (seq === searchSeq) logs.error = asError(e);
  } finally {
    if (seq === searchSeq) {
      logs.loading = false;
      renderLayout();
    }
  }
}

/** What the filters ask for, as the search (and the KQL starter) take it. */
function filterChoices() {
  const logs = state.logs;
  return {
    kinds: logs.kinds,
    errorsOnly: logs.errorsOnly,
    range: logs.range,
    text: logs.text.trim() || null,
    role: logs.role || null,
    operationId: logs.operationId,
  };
}

function setLogMode(mode) {
  const logs = state.logs;
  if (logs.mode === mode) return;
  logs.mode = mode;
  renderLayout();
  if (mode === 'kql') {
    if (!logs.kql.text.trim()) startFromFilters();
    else document.getElementById('kql-text')?.focus();
  } else if (logs.sourceId && !logs.result) {
    runSearch();
  }
}

/** Fills the editor with a readable query for the filters' choices, and their time range. */
async function startFromFilters() {
  const kql = state.logs.kql;
  if (kql.text.trim() && kql.text !== kql.starter && !(await confirmDialog({
    title: 'Replace your query?',
    body: 'The editor gets a new query from the filters. The one in it now isn’t kept anywhere.',
    button: 'Replace',
  }))) return;
  let text;
  try {
    text = await api.kqlStarter(filterChoices());
  } catch (e) {
    toast(errorText(asError(e)));
    return;
  }
  Object.assign(kql, { text, starter: text, range: state.logs.range });
  renderLayout();
  const el = document.getElementById('kql-text');
  el?.focus();
  el?.setSelectionRange(0, 0);
}

async function runKql() {
  const logs = state.logs;
  const kql = logs.kql;
  if (!logs.sourceId || !kql.text.trim()) return;
  const seq = ++kqlSeq;
  kql.loading = true;
  kql.error = null;
  renderLayout();
  try {
    const result = await api.runKql(state.tenantId, logs.sourceId, kql.text, kql.range);
    if (seq !== kqlSeq) return;
    kql.result = result;
    kql.open = new Set();
    kql.ranAt = new Date().toISOString();
  } catch (e) {
    if (seq === kqlSeq) kql.error = asError(e);
  } finally {
    if (seq === kqlSeq) {
      kql.loading = false;
      renderLayout();
    }
  }
}

/** Selects the word Azure pointed at (line and column are 1-based). */
function goToProblem({ line, column }) {
  const el = document.getElementById('kql-text');
  if (!el || !line) return;
  const lines = el.value.split('\n');
  const start = lines.slice(0, line - 1).reduce((n, l) => n + l.length + 1, 0);
  const at = Math.min(start + Math.max(0, (column ?? 1) - 1), el.value.length);
  const word = /^[\w.]*/.exec(el.value.slice(at))[0].length;
  el.focus();
  el.setSelectionRange(at, at + word);
}

/** All four types are on when `kinds` is empty. Turning off the last one isn't allowed. */
function toggleKind(kind) {
  const all = LOG_KINDS.map(([k]) => k);
  const on = state.logs.kinds.length ? state.logs.kinds : all;
  let next = on.includes(kind) ? on.filter((k) => k !== kind) : [...on, kind];
  if (next.length === 0) return false;
  if (next.length === all.length) next = [];
  state.logs.kinds = next;
  return true;
}

function select(id) {
  if (state.selectedId === id) return;
  state.selectedId = id;
  state.renaming = null;
  const r = resources().find((x) => x.id === id);
  const q = state.search.trim().toLowerCase();
  state.vaultFilter = r && matchingItems(r, q).length ? state.search.trim() : '';
  resetDetailScroll = true;
  renderLayout();
}

async function open(resource, link) {
  try {
    // B2C app registrations open in their own directory.
    await api.openLink(resource.tenantId ?? state.tenantId, resource, link);
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

/** Restart, stop or start a site or slot: ask, send, then check again once Azure has caught up. */
async function runAction(target, action, label) {
  const spec = ACTIONS[action];
  if (!spec || state.running[target.id]) return;
  if (spec.confirm && !(await confirmDialog(spec.confirm(label)))) return;
  state.running[target.id] = action;
  renderLayout();
  try {
    await api.siteAction(state.tenantId, target.id, action);
    ownActions.set(target.id.toLowerCase(), Date.now());
    toast(`${spec.sent} ${label}. Lamplighter checks again in a few seconds.`);
    clearTimeout(recheckTimer);
    recheckTimer = setTimeout(() => runCheck(), RECHECK_AFTER_MS);
  } catch (e) {
    delete state.running[target.id];
    renderLayout();
    toast(errorText(asError(e)));
  }
}

async function saveName(r, value) {
  const name = value.trim();
  try {
    state.nicknames = await api.setNickname(r.id, name || null);
    state.renaming = null;
    render();
    toast(name && name !== r.name ? `Renamed to “${name}” on this computer` : `Back to its Azure name, ${r.name}`);
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

// ---------- Toolbar ----------

/** The toolbar's search box. Built fresh with each redraw; the redraw keeps the one on screen, focus and all. */
function searchBox(label, placeholder) {
  return h('div', { class: 'search' },
    icon('search', 14),
    h('label', { class: 'sr-only', for: 'search' }, label),
    h('input', {
      id: 'search',
      type: 'search',
      placeholder,
      autocomplete: 'off',
      spellcheck: 'false',
      value: state.search,
      onInput: (e) => {
        state.search = e.target.value;
        renderLayout();
      },
      onKeydown: (e) => {
        if (e.key === 'Escape' && e.target.value) {
          e.preventDefault();
          e.target.value = '';
          state.search = '';
          renderLayout();
        }
      },
    }),
    h('button', { type: 'button', class: 'kbd-chip', title: 'Go to anything: resources, views, accounts and commands', 'aria-label': `Quick jump (${shortcut('K')})`, onClick: () => openPalette() },
      h('kbd', {}, shortcut('K'))));
}

const isSearching = () => document.activeElement?.id === 'search';

function sourceTabs() {
  if (!localShown()) return null;
  const attention = resources().filter(needsAttention).length;
  const down = resources().some((r) => r.level === 'error');
  const tab = (id, label, glyph, extra) =>
    h('button', {
      type: 'button',
      class: 'segment',
      'aria-pressed': String(state.source === id),
      onClick: () => {
        if (state.source === id) return;
        state.source = id;
        render();
      },
    }, icon(glyph, 15), label, extra);
  const pill = (n, red) => (n > 0 ? h('span', { class: `pill${red ? ' error' : ''}`, 'aria-label': needAttention(n) }, String(n)) : null);
  const healths = Object.values(local.health);
  const localAttention = healths.filter((x) => x.level === 'warning' || x.level === 'error').length;
  // Azure first; your own SSH servers second.
  return h('nav', { class: 'segmented', 'aria-label': 'Source' },
    tab('azure', 'Azure', 'cloud', pill(attention, down)),
    tab('local', 'Local', 'server', pill(localAttention, healths.some((x) => x.level === 'error'))),
  );
}

function tenantPicker() {
  if (state.tenants.length === 0) return null;
  const current = currentTenant();
  const tip = current?.account ? `Azure account, signed in as ${current.account} (from az login)` : 'Azure account (from az login)';
  return menuButton({
    id: 'tenant',
    className: 'select picker-btn',
    ariaLabel: `Azure account: ${current?.name ?? 'none'}`,
    tip,
    focusOnOpen: 'checked',
    label: [h('span', { class: 'picker-text' }, current?.name ?? 'Choose an account'), icon('chevronDown', 12)],
    items: [
      { heading: 'Azure accounts' },
      ...state.tenants.map((t) => ({
        label: t.name,
        sub: [plural(t.subscriptions.length, 'subscription', 'subscriptions'), t.account].filter(Boolean).join(' · '),
        checked: t.id === state.tenantId,
        onSelect: () => { if (t.id !== state.tenantId) chooseTenant(t.id); },
      })),
    ],
  });
}

/** Shows one subscription in the tenant, or all of them. Only there when the tenant has more than one. */
function subscriptionPicker() {
  if (!hasManySubscriptions()) return null;
  const current = chosenSubscription() ?? '';
  const choice = (id, label, items) => {
    const attention = items.filter(needsAttention).length;
    return {
      id,
      label,
      count: state.snapshot ? items.length : null,
      badge: state.snapshot && attention ? String(attention) : null,
      badgeLevel: items.some((r) => r.level === 'error') ? 'error' : null,
      hint: state.snapshot ? `${plural(items.length, 'resource', 'resources')}${attention ? `, ${needAttention(attention)}` : ''}` : null,
    };
  };
  const choices = [
    choice('', 'All subscriptions', resources()),
    ...subscriptionGroups().map((g) => choice(g.id, g.id === TENANT_WIDE ? 'Tenant-wide (app registrations)' : g.name, g.items)),
  ];
  const shown = choices.find((c) => c.id === current) ?? choices[0];
  return menuButton({
    id: 'subscription',
    className: 'select picker-btn subscription-select',
    ariaLabel: `Subscription: ${shown.label}`,
    tip: `${shown.label}${shown.hint ? ` · ${shown.hint}` : ''}\nShow one subscription in this tenant, or all of them.`,
    focusOnOpen: 'checked',
    label: [h('span', { class: 'picker-text' }, shown.label),
      shown.badge ? h('span', { class: `pill${shown.badgeLevel === 'error' ? ' error' : ''}` }, shown.badge) : null,
      icon('chevronDown', 12)],
    items: [
      choices[0],
      'separator',
      ...choices.slice(1),
    ].map((c) => (c === 'separator' ? c : { ...c, checked: c.id === current, onSelect: () => chooseSubscription(c.id) })),
  });
}

function renderToolbar() {
  const azure = state.source === 'azure';
  return h('header', { class: 'toolbar' },
    h('div', { class: 'brand' }, h('span', { class: 'brand-mark' }, icon('lighthouse', 17, 1.8)), h('span', { class: 'brand-name' }, 'Lamplighter')),
    h('div', { class: 'toolbar-centre' }, sourceTabs()),
    azure
      ? h('div', { class: 'toolbar-end' },
          tenantPicker(),
          subscriptionPicker(),
          searchBox('Search resources', state.kind === 'keyVault' ? 'Search vaults, secrets, keys…' : 'Search resources…'),
          h('button', { type: 'button', class: 'tool-btn', disabled: state.checking || !state.tenantId, onClick: () => runCheck({ fresh: true }), title: 'Check every resource now' },
            state.checking ? h('span', { class: 'spinner small', 'aria-hidden': 'true' }) : icon('stethoscope', 16),
            state.checking ? 'Checking…' : 'Check All'),
          appearancePicker(),
          settingsButton())
      : h('div', { class: 'toolbar-end' },
          searchBox('Search servers', 'Search servers…'),
          h('button', { type: 'button', class: 'tool-btn', disabled: local.checking.size > 0 || !local.servers.length, onClick: () => checkAllServers(), title: 'Check every server now' },
            local.checking.size ? h('span', { class: 'spinner small', 'aria-hidden': 'true' }) : icon('stethoscope', 16),
            local.checking.size ? `Checking ${local.checking.size}…` : 'Check All'),
          appearancePicker(),
          settingsButton()),
  );
}

// ---------- Sidebar ----------

/** A sidebar row. In a narrow window only its icon shows (with the count on it), so the label
 *  becomes its tooltip. */
function sideRow({ label, count, glyph, current, onClick }) {
  return h('li', {},
    h('button', {
      type: 'button', class: 'side-row', 'aria-current': current ? 'true' : null, onClick,
      'data-tip': count == null ? label : `${label} · ${count}`, 'data-tip-narrow': true, 'data-tip-side': 'right',
    },
    h('span', { class: 'side-icon' }, glyph), h('span', { class: 'side-label' }, label), count == null ? null : h('span', { class: 'count' }, String(count))));
}

function sidebar() {
  const all = inScope();
  const statusRows = STATUSES.map(([id, label]) =>
    sideRow({
      label,
      count: id === 'all' ? all.length : all.filter((r) => r.level === id).length,
      glyph: id === 'all' ? icon('grid', 16) : dot(id),
      current: state.view === 'resources' && state.status === id && !state.kind,
      onClick: () => {
        state.view = 'resources';
        state.status = id;
        state.kind = null;
        selectionInView();
        renderLayout();
      },
    }));
  const kindRows = KINDS.filter(([id]) => all.some((r) => r.kind === id)).map(([id, label]) =>
    sideRow({
      label,
      count: all.filter((r) => r.kind === id).length,
      glyph: kindIcon(id, 16),
      current: state.view === 'resources' && state.kind === id,
      onClick: () => {
        state.kind = state.view === 'resources' && state.kind === id ? null : id;
        state.view = 'resources';
        state.status = 'all';
        selectionInView();
        renderLayout();
      },
    }));
  const sources = state.snapshot?.logSources ?? [];
  const toolRows = [
    sources.length ? sideRow({ label: 'Log Search', count: readableSources().length, glyph: icon('logs', 16), current: state.view === 'logs' || state.view === 'flow', onClick: () => openLogs() }) : null,
    state.tenantId ? sideRow({ label: 'Watch List', count: state.watch.rules.length || null, glyph: icon('eye', 16), current: state.view === 'watch', onClick: () => openWatch() }) : null,
  ].filter(Boolean);

  const signedIn = state.tenants.length > 0;
  const notes = state.snapshot?.notes ?? [];
  const account = currentTenant()?.account;
  const footer = h('div', {
    class: 'side-footer', 'data-tip-narrow': true, 'data-tip-side': 'right',
    'data-tip': [signedIn ? (account ? `Signed in as ${account}` : 'Signed in with Azure CLI') : 'Not signed in', checkedLabel(), notes.length ? `${plural(notes.length, 'part', 'parts')} couldn’t be read` : ''].filter(Boolean).join('\n'),
  },
    h('span', { class: signedIn ? 'ok' : 'bad' }, icon(signedIn ? 'cloudCheck' : 'cloudOff', 15)),
    h('div', {},
      signedIn ? accountLine() : h('strong', {}, 'Not signed in'),
      h('span', { id: 'checked-label' }, checkedLabel()),
      notes.length ? h('span', { class: 'notes', title: notes.join('\n') }, plural(notes.length, 'part', 'parts') + ' couldn’t be read') : null),
  );

  return h('aside', { class: 'sidebar' },
    h('nav', { 'aria-label': 'Status' }, h('ul', { class: 'side-list' }, statusRows)),
    kindRows.length ? h('nav', { 'aria-labelledby': 'types-heading' }, h('h2', { id: 'types-heading', class: 'side-heading' }, 'Types'), h('ul', { class: 'side-list' }, kindRows)) : null,
    toolRows.length ? h('nav', { 'aria-labelledby': 'tools-heading' }, h('h2', { id: 'tools-heading', class: 'side-heading' }, 'Tools'), h('ul', { class: 'side-list' }, toolRows)) : null,
    h('div', { class: 'side-spacer' }),
    h('div', { class: 'side-bottom' }, sideUpdate(), footer),
  );
}

/** Whose access the window is showing: the account `az login` signed in with for this tenant. */
function accountLine() {
  const tenant = state.tenants.find((t) => t.id === state.tenantId);
  const account = tenant?.account;
  const switchHint = 'Lamplighter shows what this account can see in Azure. To use a different account, run “az logout”, then “az login”, then Check All.';
  if (!account) return h('strong', { title: switchHint }, 'Signed in with Azure CLI');
  const who = tenant.accountType === 'servicePrincipal' ? `app ${account}` : account;
  return h('strong', { class: 'account', title: switchHint }, 'Signed in as ', h('span', { class: 'account-name' }, who));
}

function checkedLabel() {
  if (state.checking) return state.pending.size && state.snapshot ? `Checking… ${state.pending.size} to go` : 'Checking…';
  if (!state.snapshot) return `Checks every ${CHECK_EVERY_MINUTES} min`;
  return `Checked ${ago(state.snapshot.checkedAt)} · every ${CHECK_EVERY_MINUTES} min`;
}

// ---------- Buttons ----------

/** In-app Log Search for one app. */
function logsButton(r, className, label) {
  // No role: Azure links the app to this resource, but its telemetry there goes by another name.
  const source = state.snapshot?.logSources?.find((s) => s.id === r.logs.sourceId);
  return h('button', {
    type: 'button',
    class: className,
    title: r.logs.role
      ? `Search ${r.logs.role}’s logs in Application Insights`
      : `Search every app’s logs in ${source ? source.name : 'the Application Insights resource'}, which Azure links ${nameOf(r)} to`,
    onClick: (e) => {
      e.stopPropagation();
      openLogs({ sourceId: r.logs.sourceId, role: r.logs.role });
    },
  }, icon('logs', 16), label);
}

function linkButton(resource, link, className, labelOverride) {
  const [defaultLabel, glyph] = LINKS[link] ?? ['Open', 'portal'];
  const label = labelOverride ?? defaultLabel;
  const title = link === 'site'
    ? `Open ${resource.address} in your browser`
    : link === 'credentials'
      ? 'Open Certificates & secrets in the Azure portal'
      : link === 'diagnose'
        ? 'Open Diagnose and solve problems in the Azure portal'
        : `Open in the Azure portal: ${label}`;
  return h('button', {
    type: 'button',
    class: className,
    title,
    disabled: !api.isApp,
    onClick: (e) => {
      e.stopPropagation();
      open(resource, link);
    },
  }, icon(glyph, 16), label);
}

/** `target` is anything with an id: a card's resource, or a slot/plan row. */
function actionButton(target, action, label, className) {
  const spec = ACTIONS[action];
  const busy = Boolean(state.running[target.id]);
  // Restart and the rest work once this session's check has listed what can be restarted.
  const waiting = state.fromCache;
  return h('button', {
    type: 'button',
    class: `${className}${action === 'stop' ? ' caution' : ''}`,
    title: waiting ? `${spec.label} works once Lamplighter has checked again` : `${spec.label} ${label}`,
    'aria-label': `${spec.label} ${label}`,
    disabled: busy || waiting,
    onClick: (e) => {
      e.stopPropagation();
      runAction(target, action, label);
    },
  }, icon(spec.glyph, className === 'row-btn' ? 13 : 16), spec.label);
}

/** Cards show three buttons: Restart (or Start), then the links; Stop lives in the detail panel. */
function cardButtons(r) {
  const actions = r.actions.filter((a) => a !== 'stop').slice(0, 1).map((a) => actionButton(r, a, nameOf(r), 'card-btn'));
  // "Logs" on a card searches in-app when the app's telemetry was found, else opens the portal's log stream.
  // Something wrong: Diagnose (and solve problems) comes before Portal, so it makes the card.
  const order = needsAttention(r) && r.links.includes('diagnose')
    ? r.links.filter((l) => l !== 'diagnose').flatMap((l) => (l === 'portal' ? ['diagnose', 'portal'] : [l]))
    : r.links;
  const links = order
    .filter((l) => !(actions.length && l === 'site'))
    .map((l) => (l === 'logStream' ? (r.logs ? logsButton(r, 'card-btn', 'Logs') : linkButton(r, l, 'card-btn', 'Logs')) : linkButton(r, l, 'card-btn')));
  return [...actions, ...links].slice(0, 3);
}

// ---------- Grid ----------

function stat(st) {
  return h('div', { class: 'stat' }, h('span', { class: 'stat-label' }, st.label), h('span', { class: `stat-value ${st.level}` }, st.value));
}

// Rings: the used part and the rest are two arcs with a 2px gap between them and softly rounded
// corners. Each arc is drawn inset by the corner radius, then stroked in its own colour with round
// joins, which grows it back to full size with exactly that rounding.
const RING = { outer: 17.6, inner: 13.2 };

function ringPoint(r, angle) {
  return `${(18 + r * Math.sin(angle)).toFixed(3)} ${(18 - r * Math.cos(angle)).toFixed(3)}`;
}

/** One rounded arc of the ring, clockwise from `from` to `to` (radians, 0 at the top). A short arc
 *  gets smaller corners, so it never spills past its ends into the gap. */
function ringArc(from, to, cornerWanted, className) {
  const mid = (RING.outer + RING.inner) / 2;
  const corner = Math.min(cornerWanted, ((to - from) * mid) / 2 - 0.001);
  const inset = corner / mid;
  const a0 = from + inset;
  const a1 = Math.max(a0 + 0.001, to - inset);
  const ro = RING.outer - corner;
  const ri = RING.inner + corner;
  const large = a1 - a0 > Math.PI ? 1 : 0;
  const d = `M ${ringPoint(ro, a0)} A ${ro} ${ro} 0 ${large} 1 ${ringPoint(ro, a1)} L ${ringPoint(ri, a1)} A ${ri} ${ri} 0 ${large} 0 ${ringPoint(ri, a0)} Z`;
  return s('path', { class: className, d, 'stroke-width': (corner * 2).toFixed(3), 'stroke-linejoin': 'round' });
}

function ringSvg(percent, level, size) {
  const p = Math.min(100, Math.max(0, percent));
  const unit = 36 / size; // viewBox units per screen pixel
  const mid = (RING.outer + RING.inner) / 2;
  const gap = (2 * unit) / mid; // a 2px gap, as an angle
  const corner = Math.min((size >= 60 ? 2.5 : 1.25) * unit, (RING.outer - RING.inner) * 0.4);
  const full = (className) => s('circle', { class: className, cx: 18, cy: 18, r: mid, 'stroke-width': RING.outer - RING.inner });
  // Each part is at least 1.5px long, so 1% and 99% still show both.
  const least = (1.5 * unit) / mid;
  const room = 2 * Math.PI - 2 * gap;
  const usedSpan = Math.min(room - least, Math.max(least, (p / 100) * 2 * Math.PI - gap));
  let parts;
  if (p <= 0) parts = [full('ring-rest whole')];
  else if (p >= 100) parts = [full('ring-used whole')];
  else {
    parts = [
      ringArc(gap / 2, gap / 2 + usedSpan, corner, 'ring-used'),
      ringArc(gap / 2 + usedSpan + gap, 2 * Math.PI - gap / 2, corner, 'ring-rest'),
    ];
  }
  return s('svg', { class: `ring ${level}`, width: size, height: size, viewBox: '0 0 36 36', 'aria-hidden': 'true', focusable: 'false' }, parts);
}

function smallRing(ring) {
  return h('div', { class: 'ring-item', title: ring.detail },
    ringSvg(ring.percent, ring.level, 34),
    h('div', { class: 'ring-text' }, h('span', { class: 'ring-label' }, ring.label), h('span', { class: 'ring-value-text' }, `${ring.percent}%`)));
}

function card(r) {
  const selected = r.id === state.selectedId;
  const nickname = nicknameFor(r.id);
  const running = state.running[r.id];
  const loading = isPending(r);
  let metrics;
  if (r.rings.length) metrics = r.rings.slice(0, 2).map(smallRing);
  else if (r.stats.length) metrics = r.stats.slice(0, 2).map(stat);
  else if (r.kind === 'other') metrics = h('span', { class: 'muted' }, 'Resource Health only');
  else metrics = h('span', { class: 'muted' }, r.kind === 'certificate' ? 'Not used by any app' : r.note ? 'Expiry dates not read' : 'Resource Health only, for now');
  return h('article', { class: `card${selected ? ' selected' : ''}${loading ? ' loading' : ''}`, 'data-key': `card:${r.id.toLowerCase()}`, 'aria-busy': loading ? 'true' : null, onClick: () => select(r.id) },
    h('div', { class: 'card-head' },
      h('span', { class: 'glyph' }, kindIcon(r.kind, 30, 1.7)),
      h('div', { class: 'card-title' },
        h('h3', {}, h('button', { type: 'button', class: 'name-btn', 'aria-pressed': String(selected), title: nickname ? `${nickname} (Azure name: ${r.name})` : r.name }, nameOf(r))),
        h('p', { class: 'card-sub', title: r.subtitle }, r.subtitle)),
      loading ? loader(`Checking ${nameOf(r)}…`) : dot(r.level)),
    h('p', { class: `status-line ${running ? 'running' : r.level}`, title: r.statusText }, running ? ACTIONS[running].running : r.statusText),
    itemMatchLine(r),
    h('div', { class: 'metrics' }, metrics),
    h('div', { class: 'card-actions' }, cardButtons(r)),
  );
}

function cardsClass() {
  return state.layout === 'list' ? 'cards list' : 'cards';
}

// Keyboard: the cards are one stop in the Tab order (the selected card, or the first), and the
// arrow keys move between them, selecting as they go. Home and End go to the first and last.

const CARDS_HINT = 'cards-hint';

function cardsHint() {
  return h('p', { id: CARDS_HINT, class: 'sr-only' }, 'Use the arrow keys to move between cards.');
}

/** Gives the selected card (or the first) the area's only Tab stops; returns the area. */
function roving(area) {
  const cards = [...area.querySelectorAll('.card')];
  const stop = cards.find((c) => c.classList.contains('selected')) ?? cards[0];
  for (const c of cards) {
    const on = c === stop;
    for (const b of c.querySelectorAll('button')) b.setAttribute('tabindex', on ? '0' : '-1');
    const name = c.querySelector('.name-btn');
    if (name && on) name.setAttribute('aria-describedby', CARDS_HINT);
  }
  return area;
}

/** The card above or below: the nearest row that way, then the card closest across. */
function cardInColumn(cards, from, dir) {
  const a = from.getBoundingClientRect();
  const across = a.left + a.width / 2;
  let rowTop = null;
  for (const c of cards) {
    const top = c.getBoundingClientRect().top;
    if (dir > 0 ? top > a.top + 2 : top < a.top - 2) {
      if (rowTop == null || (dir > 0 ? top < rowTop : top > rowTop)) rowTop = top;
    }
  }
  if (rowTop == null) return null;
  let best = null;
  let bestGap = Infinity;
  for (const c of cards) {
    const b = c.getBoundingClientRect();
    if (Math.abs(b.top - rowTop) > 4) continue;
    const gap = Math.abs(b.left + b.width / 2 - across);
    if (gap < bestGap) {
      best = c;
      bestGap = gap;
    }
  }
  return best;
}

function cardKeys(e) {
  if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  if (!e.target.classList?.contains('name-btn')) return;
  const from = e.target.closest('.card');
  const cards = [...e.currentTarget.querySelectorAll('.card')];
  const i = cards.indexOf(from);
  if (i < 0) return;
  let to;
  if (e.key === 'ArrowLeft') to = cards[i - 1];
  else if (e.key === 'ArrowRight') to = cards[i + 1];
  else if (e.key === 'ArrowUp') to = cardInColumn(cards, from, -1);
  else if (e.key === 'ArrowDown') to = cardInColumn(cards, from, 1);
  else if (e.key === 'Home') to = cards[0];
  else if (e.key === 'End') to = cards.at(-1);
  else return;
  e.preventDefault();
  if (!to || to === from) return;
  to.click();
  // The redraw keeps each card's element, so `to` is still the one on screen.
  to.querySelector('.name-btn')?.focus({ preventScroll: true });
  to.scrollIntoView({ block: 'nearest', behavior: motionOk() ? 'smooth' : 'auto' });
}

// Motion: cards that move slide from where they were, new ones fade in, and a card's dot pops in
// when its check comes back. Nothing moves with Reduce Motion on, or with very many cards.

const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const motionOk = () => !reducedMotion.matches;
const MOTION_MAX_CARDS = 300;
/** Set for one redraw when the cards change shape (Grid ↔ Card list): they just appear in place. */
let stillCards = false;

function cardBoxes() {
  if (!layoutEl || !motionOk()) return null;
  const cards = layoutEl.querySelectorAll('.grid-area .card[data-key]');
  if (cards.length > MOTION_MAX_CARDS) return null;
  const boxes = new Map();
  for (const c of cards) boxes.set(c.dataset.key, { rect: c.getBoundingClientRect(), loading: c.classList.contains('loading') });
  return boxes;
}

function animateCards(before) {
  const area = layoutEl?.querySelector('.grid-area');
  if (!before || !area) return;
  const cards = area.querySelectorAll('.card[data-key]');
  if (cards.length > MOTION_MAX_CARDS) return;
  const view = area.getBoundingClientRect();
  const seen = (r) => r.bottom > view.top && r.top < view.bottom;
  let entering = 0;
  for (const c of cards) {
    for (const a of c.getAnimations()) if (a.id === 'card-move') a.cancel();
    const was = before.get(c.dataset.key);
    const now = c.getBoundingClientRect();
    if (!was) {
      if (seen(now) && entering < 40) {
        c.animate([{ opacity: 0, transform: 'translateY(6px)' }, { opacity: 1, transform: 'none' }],
          { id: 'card-move', duration: 220, delay: entering * 14, easing: 'ease-out', fill: 'backwards' });
        entering += 1;
      }
      continue;
    }
    const dx = was.rect.left - now.left;
    const dy = was.rect.top - now.top;
    if ((Math.abs(dx) > 1 || Math.abs(dy) > 1) && (seen(now) || seen(was.rect))) {
      c.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }],
        { id: 'card-move', duration: 300, easing: 'cubic-bezier(0.2, 0, 0, 1)' });
    }
    if (was.loading && !c.classList.contains('loading') && seen(now)) {
      c.querySelector('.card-head > .dot')?.animate(
        [{ scale: 0.2, opacity: 0 }, { scale: 1.35, opacity: 1, offset: 0.6 }, { scale: 1 }],
        { duration: 380, easing: 'ease-out' });
    }
  }
}

/** Grid or Card list, as a small segmented control. */
function layoutSwitch() {
  return h('div', { class: 'segmented small', role: 'group', 'aria-label': 'Layout' },
    LAYOUTS.map(([id, label, glyph]) => h('button', {
      type: 'button',
      class: 'segment',
      'aria-pressed': String(state.layout === id),
      onClick: () => {
        if (state.layout === id) return;
        state.layout = id;
        remember(LAYOUT_KEY, id);
        stillCards = true;
        renderLayout();
      },
    }, icon(glyph, 15), label)));
}

/** All subscriptions: one heading per subscription, each with its own cards, problems first within it. */
function subscriptionSections(list) {
  const groups = subscriptionGroups(list).filter((g) => g.items.length);
  return h('div', { class: 'sub-sections' }, groups.map((g, i) => {
    const attention = g.items.filter(needsAttention).length;
    const down = g.items.some((r) => r.level === 'error');
    return h('section', { class: 'sub-section', 'data-key': `sub:${g.id}`, 'aria-labelledby': `sub-heading-${i}` },
      h('div', { class: 'sub-head' },
        h('h2', { id: `sub-heading-${i}` }, g.name),
        h('span', { class: 'sub-meta' },
          plural(g.items.length, 'resource', 'resources'),
          attention ? h('span', { class: `pill${down ? ' error' : ''}` }, needAttention(attention)) : null),
        h('button', { type: 'button', class: 'link-btn', title: `Show only ${g.name}`, onClick: () => chooseSubscription(g.id) }, 'Show only this')),
      h('div', { class: cardsClass() }, g.items.map(card)));
  }));
}

/** On a vault's card while searching: which of its items matched. */
function itemMatchLine(r) {
  const q = state.search.trim().toLowerCase();
  const hits = matchingItems(r, q);
  if (!hits.length) return null;
  const names = hits.slice(0, 3).map((i) => i.name).join(', ');
  const more = hits.length > 3 ? ` +${hits.length - 3} more` : '';
  return h('p', { class: 'match-line', title: hits.map((i) => i.name).join('\n') },
    icon('search', 12), `${plural(hits.length, 'match', 'matches')}: ${names}${more}`);
}

/** A centred message. `glyph` is an icon name, a picture (a node), or null for a spinner. */
function empty(glyph, title, text, action) {
  const art = glyph instanceof Node ? glyph : glyph ? icon(glyph, 40, 1.5) : h('div', { class: 'spinner', 'aria-hidden': 'true' });
  return h('div', { class: 'empty' }, art, h('h2', {}, title), text ? h('p', {}, text) : null, action);
}

function notice(err, prefix) {
  return h('div', { class: 'notice', role: 'alert' }, icon('alert', 16),
    h('div', {}, h('p', {}, prefix ? `${prefix} ${err.message}` : err.message), err.ref ? h('p', {}, `Reference: ${err.ref}`) : null));
}

function gridArea() {
  const list = visible();
  const kindLabel = KINDS.find(([id]) => id === state.kind)?.[1];
  const title = kindLabel ?? STATUSES.find(([id]) => id === state.status)?.[1] ?? 'All Resources';
  const subs = state.snapshot?.subscriptionCount ?? 0;
  const chosen = chosenSubscription();
  const where = chosen === TENANT_WIDE
    ? 'the tenant itself'
    : chosen ? subscriptionName(chosen) : plural(subs, 'subscription', 'subscriptions');

  let content;
  if (!state.snapshot && state.error) {
    content = empty('cloudOff', 'Couldn’t check Azure', `${state.error.message}${state.error.ref ? ` Reference: ${state.error.ref}.` : ''}`,
      h('button', { type: 'button', class: 'primary-btn', onClick: () => runCheck({ fresh: true }) }, 'Try Again'));
  } else if (!state.snapshot) {
    content = empty(lighthouse(), state.checking ? 'Checking Azure…' : 'Loading…', state.checking ? 'Listing resources and reading their health. This takes a few seconds.' : null);
  } else if (list.length === 0) {
    content = state.search
      ? empty('search', 'No matches', `Nothing matches “${state.search}”.`)
      : resources().length
        ? empty('check', 'Nothing here', 'No resources match this filter.')
        : state.watch.only
          ? empty('eye', 'Nothing on your watch list was found', 'Lamplighter checks only what’s on your watch list in this account. Add resource groups, types or resources to it.',
              h('button', { type: 'button', class: 'primary-btn', onClick: () => openWatch() }, 'Open Watch List'))
          : empty('check', 'No resources found', 'This account can’t see any of the resource types Lamplighter checks. Add other types from the watch list.',
              h('button', { type: 'button', class: 'secondary-btn', onClick: () => openWatch() }, 'Open Watch List'));
  } else if (!chosen && hasManySubscriptions()) {
    content = subscriptionSections(list);
  } else {
    content = h('div', { class: cardsClass() }, list.map(card));
  }

  return roving(h('main', { class: 'grid-area', 'data-key': 'view:resources', onKeydown: cardKeys },
    h('div', { class: 'grid-head' },
      h('div', {},
        h('h1', {}, title),
        state.snapshot ? h('p', {}, `${plural(list.length, 'resource', 'resources')} in ${where} · ${state.watch.only ? 'your watch list only · ' : ''}problems first`) : null),
      h('div', { class: 'grid-tools' },
        chosen ? h('button', { type: 'button', class: 'link-btn', onClick: () => chooseSubscription(null) }, 'Show all subscriptions') : null,
        state.snapshot ? layoutSwitch() : null)),
    cardsHint(),
    state.snapshot && state.error ? notice(state.error, state.fromCache ? 'These are the cards from last time: the check failed.' : 'The last check failed.') : null,
    content,
  ));
}

// ---------- Detail panel ----------

function surface(title, aside, ...body) {
  return h('section', { class: 'surface' }, h('div', { class: 'surface-head' }, h('h3', {}, title), aside ? h('span', {}, aside) : null), body);
}

function copyButton(text, label = 'Copy address') {
  return h('button', {
    type: 'button',
    class: 'icon-btn',
    'aria-label': label,
    title: label,
    onClick: async () => {
      try {
        await navigator.clipboard.writeText(text);
        toast('Copied');
      } catch {
        toast('Couldn’t copy');
      }
    },
  }, icon('copy', 12));
}

function nameEditor(r) {
  const input = h('input', {
    id: 'rename-input',
    class: 'rename-input',
    type: 'text',
    value: nameOf(r),
    maxlength: '80',
    autocomplete: 'off',
    spellcheck: 'false',
    'aria-describedby': 'rename-hint',
    onKeydown: (e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        state.renaming = null;
        renderLayout();
      }
    },
  });
  setTimeout(() => {
    input.focus();
    input.select();
  }, 0);
  return h('form', {
    class: 'rename',
    onSubmit: (e) => {
      e.preventDefault();
      saveName(r, e.currentTarget.querySelector('#rename-input').value);
    },
  },
    h('label', { class: 'sr-only', for: 'rename-input' }, `Your name for ${r.name}`),
    h('div', { class: 'rename-row' },
      input,
      h('button', { type: 'submit', class: 'primary-btn small' }, 'Save'),
      h('button', { type: 'button', class: 'secondary-btn small', onClick: () => { state.renaming = null; renderLayout(); } }, 'Cancel')),
    h('p', { id: 'rename-hint', class: 'rename-hint' }, `Only on this computer; Azure still calls it ${r.name}. Leave it blank to go back to that.`));
}

function requestsSurface(r) {
  const max = Math.max(1, ...r.hourly.map((p) => p.requests));
  const total = r.hourly.reduce((n, p) => n + p.requests, 0);
  const errorHours = r.hourly.filter((p) => p.errors > 0).length;
  const fmt = (n) => (n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(Math.round(n)));
  const bars = h('div', {
    class: 'bars',
    role: 'img',
    'aria-label': `${fmt(total)} requests in the last 24 hours; server errors in ${plural(errorHours, 'hour', 'hours')}`,
  }, r.hourly.map((p, i) => {
    const ago = r.hourly.length - i;
    const when = ago === 1 ? 'The last hour' : `${ago}–${ago - 1} hours ago`;
    const what = `${Math.round(p.requests).toLocaleString()} ${Math.round(p.requests) === 1 ? 'request' : 'requests'}`;
    const errors = p.errors > 0 ? `\n${Math.round(p.errors).toLocaleString()} server ${Math.round(p.errors) === 1 ? 'error' : 'errors'} (5xx)` : '';
    // A column the height of the chart, so a short bar is as easy to point at as a tall one.
    return h('div', { class: 'bar-col', 'data-tip': `${when}\n${what}${errors}` },
      h('div', { class: `bar${p.errors > 0 ? ' err' : ''}`, style: { height: `${Math.max(3, (p.requests / max) * 100)}%` } }));
  }));
  return surface('Requests · last 24 hours', `${fmt(total)} requests`, bars,
    h('div', { class: 'bars-axis' },
      h('span', {}, '24 h ago'),
      h('span', { class: 'legend' }, h('span', {}, h('i', { class: 'swatch' }), 'Requests'), h('span', {}, h('i', { class: 'swatch err' }), 'Hours with 5xx')),
      h('span', {}, 'now')));
}

function targetsSurface(r) {
  const plan = r.kind === 'appServicePlan';
  const rows = r.targets.map((t) => {
    const label = targetLabel(t, plan);
    const fullLabel = targetLabel(t, true);
    const running = state.running[t.id];
    return h('li', { class: `target${t.slot && plan ? ' is-slot' : ''}` },
      dot(t.level),
      h('div', { class: 'target-text' },
        h('p', { class: 'target-name', title: t.slot ? fullLabel : label }, t.slot && plan ? `· ${t.slot}` : label),
        h('p', { class: `target-meta${running ? ' running' : ''}` }, running ? ACTIONS[running].running : t.statusText, t.address ? h('span', { class: 'mono' }, ` · ${t.address}`) : null)),
      h('div', { class: 'target-actions' }, t.actions.map((a) => actionButton(t, a, fullLabel, 'row-btn'))));
  });
  const slots = r.targets.filter((t) => t.slot).length;
  const apps = r.targets.length - slots;
  const aside = plan ? `${plural(apps, 'app', 'apps')}${slots ? `, ${plural(slots, 'slot', 'slots')}` : ''}` : plural(slots, 'slot', 'slots');
  // An app's settings are read with the person's own access, once this session has checked the account.
  const settings = plan ? null : h('div', { class: 'surface-actions' },
    h('button', {
      type: 'button',
      class: 'secondary-btn small',
      disabled: state.fromCache,
      title: state.fromCache ? 'Available once Lamplighter has checked this account again' : 'Setting names in production and each slot, side by side',
      onClick: () => openAppSettings(r),
    }, icon('rows', 13), 'App Settings…'));
  return surface(plan ? 'Apps on this plan' : 'Deployment slots', aside, h('ul', { class: 'targets' }, rows), settings);
}

// ---------- App settings, by name ----------

/** Where a setting's value comes from. The Rust side sends names and this, never values. */
const SETTING_SOURCE = {
  plain: ['Value', 'Value'],
  keyVault: ['Key Vault reference', 'Key Vault'],
  appConfig: ['App Configuration reference', 'App Config'],
};
const DB_TYPE = {
  SQLAzure: 'SQL Database', SQLServer: 'SQL Server', MySql: 'MySQL', PostgreSQL: 'PostgreSQL', RedisCache: 'Redis',
  DocDb: 'Cosmos DB', ServiceBus: 'Service Bus', EventHub: 'Event Hubs', NotificationHub: 'Notification Hubs', ApiHub: 'API Hub', Custom: 'Custom',
};
const SETTING_GROUPS = [['settings', 'Application settings', 'No application settings.'], ['connectionStrings', 'Connection strings', 'No connection strings.']];

let appSettingsDialog = null;

/** "Production", or the slot's own name. */
const slotTitle = (slot) => slot.slot ?? 'Production';

/** "kv-sample-prod / tuition-db": the vault and secret, or store and key, a reference names. */
const referenceText = (x) => (x.store && x.key ? `${x.store} / ${x.key}` : null);

function settingRow(x, group, q) {
  const [long, short] = SETTING_SOURCE[x.kind] ?? SETTING_SOURCE.plain;
  const where = referenceText(x);
  return h('li', { class: 'setting-row' },
    h('span', { class: 'mono setting-name' }, highlighted(x.name, q)),
    h('span', { class: 'setting-meta' },
      x.kind === 'plain' ? null : h('span', { class: `tag-pill source ${x.kind}`, title: where ? null : long }, short),
      where ? h('span', { class: 'mono setting-ref', title: `${long}: ${where}` }, where) : null,
      group === 'connectionStrings' && x.dbType ? h('span', { class: 'setting-type' }, DB_TYPE[x.dbType] ?? x.dbType) : null,
      x.sticky ? h('span', { class: 'tag-pill quiet', title: 'Stays with its slot when slots are swapped' }, 'Slot setting') : null));
}

/** One slot's settings and connection strings, filtered by name. */
function slotPanel(slot, q) {
  const groups = SETTING_GROUPS.map(([key, title, none]) => {
    const list = slot[key];
    if (!list) return null;
    const hits = q ? list.filter((x) => x.name.toLowerCase().includes(q)) : list;
    return h('section', { class: 'setting-group' },
      h('h3', { class: 'settings-heading' }, title, h('span', { class: 'setting-count' }, q ? `${hits.length} of ${list.length}` : String(list.length))),
      hits.length
        ? h('ul', { class: 'setting-list', 'aria-label': `${title}, ${slotTitle(slot)}` }, hits.map((x) => settingRow(x, key, q)))
        : h('p', { class: 'id-empty' }, list.length ? `No names match “${q}”.` : none));
  });
  return [slot.note ? notice({ message: slot.note, ref: null }) : null, groups];
}

/**
 * Every name any readable slot has, with what each slot has for it: the setting, 'missing', or
 * 'unread'. A name differs when a slot that could be read lacks it, or gets it from another kind
 * of source. Names match exactly, as they do on Linux.
 */
function compareRows(slots, key) {
  const names = [...new Set(slots.flatMap((sl) => (sl[key] ?? []).map((x) => x.name)))]
    .sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()) || a.localeCompare(b));
  return names.map((name) => {
    const cells = slots.map((sl) => (sl[key] ? sl[key].find((x) => x.name === name) ?? 'missing' : 'unread'));
    const found = cells.filter((c) => typeof c === 'object');
    const differs = cells.includes('missing') || new Set(found.map((c) => c.kind)).size > 1;
    return { name, cells, differs, sticky: found.some((c) => c.sticky) };
  });
}

function compareCell(c) {
  if (c === 'missing') return h('td', { class: 'compare-missing' }, 'Missing');
  if (c === 'unread') return h('td', { class: 'compare-unread' }, 'Not read');
  const [long, short] = SETTING_SOURCE[c.kind] ?? SETTING_SOURCE.plain;
  const where = referenceText(c);
  return h('td', { class: `compare-${c.kind}` },
    h('span', { title: where ? `${long}: ${where}` : null }, short),
    c.store ? h('span', { class: 'mono compare-store' }, c.store) : null);
}

/** Production and every slot side by side: which names each has, and where each value comes from. */
function comparePanel(data, q, view, redraw) {
  const groups = SETTING_GROUPS.map(([key, title]) => [title, compareRows(data.slots, key)]);
  const all = groups.flatMap(([, rows]) => rows);
  const differing = all.filter((row) => row.differs).length;
  const onlyDiff = view.onlyDiff && differing > 0;
  const keep = (row) => (!onlyDiff || row.differs) && (!q || row.name.toLowerCase().includes(q));
  const shown = groups.map(([title, rows]) => [title, rows.filter(keep)]).filter(([, rows]) => rows.length);
  const columns = data.slots.length + 1;
  const toggle = differing
    ? h('label', { class: 'compare-toggle' },
        h('input', {
          type: 'checkbox',
          id: 'app-settings-only-diff',
          checked: view.onlyDiff,
          onChange: (e) => {
            view.onlyDiff = e.target.checked;
            redraw('#app-settings-only-diff');
          },
        }),
        'Only names that differ')
    : null;
  const summary = differing
    ? h('p', { class: 'compare-summary' }, `${differing} of ${plural(all.length, 'name differs', 'names differ')} between slots.`)
    : h('p', { class: 'all-clear compare-summary' }, icon('check', 15, 2.6), 'Every slot has the same names, from the same kinds of source.');
  const table = shown.length
    ? h('div', { class: 'compare-scroll' },
        h('table', { class: 'compare-table' },
          h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, 'Name'), data.slots.map((sl) => h('th', { scope: 'col' }, slotTitle(sl))))),
          h('tbody', {}, shown.map(([title, rows]) => [
            h('tr', { class: 'compare-group' }, h('th', { scope: 'colgroup', colspan: String(columns) }, title)),
            rows.map((row) => h('tr', { class: row.differs ? 'differs' : null },
              h('th', { scope: 'row' },
                h('span', { class: 'mono' }, highlighted(row.name, q)),
                row.sticky ? h('span', { class: 'tag-pill quiet', title: 'Stays with its slot when slots are swapped' }, 'Slot setting') : null),
              row.cells.map(compareCell))),
          ]))))
    : h('p', { class: 'id-empty' }, q ? `No names match “${q}”.` : 'No settings to compare.');
  return [
    h('div', { class: 'compare-head' }, summary, toggle),
    table,
    h('p', { class: 'expiry-summary' }, 'Values aren’t read, so this compares names and where each value comes from. Two plain values with the same name may still differ.'),
  ];
}

/**
 * An app's app settings and connection strings in a dialog: a tab for production and each slot,
 * and Compare to see them side by side. Names only; read when it opens, with your own access.
 */
function openAppSettings(r) {
  if (appSettingsDialog) return;
  const opener = document.activeElement;
  const tenantId = state.tenantId;
  const label = nameOf(r);
  const slotCount = r.targets.filter((t) => t.slot).length;
  const view = { data: null, error: null, tab: 0, q: '', onlyDiff: true };
  const dialog = h('dialog', { class: 'confirm app-settings', 'aria-labelledby': 'app-settings-title', 'aria-describedby': 'app-settings-hint' });
  const finish = () => {
    dialog.close();
    dialog.remove();
    appSettingsDialog = null;
    if (opener && opener !== document.body && opener.isConnected) opener.focus();
  };

  const filterInput = h('input', {
    id: 'app-settings-filter',
    type: 'search',
    placeholder: 'Filter by name…',
    autocomplete: 'off',
    spellcheck: 'false',
    onInput: (e) => {
      view.q = e.target.value;
      drawPanel();
    },
    onKeydown: (e) => {
      // Esc clears the filter first; the next one closes the dialog.
      if (e.key === 'Escape' && e.target.value) {
        e.preventDefault();
        e.stopPropagation();
        e.target.value = '';
        view.q = '';
        drawPanel();
      }
    },
  });
  const tabSlot = h('div', { class: 'app-settings-tabs-slot' });
  const toolbar = h('div', { class: 'app-settings-toolbar', hidden: true },
    tabSlot,
    h('div', { class: 'search item-filter app-settings-filter' },
      icon('search', 14),
      h('label', { class: 'sr-only', for: 'app-settings-filter' }, `Filter ${label}’s settings by name`),
      filterInput));
  const panelSlot = h('div', { class: 'app-settings-panels' });
  const refresh = h('button', { type: 'button', class: 'secondary-btn', onClick: () => load() }, 'Refresh');
  const close = h('button', { type: 'button', class: 'secondary-btn', onClick: () => finish() }, 'Close');

  const tabs = () => [
    ...view.data.slots.map((sl) => ({ id: `slot-${slotTitle(sl).toLowerCase().replace(/[^a-z0-9-]/g, '-')}`, label: slotTitle(sl), slot: sl })),
    ...(view.data.slots.length > 1 ? [{ id: 'compare', label: 'Compare' }] : []),
  ];

  function drawTabs(focusTab = false) {
    const list = tabs();
    const differing = view.data.slots.length > 1
      ? SETTING_GROUPS.flatMap(([key]) => compareRows(view.data.slots, key)).filter((row) => row.differs).length
      : 0;
    const buttons = list.map((t, i) => {
      const count = t.slot ? SETTING_GROUPS.reduce((n, [key]) => n + (t.slot[key]?.length ?? 0), 0) : differing;
      const badge = t.slot
        ? (t.slot.note ? h('span', { class: 'tab-badge warning', 'aria-label': 'couldn’t all be read' }, '!') : h('span', { class: 'tab-badge' }, String(count)))
        : (differing ? h('span', { class: 'tab-badge warning', 'aria-label': `${differing} differ` }, String(differing)) : null);
      return h('button', {
        type: 'button', role: 'tab', id: `app-settings-tab-${t.id}`, class: 'app-settings-tab',
        'aria-controls': 'app-settings-panel', 'aria-selected': String(i === view.tab), tabindex: i === view.tab ? '0' : '-1',
        onClick: () => show(i),
      }, t.label, badge);
    });
    tabSlot.replaceChildren(h('div', {
      role: 'tablist', class: 'app-settings-tabs', 'aria-label': 'Production and deployment slots',
      onKeydown: (e) => {
        let to = null;
        if (e.key === 'ArrowRight') to = (view.tab + 1) % list.length;
        else if (e.key === 'ArrowLeft') to = (view.tab - 1 + list.length) % list.length;
        else if (e.key === 'Home') to = 0;
        else if (e.key === 'End') to = list.length - 1;
        if (to == null) return;
        e.preventDefault();
        show(to, true);
      },
    }, buttons));
    if (focusTab) buttons[view.tab]?.focus();
  }

  /** `focus`: a control inside the panel to give focus back to once it's drawn again. */
  function drawPanel(focus = null) {
    if (view.error) {
      panelSlot.replaceChildren(notice(view.error));
      return;
    }
    if (!view.data) {
      const what = slotCount ? `production and ${plural(slotCount, 'slot', 'slots')}` : 'production';
      panelSlot.replaceChildren(h('p', { class: 'all-clear', role: 'status' }, h('span', { class: 'spinner small', 'aria-hidden': 'true' }), `Reading settings for ${what}…`));
      return;
    }
    const t = tabs()[view.tab];
    const q = view.q.trim().toLowerCase();
    panelSlot.replaceChildren(h('div', {
      role: 'tabpanel', id: 'app-settings-panel', class: 'app-settings-panel', 'aria-labelledby': `app-settings-tab-${t.id}`,
    }, t.slot ? slotPanel(t.slot, q) : comparePanel(view.data, q, view, drawPanel)));
    if (focus) panelSlot.querySelector(focus)?.focus();
  }

  function show(i, focusTab = false) {
    view.tab = i;
    drawTabs(focusTab);
    drawPanel();
    panelSlot.scrollTop = 0;
  }

  function load() {
    view.error = null;
    view.data = null;
    toolbar.hidden = true;
    refresh.disabled = true;
    drawPanel();
    api.appSettings(tenantId, r)
      .then((data) => {
        view.data = data;
        view.tab = Math.min(view.tab, tabs().length - 1);
        toolbar.hidden = false;
        // Focus moves to the tabs once they're there, unless you've already moved it yourself.
        drawTabs(document.activeElement === close && appSettingsDialog === dialog);
      })
      .catch((e) => {
        view.error = asError(e);
      })
      .finally(() => {
        if (appSettingsDialog !== dialog) return;
        refresh.disabled = false;
        drawPanel();
      });
  }

  dialog.append(
    h('div', { class: 'app-settings-head' },
      h('h2', { id: 'app-settings-title' }, `App settings · ${label}`),
      h('p', { id: 'app-settings-hint', class: 'settings-hint' }, 'Names only. Azure sends the values too, and Lamplighter drops them before they reach this window.')),
    toolbar,
    panelSlot,
    h('div', { class: 'confirm-actions' }, refresh, close),
  );
  dialog.addEventListener('cancel', (e) => {
    e.preventDefault();
    finish();
  });
  document.body.append(dialog);
  appSettingsDialog = dialog;
  dialog.showModal();
  close.focus();
  load();
}

function detailPanel() {
  const r = resources().find((x) => x.id === state.selectedId);
  if (!r) {
    return h('section', { class: 'detail', 'data-key': 'detail:none' }, empty('grid', 'No resource selected', 'Click a card to see its health.'));
  }
  const nickname = nicknameFor(r.id);
  const label = nameOf(r);
  const title = state.renaming === r.id
    ? nameEditor(r)
    : h('div', { class: 'detail-name' },
        dot(r.level, true),
        h('h2', { id: 'detail-name' }, label),
        h('button', {
          type: 'button',
          class: 'icon-btn',
          'aria-label': `Rename ${label}`,
          title: 'Give it your own name (only on this computer)',
          onClick: () => {
            state.renaming = r.id;
            renderLayout();
          },
        }, icon('pencil', 13)));

  const head = h('div', { class: 'detail-head' },
    h('span', { class: 'glyph' }, kindIcon(r.kind, 40, 1.6)),
    h('div', { class: 'detail-title' },
      title,
      nickname && state.renaming !== r.id ? h('p', { class: 'detail-azure-name' }, 'Azure name: ', h('span', { class: 'mono' }, r.name)) : null,
      h('p', { class: 'detail-sub' }, r.subtitle),
      r.address ? h('p', { class: 'detail-address' }, h('span', { class: 'mono' }, r.address), copyButton(r.address)) : null),
    state.renaming === r.id ? null : h('span', { class: `badge ${r.level}` }, BADGE[r.level]));

  const facts = r.facts.length
    ? h('div', { class: 'facts' }, r.facts.map((f) => h('div', { class: 'fact' }, h('span', { class: 'fact-label' }, f.label), h('span', { class: 'fact-value', title: f.value }, f.value))))
    : null;

  const strip = h('div', { class: 'strip' },
    r.actions.map((a) => actionButton(r, a, label, 'strip-btn')),
    r.logs ? logsButton(r, 'strip-btn', 'Search Logs') : null,
    r.links.map((l) => linkButton(r, l, 'strip-btn')));

  const loading = isPending(r);
  const checkedText = loading ? 'checking now…' : state.snapshot?.checkedAt ? `checked ${ago(state.snapshot.checkedAt)}` : '';
  const issues = surface('Issues', r.issues.length ? `${r.issues.length} found · ${checkedText}` : checkedText,
    r.issues.length
      ? h('ul', { class: 'issues' }, r.issues.map((i) =>
          h('li', { class: 'issue' }, dot(i.level), h('div', {}, h('p', { class: 'issue-title' }, i.title), h('p', { class: 'issue-detail' }, i.detail)))))
      : h('p', { class: 'all-clear' }, icon('check', 15, 2.6), r.level === 'unknown' ? 'Nothing could be checked for this resource yet.' : 'No issues found.'));

  const expiries = r.expiries.length || r.expirySummary
    ? surface('Expiry dates', r.kind === 'keyVault' ? 'names and dates only' : null,
        r.expiries.length
          ? h('ul', { class: 'expiries' }, r.expiries.map((e) =>
              h('li', { class: `expiry ${e.state}` },
                dot(e.level),
                h('div', { class: 'expiry-text' },
                  h('p', { class: 'expiry-name' }, e.name),
                  h('p', { class: 'expiry-meta' }, `${e.what} · ${e.relative} · ${e.date}`)),
                h('span', { class: `expiry-state ${e.state}` }, EXPIRY_STATE[e.state] ?? ''))))
          : h('p', { class: 'all-clear' }, icon('check', 15, 2.6), 'Nothing expires in the next 90 days.'),
        r.expirySummary ? h('p', { class: 'expiry-summary' }, r.expirySummary) : null)
    : null;

  const donuts = r.rings.length
    ? surface(r.kind === 'appServicePlan' ? 'Plan resources' : 'Resources', null,
        h('div', { class: 'donuts' }, r.rings.map((ring) =>
          h('div', { class: 'donut' },
            h('div', { class: 'donut-ring' }, ringSvg(ring.percent, ring.level, 76), h('span', {}, `${ring.percent}%`)),
            h('span', { class: 'donut-label' }, ring.label),
            h('span', { class: 'donut-detail' }, ring.detail)))))
    : null;

  const passed = r.passed.length
    ? surface('Passed', plural(r.passed.length, 'check', 'checks'), h('ul', { class: 'passed' }, r.passed.map((p) => h('li', {}, icon('check', 14, 2.6), p))))
    : null;

  const updating = loading
    ? h('p', { class: 'detail-updating', role: 'status' }, loader(), state.fromCache ? 'From last time. Reading the latest from Azure…' : 'Reading the latest from Azure…')
    : null;

  return h('section', { class: 'detail', 'data-key': `detail:${r.id.toLowerCase()}`, 'aria-labelledby': 'detail-name', 'aria-busy': loading ? 'true' : null },
    head,
    updating,
    facts,
    strip,
    r.note ? notice({ message: r.note, ref: null }) : null,
    issues,
    r.targets.length ? targetsSurface(r) : null,
    r.vaultItems ? vaultItemsSurface(r) : null,
    r.address ? identitySurface(r) : null,
    expiries,
    donuts,
    limitsSurface(r),
    r.hourly.length && r.hourly.some((p) => p.requests > 0) ? requestsSurface(r) : null,
    passed,
  );
}

// ---------- App identity and permissions ----------

const B2C_CHOICE_KEY = 'lamplighter.b2cApp.';

/** The B2C app registration you chose for an app, if you chose one. */
function savedDirectoryChoice(siteId) {
  try {
    const v = JSON.parse(recall(B2C_CHOICE_KEY + siteId.toLowerCase()) || 'null');
    return v && typeof v.directoryId === 'string' && typeof v.appId === 'string' ? { directoryId: v.directoryId, appId: v.appId } : null;
  } catch {
    return null;
  }
}

function chooseDirectoryApp(r, value) {
  const [directoryId, appId] = value.split('|');
  remember(B2C_CHOICE_KEY + r.id.toLowerCase(), value ? JSON.stringify({ directoryId, appId }) : '');
  loadIdentity(r, true);
  renderLayout();
}

/**
 * Reads an app's identity and permissions once, when it's first opened. `force` reads it again;
 * `refresh` also signs in to the B2C directories again rather than using the last ten minutes' read.
 */
function loadIdentity(r, force = false, refresh = false) {
  const tenantId = state.tenantId;
  if (!force && state.identity[r.id]) return;
  state.identity[r.id] = { status: 'loading' };
  api.appIdentity(tenantId, r.id, savedDirectoryChoice(r.id), refresh)
    .then((data) => {
      if (tenantId === state.tenantId) state.identity[r.id] = { status: 'ready', data };
    })
    .catch((e) => {
      if (tenantId === state.tenantId) state.identity[r.id] = { status: 'error', error: asError(e) };
    })
    .finally(() => {
      if (tenantId === state.tenantId && state.selectedId === r.id) renderLayout();
    });
}

function idGroup(title, ...body) {
  return h('div', { class: 'id-group' }, h('h4', {}, title), body);
}

function idRow(main, meta, extra) {
  return h('li', { class: 'id-row' }, h('div', { class: 'id-text' }, h('p', { class: 'id-main' }, main), meta ? h('p', { class: 'id-meta' }, meta) : null), extra);
}

function grantBadge(granted) {
  if (granted == null) return null;
  return h('span', { class: `grant ${granted ? 'yes' : 'no'}` }, granted ? 'Granted' : 'Not granted');
}

/** API permissions grouped by API, as the portal shows them: each with its type, description and grant. */
function permissionList(perms) {
  const byApi = new Map();
  for (const p of perms) {
    if (!byApi.has(p.api)) byApi.set(p.api, []);
    byApi.get(p.api).push(p);
  }
  const byName = (a, b) => a.localeCompare(b, undefined, { sensitivity: 'base' });
  return [...byApi.entries()].sort(([a], [b]) => byName(a, b)).map(([apiName, list]) => h('div', { class: 'id-api' },
    h('p', { class: 'id-api-name' }, `${apiName} (${list.length})`),
    h('ul', { class: 'id-list' }, [...list].sort((a, b) => byName(a.permission, b.permission)).map((p) =>
      idRow(p.permission, [p.kind, p.label].filter(Boolean).join(' · '), grantBadge(p.granted))))));
}

/** App names as small buttons that open each one's API permissions in its own directory. */
function clientChips(clients, directoryId) {
  return h('ul', { class: 'id-chips' }, clients.map((c) => h('li', {},
    c.appId
      ? h('button', {
          type: 'button',
          class: 'chip-btn',
          title: `Open the API permissions of ${c.name} in the Azure portal`,
          disabled: !api.isApp,
          onClick: (e) => { e.stopPropagation(); open({ id: `/applications/${c.appId}`, tenantId: directoryId }, 'apiPermissions'); },
        }, c.name)
      : h('span', { class: 'chip' }, c.name))));
}

/** One permission an API offers (forms.read), and which apps hold it or only ask for it. */
function offeredRow(p, a) {
  const people = [p.users ? plural(p.users, 'user', 'users') : null, p.groups ? plural(p.groups, 'group', 'groups') : null].filter(Boolean).join(' and ');
  const holders = a.grantsKnown
    ? h('div', { class: 'id-holders' },
        h('span', { class: 'holder-label' }, 'Granted to'),
        p.grantedTo.length ? clientChips(p.grantedTo, a.directoryId) : null,
        people ? h('span', {}, p.grantedTo.length ? `and ${people}` : people) : null,
        !p.grantedTo.length && !people ? h('span', {}, 'No one yet') : null)
    : null;
  const asking = p.askedBy.length
    ? h('div', { class: 'id-holders' }, h('span', { class: 'holder-label' }, a.grantsKnown ? 'Asked for, not granted' : 'Asked for by'), clientChips(p.askedBy, a.directoryId))
    : null;
  return h('li', { class: 'id-row offered' },
    h('div', { class: 'id-text' },
      h('p', { class: 'id-main' }, p.permission),
      h('p', { class: 'id-meta' }, [p.kind, p.label, p.enabled ? null : 'Turned off'].filter(Boolean).join(' · ')),
      holders,
      asking));
}

/** Lets you pick the B2C API registration by hand when the name doesn't give it away. */
function directoryChooser(r, d) {
  if (!d.directoryChoices.length) return null;
  const saved = savedDirectoryChoice(r.id);
  const current = saved ? `${saved.directoryId}|${saved.appId}` : '';
  const manyDirectories = new Set(d.directoryChoices.map((c) => c.directoryId)).size > 1;
  const id = `b2c-choice-${r.id.split('/').pop()}`;
  return h('div', { class: 'id-choose' },
    h('label', { for: id }, d.directoryApps.length ? 'Not the right API?' : 'Choose its API:'),
    h('select', { id, class: 'select', onChange: (e) => chooseDirectoryApp(r, e.target.value) },
      h('option', { value: '', selected: !current }, 'Match automatically'),
      d.directoryChoices.map((c) => {
        const value = `${c.directoryId}|${c.appId}`;
        return h('option', { value, selected: value === current }, manyDirectories ? `${c.name} · ${c.directory}` : c.name);
      })));
}

/** The app's registrations in B2C directories: what each offers and to whom, and what it asks for. */
function directoryGroups(r, d) {
  if (!d.directories) {
    return [idGroup('B2C app registration',
      h('p', { class: 'id-empty' },
        'No B2C directories found for your account. If this app signs in with B2C, accept the invitation to that directory, run “az login --tenant <directory> --allow-no-subscriptions”, then Refresh.'))];
  }
  if (!d.directoryApps.length) {
    const message = d.directoriesRead
      ? `None of the app registrations in your B2C ${d.directoriesRead === 1 ? 'directory' : 'directories'} names this app or its web address.`
      : 'Couldn’t read your B2C directories.';
    return [idGroup('B2C app registration',
      h('p', { class: 'id-empty' }, message),
      directoryChooser(r, d),
      d.directoryNotes.map((n) => h('p', { class: 'id-note' }, icon('alert', 13), n)))];
  }
  const groups = d.directoryApps.map((a) => {
    const offers = a.offers.length > 0;
    const head = idRow(
      a.name,
      h('span', {}, `${a.matchedBy} · App ID `, h('span', { class: 'mono' }, a.appId)),
      h('div', { class: 'id-actions' },
        copyButton(a.appId, `Copy the app ID of ${a.name}`),
        linkButton({ id: `/applications/${a.appId}`, tenantId: a.directoryId }, offers ? 'exposeApi' : 'apiPermissions', 'row-btn')));
    return idGroup(offers ? `API in ${a.directory}` : `App registration in ${a.directory}`,
      h('ul', { class: 'id-list' }, head),
      offers ? [
        h('h5', {}, 'Permissions it offers'),
        a.grantsKnown ? null : h('p', { class: 'id-empty' }, 'Couldn’t read who’s been granted these.'),
        h('ul', { class: 'id-list' }, a.offers.map((p) => offeredRow(p, a))),
      ] : null,
      a.asksFor.length ? [h('h5', {}, 'Its API permissions'), permissionList(a.asksFor)] : null);
  });
  const chooser = directoryChooser(r, d);
  if (chooser) groups.push(h('div', { class: 'id-group' }, chooser));
  return groups;
}

/** Sign-in, managed identities, Azure roles and API permissions, for an App Service or Function App. */
function identitySurface(r) {
  // Read once this session's check has listed the account's apps.
  if (state.fromCache) {
    return surface('Identity and permissions', null, h('p', { class: 'all-clear' }, loader(), 'Read once Lamplighter has checked this account again…'));
  }
  queueMicrotask(() => loadIdentity(r));
  const entry = state.identity[r.id];
  const refresh = h('button', { type: 'button', class: 'link-btn', disabled: entry?.status === 'loading', onClick: () => { loadIdentity(r, true, true); renderLayout(); } }, 'Refresh');
  if (!entry || entry.status === 'loading') {
    return surface('Identity and permissions', null, h('p', { class: 'all-clear' }, h('span', { class: 'spinner small', 'aria-hidden': 'true' }), 'Reading sign-in, identities and permissions, and your B2C directories…'));
  }
  if (entry.status === 'error') {
    return surface('Identity and permissions', refresh, notice(entry.error));
  }
  const d = entry.data;
  const groups = [];

  // Sign-in (App Service authentication).
  const s = d.signIn;
  if (s.enabled === true) {
    const rows = [
      idRow(s.providers.length ? s.providers.join(', ') : 'Built-in sign-in is on', s.unauthenticated ? `Someone who isn’t signed in: ${s.unauthenticated.toLowerCase()}` : null),
    ];
    if (s.clientId) {
      rows.push(idRow(
        s.appName ?? 'App registration',
        h('span', {}, 'Client ID ', h('span', { class: 'mono' }, s.clientId)),
        h('div', { class: 'id-actions' },
          copyButton(s.clientId, 'Copy the client ID'),
          linkButton({ id: `/applications/${s.clientId}` }, 'apiPermissions', 'row-btn'))));
    }
    groups.push(idGroup('Sign-in', h('ul', { class: 'id-list' }, rows)));
  } else if (s.enabled === false) {
    groups.push(idGroup('Sign-in', h('p', { class: 'id-empty' }, 'Built-in sign-in is off. If the app signs people in, it does so in its own code.')));
  }
  if (d.clientPermissions.length) {
    groups.push(idGroup('API permissions the sign-in app asks for', permissionList(d.clientPermissions)));
  }

  groups.push(...directoryGroups(r, d));

  // Managed identities and what they may do.
  groups.push(idGroup('Managed identities',
    d.identities.length
      ? h('ul', { class: 'id-list' }, d.identities.map((i) => idRow(
          i.name,
          h('span', {}, i.kind === 'User-assigned' ? 'User-assigned · ' : '', 'Object ID ', h('span', { class: 'mono' }, i.principalId), i.clientId ? h('span', {}, ' · Client ID ', h('span', { class: 'mono' }, i.clientId)) : null),
          copyButton(i.principalId, `Copy the object ID of ${i.name}`))))
      : h('p', { class: 'id-empty' }, 'None. The app can’t sign in to other Azure services as itself.')));
  const many = d.identities.length > 1;
  if (d.identities.length) {
    groups.push(idGroup('Azure roles',
      d.azureRoles.length
        ? h('ul', { class: 'id-list' }, d.azureRoles.map((g) => idRow(g.role, many ? `${g.scope} · ${g.identity}` : g.scope)))
        : h('p', { class: 'id-empty' }, 'No Azure roles found for its identities.')));
    groups.push(idGroup('API permissions granted to its identities',
      d.apiPermissions.length
        ? h('ul', { class: 'id-list' }, d.apiPermissions.map((p) => idRow(p.permission, [p.api, p.label, many ? p.identity : null].filter(Boolean).join(' · '))))
        : h('p', { class: 'id-empty' }, 'None, so it can’t call Microsoft Graph or other APIs as itself.')));
  }

  return surface('Identity and permissions', refresh,
    groups,
    d.notes.map((n) => h('p', { class: 'id-note' }, icon('alert', 13), n)),
    h('p', { class: 'expiry-summary' }, 'Read when you open the app, with your own access. No secrets or app setting values are read.'));
}

/** A vault's secrets, keys and certificates, filtered as you type; a name opens that item in the portal. */
function vaultItemsSurface(r) {
  const all = r.vaultItems;
  const q = state.vaultFilter.trim().toLowerCase();
  const hits = q ? all.filter((item) => itemText(item).includes(q)) : all;
  const shown = hits.slice(0, ITEM_LIMIT);
  const counts = Object.entries(ITEM_KIND)
    .map(([kind, [label]]) => [label, all.filter((i) => i.kind === kind).length])
    .filter(([, n]) => n)
    .map(([label, n]) => `${n} ${label.toLowerCase()}${n === 1 ? '' : 's'}`)
    .join(' · ');
  const filter = h('div', { class: 'search item-filter' },
    icon('search', 14),
    h('label', { class: 'sr-only', for: 'vault-filter' }, `Filter ${nameOf(r)}’s items`),
    h('input', {
      id: 'vault-filter',
      type: 'search',
      value: state.vaultFilter,
      placeholder: 'Filter by name, type or tag…',
      autocomplete: 'off',
      spellcheck: 'false',
      onInput: (e) => {
        state.vaultFilter = e.target.value;
        renderLayout();
      },
    }));
  const row = (item) => {
    const [label, glyph] = ITEM_KIND[item.kind] ?? ['Item', 'vault'];
    const meta = [
      label,
      item.expires ? `expires ${item.expires}` : 'no expiry date',
      item.enabled ? null : 'disabled',
      item.contentType,
    ].filter(Boolean).join(' · ');
    return h('li', { class: `vault-item${item.enabled ? '' : ' disabled'}` },
      h('span', { class: 'item-glyph' }, icon(glyph, 15)),
      h('button', {
        type: 'button',
        class: 'item-open',
        title: api.isApp ? `Open ${item.name} in the Azure portal` : 'Opens in the Azure portal (in the app)',
        onClick: async () => {
          try {
            await api.openVaultItem(state.tenantId, r.id, item);
          } catch (e) {
            toast(errorText(asError(e)));
          }
        },
      },
        h('span', { class: 'item-name' }, highlighted(item.name, q)),
        h('span', { class: 'item-meta' }, meta, item.tags.length ? h('span', { class: 'item-tags' }, ' · ', highlighted(item.tags.join(', '), q)) : null)),
      item.expiryLevel && item.expiryLevel !== 'ok' ? dot(item.expiryLevel) : null,
      copyButton(item.uri, `Copy the URI for ${item.name}`));
  };
  return surface('Items', counts || 'empty',
    all.length > 6 || q ? filter : null,
    shown.length
      ? h('ul', { class: 'vault-items', 'aria-label': `${nameOf(r)} items` }, shown.map(row))
      : h('p', { class: 'all-clear' }, all.length ? `Nothing matches “${state.vaultFilter.trim()}”.` : 'This vault has no secrets, keys or certificates.'),
    hits.length > ITEM_LIMIT ? h('p', { class: 'expiry-summary' }, `Showing ${ITEM_LIMIT} of ${hits.length}. Type to narrow it down.`) : null,
    h('p', { class: 'expiry-summary' }, 'Names, dates and tags only: Lamplighter never reads secret values. A name opens that item in the Azure portal.'));
}

// ---------- Log Search ----------

function logTime(iso) {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const time = d.toLocaleTimeString('en-CA', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false });
  const today = new Date().toDateString() === d.toDateString();
  return today ? time : `${d.toLocaleDateString('en-CA', { day: 'numeric', month: 'short' })} ${time}`;
}

function field(label, id, control) {
  return h('div', { class: 'field' }, h('label', { for: id }, label), control);
}

function logRow(row, i) {
  const logs = state.logs;
  const open = logs.expanded.has(i);
  const toggle = () => {
    if (open) logs.expanded.delete(i);
    else logs.expanded.add(i);
    renderLayout();
  };
  const fullTime = new Date(row.time).toLocaleString('en-CA', { hour12: false });
  const details = open
    ? h('div', { class: 'log-detail' },
        h('pre', { class: 'log-full' }, row.message || '(no message)'),
        h('dl', { class: 'log-fields' },
          [['Severity', SEVERITY[row.severity] ?? String(row.severity)], ['Time', fullTime], ['App', row.role], ['Operation', row.operation], ['Operation ID', row.operationId]]
            .filter(([, v]) => v)
            .map(([k, v]) => [h('dt', {}, k), h('dd', { class: k === 'Operation ID' ? 'mono' : null }, v)])),
        h('div', { class: 'log-buttons' },
          row.operationId
            ? h('button', {
                type: 'button',
                class: 'primary-btn small',
                title: 'The whole request, laid out step by step: exception, timeline, trace and context',
                onClick: () => openFlow(row.operationId, logs.sourceId),
              }, 'Open request flow')
            : null,
          row.operationId
            ? h('button', {
                type: 'button',
                class: 'secondary-btn small',
                title: 'Every request, dependency, trace and exception from this one operation',
                onClick: () => {
                  Object.assign(logs, { operationId: row.operationId, kinds: [], errorsOnly: false, text: '', role: '' });
                  runSearch();
                },
              }, 'Show this operation')
            : null,
          h('button', {
            type: 'button',
            class: 'secondary-btn small',
            onClick: async () => {
              try {
                await navigator.clipboard.writeText(row.message);
                toast('Copied');
              } catch {
                toast('Couldn’t copy');
              }
            },
          }, 'Copy message')))
    : null;
  return h('li', { class: `log-entry${open ? ' open' : ''}` },
    h('button', { type: 'button', class: 'log-head', 'aria-expanded': String(open), onClick: toggle },
      h('span', { class: 'log-time', title: fullTime }, logTime(row.time)),
      dot(row.level),
      h('span', { class: `log-type ${row.kind}` }, LOG_KIND_LABEL[row.kind] ?? row.kind),
      h('span', { class: 'log-message' }, (row.message || '(no message)').split('\n')[0])),
    [row.role, row.operation].some(Boolean) ? h('p', { class: 'log-meta' }, [row.role, row.operation].filter(Boolean).join(' · ')) : null,
    details);
}

function logsView() {
  const logs = state.logs;
  const sources = state.snapshot?.logSources ?? [];
  const source = sources.find((s) => s.id === logs.sourceId);
  const modeSwitch = sources.length
    ? h('div', { class: 'segmented small', role: 'group', 'aria-label': 'Search with' },
        [['filters', 'Filters', 'search'], ['kql', 'KQL', 'logs']].map(([mode, label, glyph]) => h('button', {
          type: 'button',
          class: 'segment',
          'aria-pressed': String(logs.mode === mode),
          onClick: () => setLogMode(mode),
        }, icon(glyph, 13), label)))
    : null;
  const head = h('div', { class: 'grid-head' },
    h('div', {},
      h('h1', {}, 'Log Search'),
      h('p', {}, 'Application Insights, with your own access. Log text stays in this window and isn’t saved.')),
    modeSwitch);

  if (!state.snapshot) return h('main', { class: 'logs-area', 'data-key': 'view:logs' }, head, empty(null, 'Checking Azure…'));
  if (!sources.length) {
    return h('main', { class: 'logs-area', 'data-key': 'view:logs' }, head, empty('logs', 'No Application Insights resources', 'This account can’t see any Application Insights resources in these subscriptions.'));
  }

  const sourceSelect = h('select', {
    id: 'log-source',
    class: 'select',
    onChange: (e) => {
      Object.assign(logs, { sourceId: e.target.value, role: '', operationId: null, result: null });
      if (logs.mode === 'kql') {
        // Results belong to the resource they came from; the query waits for Run.
        Object.assign(logs.kql, { result: null, error: null });
        renderLayout();
      } else {
        runSearch();
      }
    },
  },
    !logs.sourceId ? h('option', { value: '', selected: true, disabled: true }, 'Choose a resource') : null,
    sources.map((s) => h('option', { value: s.id, selected: s.id === logs.sourceId, disabled: !s.readable },
      `${nicknameFor(s.id) ?? s.name}${s.readable ? '' : ` (${s.note ?? 'no access'})`}`)));

  const roles = [...(source?.roles ?? [])];
  if (logs.role && !roles.some((r) => r.toLowerCase() === logs.role.toLowerCase())) roles.unshift(logs.role);
  const roleSelect = h('select', {
    id: 'log-role',
    class: 'select',
    disabled: !source,
    onChange: (e) => {
      logs.role = e.target.value;
      runSearch();
    },
  },
    h('option', { value: '', selected: !logs.role }, 'All apps'),
    roles.map((r) => h('option', { value: r, selected: r.toLowerCase() === logs.role.toLowerCase() }, r)));

  const rangeSelect = h('select', {
    id: 'log-range',
    class: 'select',
    onChange: (e) => {
      logs.range = e.target.value;
      runSearch();
    },
  }, LOG_RANGES.map(([v, label]) => h('option', { value: v, selected: v === logs.range }, label)));

  const chips = h('div', { class: 'chips', role: 'group', 'aria-label': 'Log types' },
    LOG_KINDS.map(([kind, label]) => {
      const on = logs.kinds.length === 0 || logs.kinds.includes(kind);
      return h('button', {
        type: 'button',
        class: 'chip',
        'aria-pressed': String(on),
        onClick: () => {
          if (toggleKind(kind)) runSearch();
        },
      }, label);
    }));

  const errorsOnly = h('label', { class: 'check' },
    h('input', {
      type: 'checkbox',
      checked: logs.errorsOnly,
      onChange: (e) => {
        logs.errorsOnly = e.target.checked;
        runSearch();
      },
    }),
    'Errors only');

  const text = h('input', {
    id: 'log-text',
    type: 'search',
    placeholder: 'Search messages and operations…',
    value: logs.text,
    maxlength: '200',
    autocomplete: 'off',
    spellcheck: 'false',
    onInput: (e) => {
      logs.text = e.target.value;
    },
  });

  const controls = h('form', {
    class: 'log-controls',
    onSubmit: (e) => {
      e.preventDefault();
      runSearch();
    },
  },
    h('div', { class: 'log-row' }, field('Resource', 'log-source', sourceSelect), field('App', 'log-role', roleSelect), field('Time', 'log-range', rangeSelect)),
    h('div', { class: 'log-row' }, chips, errorsOnly),
    h('div', { class: 'log-row' },
      h('div', { class: 'search log-search' }, icon('search', 14), h('label', { class: 'sr-only', for: 'log-text' }, 'Search text'), text),
      h('button', { type: 'submit', class: 'primary-btn', disabled: logs.loading || !logs.sourceId }, logs.loading ? 'Searching…' : 'Search')),
    logs.operationId
      ? h('div', { class: 'log-row' },
          h('span', { class: 'filter-chip' }, 'One operation: ', h('span', { class: 'mono' }, `${logs.operationId.slice(0, 12)}…`),
            h('button', {
              type: 'button',
              class: 'icon-btn',
              'aria-label': 'Show all operations again',
              title: 'Show all operations again',
              onClick: () => {
                logs.operationId = null;
                runSearch();
              },
            }, icon('close', 12))))
      : null);

  let body;
  if (logs.error) body = notice(logs.error);
  else if (!logs.result && logs.loading) body = empty(null, 'Searching…');
  else if (!logs.result) body = empty('logs', 'Choose where to look', 'Pick an Application Insights resource, then search.');
  else if (!logs.result.rows.length) body = empty('search', 'Nothing matches', 'Try a longer time range, more log types, or different words.');
  else body = h('ul', { class: `log-list${logs.loading ? ' stale' : ''}`, 'aria-busy': String(logs.loading) }, logs.result.rows.map(logRow));

  const summary = logs.result && !logs.error
    ? h('p', { class: 'log-summary' },
        logs.result.truncated
          ? `The newest ${logs.result.rows.length} entries. Narrow the search to see older ones.`
          : plural(logs.result.rows.length, 'entry', 'entries'),
        logs.searchedAt ? ` · searched ${ago(logs.searchedAt)}` : '')
    : null;

  if (logs.mode === 'kql') return h('main', { class: 'logs-area', 'data-key': 'view:logs' }, head, findById('flow-id'), ...kqlView(sourceSelect));
  return h('main', { class: 'logs-area', 'data-key': 'view:logs' }, head, findById('flow-id'), controls, summary, body);
}

// ---------- Log Search: KQL ----------

function editorRows(text) {
  return Math.min(22, Math.max(6, text.split('\n').length + 1));
}

/** The editor, its controls, and what the last run found. */
function kqlView(sourceSelect) {
  const logs = state.logs;
  const kql = logs.kql;
  const runKeys = document.documentElement.dataset.platform === 'windows' ? 'Ctrl+Enter' : '⌘ Return';

  const rangeSelect = h('select', {
    id: 'kql-range',
    class: 'select',
    onChange: (e) => {
      kql.range = e.target.value;
    },
  }, KQL_RANGES.map(([v, label]) => h('option', { value: v, selected: v === kql.range }, label)));

  const editor = h('textarea', {
    id: 'kql-text',
    class: 'kql-editor',
    rows: String(editorRows(kql.text)),
    value: kql.text,
    placeholder: 'requests\n| where resultCode == "500"\n| take 50',
    maxlength: '20000',
    spellcheck: 'false',
    autocomplete: 'off',
    autocapitalize: 'off',
    autocorrect: 'off',
    wrap: 'off',
    'aria-describedby': 'kql-hint',
    onInput: (e) => {
      kql.text = e.target.value;
      const rows = editorRows(kql.text);
      if (e.target.rows !== rows) e.target.rows = rows;
      const run = document.getElementById('kql-run');
      if (run) run.disabled = kql.loading || !logs.sourceId || !kql.text.trim();
    },
    onKeyDown: (e) => {
      if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
        e.preventDefault();
        runKql();
      }
    },
  });

  const form = h('form', {
    class: 'log-controls',
    onSubmit: (e) => {
      e.preventDefault();
      runKql();
    },
  },
    h('div', { class: 'log-row' }, field('Resource', 'log-source', sourceSelect), field('Time', 'kql-range', rangeSelect)),
    h('div', { class: 'field kql-field' }, h('label', { for: 'kql-text' }, 'Query'), editor),
    h('div', { class: 'kql-actions' },
      h('p', { id: 'kql-hint', class: 'kql-hint' },
        `Read-only, with your access. ${runKeys} runs it. Time sets the range; ago() in the query can only narrow it.`),
      h('div', { class: 'kql-buttons' },
        h('button', { type: 'button', class: 'secondary-btn', onClick: startFromFilters }, 'Start from the filters'),
        h('button', { id: 'kql-run', type: 'submit', class: 'primary-btn', disabled: kql.loading || !logs.sourceId || !kql.text.trim() }, kql.loading ? 'Running…' : 'Run'))));

  const result = kql.result;
  let body;
  let summary = null;
  if (kql.error) body = notice(kql.error);
  else if (!result && kql.loading) body = empty(null, 'Running…');
  else if (!result) body = empty('logs', 'Write a query', 'It runs on the resource above. Tables: requests, traces, exceptions, dependencies, customEvents, pageViews and availabilityResults.');
  else if (result.problem && !result.rows.length) body = kqlProblem(result.problem, false);
  else if (!result.rows.length) body = empty('search', 'No rows', 'The query ran and returned nothing. Try a longer time range.');
  else {
    body = [result.problem ? kqlProblem(result.problem, true) : null, kqlTable(result)];
    summary = h('div', { class: 'kql-summary' },
      h('p', { class: 'log-summary' },
        result.truncated
          ? `The first ${result.rows.length} of ${result.total.toLocaleString('en-CA')} rows`
          : plural(result.rows.length, 'row', 'rows'),
        ` · ${plural(result.columns.length, 'column', 'columns')}`,
        kql.ranAt ? ` · ran ${ago(kql.ranAt)}` : '',
        result.truncated ? '. Lamplighter shows 500 at most: narrow the query or summarize to see the rest.' : ''),
      h('button', {
        type: 'button',
        class: 'secondary-btn small',
        title: 'The rows shown, tab-separated, for a spreadsheet',
        onClick: () => copyKql(result),
      }, icon('copy', 12), 'Copy results'));
  }
  return [form, summary, body];
}

function kqlProblem(problem, partial) {
  const where = problem.line ? `Line ${problem.line}${problem.column ? `, column ${problem.column}` : ''}.` : null;
  return h('div', { class: 'notice kql-problem', role: 'alert' }, icon('alert', 16),
    h('div', {},
      h('p', {}, partial ? 'Only part of the query ran.' : 'The query didn’t run.'),
      h('p', { class: 'mono' }, problem.message),
      where && !partial
        ? h('p', {}, where, ' ', h('button', { type: 'button', class: 'chip-btn', onClick: () => goToProblem(problem) }, 'Show me'))
        : null));
}

/** "2026-12-01T16:58:28.8611651Z" → "2026-12-01 16:58:28.861", in UTC like the column says. */
function kqlTime(v) {
  const m = /^(\d{4}-\d\d-\d\d)T(\d\d:\d\d:\d\d)(\.\d{1,3})?\d*Z$/.exec(v);
  return m ? `${m[1]} ${m[2]}${m[3] ?? ''}` : v;
}

function prettyJson(v) {
  try {
    return JSON.stringify(JSON.parse(v), null, 2);
  } catch {
    return v;
  }
}

function kqlTable(result) {
  const kql = state.logs.kql;
  const cols = result.columns;
  const cell = (v, type, open) => {
    if (v == null) return h('td', {});
    if (type === 'datetime') return h('td', { class: 'mono', title: v }, kqlTime(v));
    if (type === 'dynamic') return h('td', { class: 'mono' }, open ? prettyJson(v) : v);
    return h('td', { class: KQL_NUMBERS.has(type) ? 'num' : null }, v);
  };
  return h('div', { class: `kql-results${kql.loading ? ' stale' : ''}`, 'aria-busy': String(kql.loading) },
    h('table', { class: 'kql-table' },
      h('thead', {}, h('tr', {},
        h('th', { class: 'kql-toggle-col' }, h('span', { class: 'sr-only' }, 'Show in full')),
        cols.map((c) => h('th', { scope: 'col', class: KQL_NUMBERS.has(c.type) ? 'num' : null, title: c.type },
          c.name, c.type === 'datetime' ? h('span', { class: 'kql-unit' }, ' UTC') : null)))),
      h('tbody', {}, result.rows.map((row, i) => {
        const open = kql.open.has(i);
        return h('tr', { class: open ? 'open' : null },
          h('td', { class: 'kql-toggle-col' },
            h('button', {
              type: 'button',
              id: `kql-row-${i}`,
              class: 'icon-btn kql-toggle',
              'aria-expanded': String(open),
              'aria-label': `Row ${i + 1} in full`,
              onClick: () => {
                if (open) kql.open.delete(i);
                else kql.open.add(i);
                renderLayout();
              },
            }, icon('chevronDown', 12))),
          cols.map((c, j) => cell(row[j], c.type, open)));
      }))));
}

async function copyKql(result) {
  const flat = (v) => (v ?? '').replace(/[\t\r\n]+/g, ' ');
  const lines = [result.columns.map((c) => flat(c.name)), ...result.rows.map((r) => r.map(flat))].map((r) => r.join('\t'));
  try {
    await navigator.clipboard.writeText(lines.join('\n'));
    toast(`Copied ${plural(result.rows.length, 'row', 'rows')}`);
  } catch {
    toast('Couldn’t copy');
  }
}

// ---------- Request flow (find by correlation ID) ----------

/** "Find by ID" box, in Log Search and at the top of the flow view. */
function findById(inputId) {
  const flow = state.flow;
  let value = inputId === 'flow-id-again' ? flow.id : '';
  const input = h('input', {
    id: inputId,
    type: 'search',
    class: 'mono',
    placeholder: 'Correlation ID, operation ID or request ID',
    value,
    maxlength: '128',
    autocomplete: 'off',
    spellcheck: 'false',
    onInput: (e) => {
      value = e.target.value;
    },
  });
  return h('form', {
    class: 'find-id',
    onSubmit: (e) => {
      e.preventDefault();
      const id = (e.currentTarget.querySelector('input')?.value ?? value).trim();
      if (!/^[A-Za-z0-9._|:-]{1,128}$/.test(id)) {
        toast('That doesn’t look like a correlation ID: use letters, digits and - _ . | : only.');
        return;
      }
      openFlow(id, null);
    },
  },
    h('div', { class: 'field find-field' },
      h('label', { for: inputId }, 'Find a request by ID'),
      h('div', { class: 'search' }, icon('search', 14), input)),
    h('button', { type: 'submit', class: 'primary-btn', disabled: flow.loading }, flow.loading && inputId === 'flow-id-again' ? 'Finding…' : 'Find'),
    h('p', { class: 'find-hint' }, 'Searches every Application Insights resource you can read: correlation IDs your apps log, operation IDs and request IDs.'));
}

/** Opens the flow view for an ID. `sourceId` narrows the search to one resource when it's known. */
function openFlow(id, sourceId) {
  state.view = 'flow';
  state.renaming = null;
  state.flow = { ...freshFlow(), id, sourceId: sourceId ?? null, range: state.flow.range };
  renderLayout();
  runFlow();
}

async function runFlow() {
  const flow = state.flow;
  const seq = ++flowSeq;
  flow.loading = true;
  flow.error = null;
  renderLayout();
  try {
    const result = await api.searchCorrelation(state.tenantId, flow.id, flow.range, flow.sourceId);
    if (seq !== flowSeq) return;
    flow.result = result;
    flow.index = 0;
  } catch (e) {
    if (seq === flowSeq) flow.error = asError(e);
  } finally {
    if (seq === flowSeq) {
      flow.loading = false;
      renderLayout();
    }
  }
}

function duration(ms) {
  if (ms == null) return '—';
  if (ms < 1) return `${ms.toFixed(2)} ms`;
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 60000) return `${(ms / 1000).toFixed(ms < 10000 ? 2 : 1)} s`;
  return `${Math.floor(ms / 60000)} min ${Math.round((ms % 60000) / 1000)} s`;
}

function offset(ms) {
  return ms < 1000 ? `+${Math.round(ms)} ms` : `+${(ms / 1000).toFixed(2)} s`;
}

function fullTime(iso) {
  return new Date(iso).toLocaleString('en-CA', { hour12: false });
}

/** A collapsible section that remembers being closed. */
function flowSection(key, title, aside, ...body) {
  const flow = state.flow;
  return h('details', {
    class: 'flow-section',
    open: !flow.closed.has(key),
    onToggle: (e) => {
      if (e.currentTarget.open) state.flow.closed.delete(key);
      else state.flow.closed.add(key);
    },
  },
    h('summary', {}, h('h2', {}, title), aside ? h('span', { class: 'flow-aside' }, aside) : null),
    h('div', { class: 'flow-body' }, body));
}

function keyValues(pairs) {
  return h('dl', { class: 'kv' }, pairs.filter(([, v]) => v != null && v !== '').map(([k, v, mono]) => [
    h('dt', {}, k),
    h('dd', { class: mono ? 'mono' : null, title: typeof v === 'string' ? v : null }, v),
  ]));
}

function statusPill(f) {
  const label = f.status === 'error' ? 'Failed' : f.status === 'warning' ? 'Warnings' : f.status === 'ok' ? 'Succeeded' : 'Unknown';
  return h('span', { class: `badge ${f.status}` }, label);
}

function exceptionBlock(item, index) {
  const flow = state.flow;
  return h('div', { class: 'exception' },
    h('p', { class: 'exception-when' }, `${fullTime(item.time)} · ${offset(item.offsetMs)}${item.role ? ` · ${item.role}` : ''}`),
    item.exception.map((part, n) => {
      const all = flow.allFrames.has(`${index}:${n}`);
      const frames = all ? part.frames : part.frames.slice(0, FRAMES_SHOWN);
      return h('div', { class: 'exception-part' },
        h('p', { class: 'exception-type' }, part.typeName || item.detail || 'Exception'),
        h('p', { class: 'exception-message' }, part.message || item.name),
        frames.length
          ? h('ol', { class: 'frames' }, frames.map((f) =>
              h('li', { class: 'frame' },
                h('span', { class: 'frame-method' }, f.method || '(unknown)'),
                f.file ? h('span', { class: 'frame-file' }, ` ${f.file}${f.line ? `:${f.line}` : ''}`) : null,
                f.assembly ? h('span', { class: 'frame-assembly' }, f.assembly) : null)))
          : null,
        part.frames.length > FRAMES_SHOWN
          ? h('button', {
              type: 'button',
              class: 'secondary-btn small',
              onClick: () => {
                const key = `${index}:${n}`;
                if (all) flow.allFrames.delete(key);
                else flow.allFrames.add(key);
                renderLayout();
              },
            }, all ? 'Show fewer frames' : `Show ${part.frames.length - FRAMES_SHOWN} more frames`)
          : null,
        part.rawStack ? h('pre', { class: 'log-full' }, part.rawStack) : null,
        !frames.length && !part.rawStack ? h('p', { class: 'muted' }, 'The app’s SDK didn’t send a stack trace for this exception.') : null);
    }));
}

function timelineItem(item, index) {
  const flow = state.flow;
  const type = FLOW_TYPE[item.itemType] ?? { label: item.itemType, glyph: 'logs' };
  const open = flow.expanded.has(index);
  const facts = [
    item.depType ? item.depType : null,
    item.target && item.target !== item.detail ? item.target : null,
    item.resultCode ? `result ${item.resultCode}` : null,
    item.durationMs != null ? duration(item.durationMs) : null,
    item.role || null,
  ].filter(Boolean);
  return h('li', { class: `crumb ${item.level}` },
    h('span', { class: `crumb-icon ${item.itemType}` }, icon(type.glyph, 13)),
    h('div', { class: 'crumb-body' },
      h('div', { class: 'crumb-head' },
        h('span', { class: `crumb-type ${item.level}` }, type.label),
        item.severity >= 3 && item.itemType !== 'request' && item.itemType !== 'dependency' ? h('span', { class: 'crumb-level' }, SEVERITY[item.severity]) : null,
        item.severity === 2 ? h('span', { class: 'crumb-level warning' }, 'Warning') : null,
        h('span', { class: 'crumb-time', title: fullTime(item.time) }, `${logTime(item.time)} · ${offset(item.offsetMs)}`)),
      h('p', { class: 'crumb-name' }, (item.name || '(no message)').split('\n')[0]),
      item.detail && item.itemType !== 'exception' && item.detail !== item.name ? h('p', { class: 'crumb-detail mono' }, item.detail) : null,
      facts.length ? h('p', { class: 'crumb-facts' }, facts.join(' · ')) : null,
      item.props.length
        ? h('button', {
            type: 'button',
            class: 'link-btn',
            'aria-expanded': String(open),
            onClick: () => {
              if (open) flow.expanded.delete(index);
              else flow.expanded.add(index);
              renderLayout();
            },
          }, open ? 'Hide properties' : `Properties (${item.props.length})`)
        : null,
      open ? keyValues(item.props.map((p) => [p.key, p.value])) : null));
}

function waterfall(f) {
  const spans = f.items.map((item, index) => ({ item, index })).filter(({ item }) => item.durationMs != null);
  if (!spans.length) return h('p', { class: 'muted' }, 'No requests or dependencies with timings were recorded.');
  const total = Math.max(1, ...spans.map(({ item }) => item.offsetMs + item.durationMs));
  return h('div', { class: 'waterfall', role: 'table', 'aria-label': 'Trace waterfall' },
    h('div', { class: 'wf-row wf-scale', role: 'row' },
      h('span', { role: 'columnheader' }, 'Span'),
      h('div', { class: 'wf-track', role: 'columnheader' }, h('span', {}, '0 ms'), h('span', {}, duration(total / 2)), h('span', {}, duration(total)))),
    spans.map(({ item }) => {
      const left = (item.offsetMs / total) * 100;
      const width = Math.max(0.6, (item.durationMs / total) * 100);
      return h('div', { class: 'wf-row', role: 'row' },
        h('span', { class: 'wf-name', role: 'cell', style: { paddingLeft: `${Math.min(item.depth, 8) * 14}px` }, title: item.name },
          h('span', { class: `wf-kind ${item.itemType}` }, icon(FLOW_TYPE[item.itemType]?.glyph ?? 'globe', 12)),
          item.name || item.detail),
        h('div', { class: 'wf-track', role: 'cell' },
          h('div', {
            class: `wf-bar${item.success === false ? ' failed' : ''}`,
            style: { left: `${left}%`, width: `${Math.min(width, 100 - left)}%` },
            title: `${item.name} · ${duration(item.durationMs)}${item.resultCode ? ` · ${item.resultCode}` : ''}`,
          }),
          h('span', { class: 'wf-label', style: { left: `${Math.min(left + width, 88)}%` } }, duration(item.durationMs))));
    }));
}

function flowView() {
  const flow = state.flow;
  const back = h('button', { type: 'button', class: 'link-btn back', onClick: () => openLogs() }, '← Log Search');
  const range = h('select', {
    id: 'flow-range',
    class: 'select',
    'aria-label': 'Time range',
    onChange: (e) => {
      flow.range = e.target.value;
      runFlow();
    },
  }, FLOW_RANGES.map(([v, label]) => h('option', { value: v, selected: v === flow.range }, label)));
  const top = h('div', { class: 'flow-top' }, back, findById('flow-id-again'), h('div', { class: 'field' }, h('label', { for: 'flow-range' }, 'Time'), range));

  const rangeLabel = (FLOW_RANGES.find(([v]) => v === flow.range)?.[1] ?? '').toLowerCase();
  if (flow.error) return h('main', { class: 'flow-area', 'data-key': 'view:flow' }, top, notice(flow.error));
  if (!flow.result) return h('main', { class: 'flow-area', 'data-key': 'view:flow' }, top, empty(null, 'Looking for that ID…', `Searching Application Insights over the ${rangeLabel}.`));
  const { flows, searched, failed } = flow.result;
  const coverage = `Searched ${plural(searched, 'resource', 'resources')}${failed ? `; ${failed} couldn’t be read` : ''}.`;
  if (!flows.length) {
    return h('main', { class: 'flow-area', 'data-key': 'view:flow' }, top,
      empty('search', 'No requests found for that ID', `Nothing in the ${rangeLabel} carries it as an operation, request or correlation ID. ${coverage} Try a longer time range.`));
  }

  const f = flows[Math.min(flow.index, flows.length - 1)];
  const root = f.root != null ? f.items[f.root] : null;
  const exceptions = f.items.map((item, index) => ({ item, index })).filter(({ item }) => item.itemType === 'exception');

  const picker = flows.length > 1
    ? h('div', { class: 'field flow-picker' },
        h('label', { for: 'flow-pick' }, `${flows.length} requests carry this ID`),
        h('select', {
          id: 'flow-pick',
          class: 'select',
          onChange: (e) => {
            Object.assign(flow, { index: Number(e.target.value), expanded: new Set(), allFrames: new Set() });
            renderLayout();
          },
        }, flows.map((x, i) => h('option', { value: String(i), selected: i === flow.index },
          `${fullTime(x.startedAt)} · ${x.title.slice(0, 70)} · ${x.sourceName}`))))
    : null;

  const header = h('header', { class: 'flow-header' },
    h('div', { class: 'flow-title-row' },
      h('h1', { class: 'flow-title' }, f.title || '(untitled request)'),
      statusPill(f)),
    h('p', { class: 'flow-meta' },
      [root?.resultCode ? `${root.resultCode}` : null, duration(f.durationMs), f.apps.join(', ') || null, `started ${fullTime(f.startedAt)}`, plural(f.items.length, 'event', 'events'), f.sourceName]
        .filter(Boolean).join(' · ')),
    f.operationId
      ? h('p', { class: 'flow-op' }, 'Operation ', h('span', { class: 'mono' }, f.operationId), h('button', {
          type: 'button',
          class: 'icon-btn',
          'aria-label': 'Copy operation ID',
          title: 'Copy operation ID',
          onClick: async () => {
            try {
              await navigator.clipboard.writeText(f.operationId);
              toast('Copied');
            } catch {
              toast('Couldn’t copy');
            }
          },
        }, icon('copy', 12)))
      : h('p', { class: 'flow-op muted' }, 'Not part of a request: these items carry the ID but no operation.'),
    f.truncated ? h('p', { class: 'muted' }, `Showing the first ${f.items.length} items of a larger request.`) : null);

  const highlights = flowSection('highlights', 'Highlights', null, keyValues([
    ['Searched for', flow.id, true],
    ['Operation', root?.operation || root?.name || f.items[0]?.operation],
    ['Result', root?.resultCode],
    ['Duration', duration(f.durationMs)],
    ['Status', f.status === 'error' ? 'Failed' : f.status === 'warning' ? 'Warnings' : 'Succeeded'],
    ['App', f.apps.join(', ')],
    ['Instance', f.instances.join(', ')],
    ['URL', root?.detail, true],
    ['Resource', f.sourceName],
  ]));

  const exceptionSection = exceptions.length
    ? flowSection('exception', exceptions.length === 1 ? 'Exception' : `Exceptions (${exceptions.length})`, null,
        exceptions.map(({ item, index }) => exceptionBlock(item, index)))
    : null;

  const timeline = flowSection('timeline', 'Timeline', `${plural(f.items.length, 'event', 'events')} · oldest first`,
    h('ol', { class: 'crumbs' }, f.items.map(timelineItem)));

  const trace = flowSection('trace', 'Trace', duration(f.durationMs), waterfall(f));

  const context = flowSection('context', 'Context', null,
    keyValues([
      ['Apps', f.apps.join(', ')],
      ['Instances', f.instances.join(', ')],
      ['SDK', f.sdks.join(', ')],
      ['App version', f.appVersions.join(', ')],
      ['Operation ID', f.operationId, true],
    ]),
    root?.props.length ? h('h3', { class: 'kv-heading' }, 'Request properties') : null,
    root?.props.length ? keyValues(root.props.map((p) => [p.key, p.value])) : null);

  return h('main', { class: 'flow-area', 'data-key': 'view:flow' },
    top,
    picker,
    header,
    h('p', { class: 'flow-privacy' }, `${coverage} What’s shown stays in this window and isn’t saved.`),
    highlights,
    exceptionSection,
    timeline,
    trace,
    context);
}

// ---------- Local tab ----------

// Your own servers from ~/.ssh/hosts.conf (%USERPROFILE%\.ssh\hosts.conf on Windows), checked
// over SSH with your own keys. Ported from Lamplighter for Mac: same checks, same actions, same
// confirmation wording. The tab only shows once hosts.conf exists.

const local = {
  servers: [],
  /** alias → the last check's result */
  health: {},
  /** aliases being checked right now */
  checking: new Set(),
  loaded: false,
  error: null,
  status: 'all',
  group: null,
  selected: null,
  /** alias → { action, state: 'queued' | 'running' | 'done' | 'failed', summary, detail, licence, log: [], open } */
  runs: {},
  /** alias → { status: 'loading' | 'ready' | 'error', items } from the log folder */
  activity: {},
};

/** The Local tab's facts (from Rust), or in the browser preview those of the look being shown. */
function localFacts() {
  if (!api.isApp) return api.previewLocalInfo(isMacLook());
  return state.localInfo ?? { hostsFound: false, hostsFile: 'hosts.conf', fileManager: isMacLook() ? 'Finder' : 'File Explorer', terminals: [] };
}

/** A build with the Local tab shows it once hosts.conf exists. */
const localShown = () => Boolean(state.info.localEnabled && localFacts().hostsFound);

/** Reads local_info again. When hosts.conf has just appeared, loads the servers and shows the tab. */
async function loadLocalInfo() {
  const was = localShown();
  try {
    state.localInfo = await api.localInfo();
  } catch (e) {
    console.error(e);
  }
  if (!was && localShown()) {
    render();
    loadServers();
  }
}

/** Which terminal SSH opens, chosen in Settings and remembered on this computer. */
const TERMINAL_KEY = 'lamplighter.terminal';

/** The chosen terminal while it's installed, otherwise the default (the first). */
function chosenTerminal() {
  const list = localFacts().terminals ?? [];
  return list.find((t) => t.id === recall(TERMINAL_KEY)) ?? list[0] ?? null;
}

/** "Ghostty", "Windows Terminal", "a console window": for "Open web-01 in …". */
function inTerminal() {
  const t = chosenTerminal();
  if (!t) return 'a terminal';
  return t.id === 'console' ? 'a console window' : t.name;
}

const LOCAL_STATUSES = [
  ['all', 'All Servers'],
  ['ok', 'Healthy'],
  ['warning', 'Needs Attention'],
  ['error', 'Offline'],
];

/** "mdxone", or "3 servers" when it's more than one. */
const targetText = (names) => (names.length === 1 ? names[0] : `${names.length} servers`);
/** For more than one server, the list, as Lamplighter for Mac shows it. */
const targetList = (names) => (names.length > 1 ? `\n\n${names.join(', ')}\n\nThey run one at a time.` : '');

/** Wording from Lamplighter for Mac's Actions.swift. `confirm` takes the server names. */
const SERVER_ACTIONS = {
  update: {
    label: 'Update',
    title: 'Install Updates',
    glyph: 'upCircle',
    running: 'Installing updates…',
    waiting: 'Waiting to install updates',
    explain: 'apt upgrade, keeping your config files. Never removes packages.',
    confirm: (names) => ({
      title: `Install updates on ${targetText(names)}?`,
      body: `Runs apt upgrade and keeps your existing config files. PHP-FPM restarts automatically if PHP is updated, which can briefly interrupt requests.${targetList(names)}`,
      button: 'Install Updates',
    }),
  },
  refresh: {
    label: 'Refresh',
    title: 'Refresh Package Lists',
    glyph: 'refresh',
    running: 'Refreshing package lists…',
    waiting: 'Waiting to refresh package lists',
    explain: 'Asks apt what’s new. Changes nothing.',
    confirm: null,
  },
  restartPhp: {
    label: 'Restart PHP',
    title: 'Restart PHP-FPM',
    glyph: 'restart',
    running: 'Restarting PHP-FPM…',
    waiting: 'Waiting to restart PHP-FPM',
    explain: 'Checks the config first, then restarts each running pool.',
    confirm: (names) => ({
      title: `Restart PHP-FPM on ${targetText(names)}?`,
      body: `Requests in progress may be cut off. If the PHP-FPM config has an error, nothing is restarted.${targetList(names)}`,
      button: 'Restart PHP-FPM',
    }),
  },
  updateWordPress: {
    label: 'WordPress',
    title: 'Update WordPress',
    glyph: 'wordpress',
    running: 'Updating WordPress…',
    waiting: 'Waiting to update WordPress',
    explain: 'Backs up each site, updates core, plugins and themes with WP-CLI, then checks the site still loads.',
    confirm: (names) => ({
      title: `Update WordPress on ${targetText(names)}?`,
      body: `For each WordPress site: backs up the database, plugins and themes to ~/wp-backups on the server (keeping the last 5), then updates WordPress, plugins and themes with WP-CLI. Each site shows a maintenance page for a few seconds, and is loaded afterwards to check it still works.${targetList(names)}`,
      button: 'Update WordPress',
    }),
  },
  updateWpCli: {
    label: 'WP-CLI',
    title: 'Update WP-CLI',
    glyph: 'wrench',
    running: 'Updating WP-CLI…',
    waiting: 'Waiting to update WP-CLI',
    explain: 'Installs the latest WP-CLI after checking its SHA-512 checksum. Sites aren’t touched.',
    confirm: (names) => ({
      title: `Update WP-CLI on ${targetText(names)}?`,
      body: `Downloads the latest WP-CLI from wp-cli.org’s official builds, checks its SHA-512 checksum and that it runs, then replaces the old copy. WordPress sites aren’t changed.${targetList(names)}`,
      button: 'Update WP-CLI',
    }),
  },
  reboot: {
    label: 'Restart',
    title: 'Restart Server',
    glyph: 'power',
    running: 'Restarting, waiting for the server…',
    waiting: 'Waiting to restart',
    explain: 'Sites go offline for about a minute. Waits until it’s back.',
    confirm: (names) => ({
      title: `Restart (reboot) ${targetText(names)}?`,
      body: `${names.length === 1 ? 'Every website on this server will be offline until it comes back' : 'Every website on these servers will be offline until each comes back'}, usually about a minute.${targetList(names)}`,
      button: 'Restart Server',
      destructive: true,
    }),
  },
};

/** A command is running on it, or waiting its turn in a run across several servers. */
function serverBusy(alias) {
  const state = local.runs[alias]?.state;
  return state === 'running' || state === 'queued';
}

let localRenderQueued = false;
function scheduleLocalRender() {
  if (localRenderQueued) return;
  localRenderQueued = true;
  requestAnimationFrame(() => {
    localRenderQueued = false;
    if (state.source === 'local') renderLayout();
  });
}

/** After a server check or action: the tab pill and Check All button, then the Local view if it's showing.
 *  The toolbar is left alone while someone is typing in its search box. */
function refreshLocal() {
  if (toolbarEl) toolbarEl = morph(toolbarEl, renderToolbar());
  if (state.source === 'local') scheduleLocalRender();
}

async function loadServers() {
  try {
    local.servers = await api.localServers();
    local.error = null;
    local.selected = local.selected ?? local.servers[0]?.alias ?? null;
  } catch (e) {
    local.error = asError(e);
  }
  local.loaded = true;
  refreshLocal();
  checkAllServers();
}

/** Checks one server. `batch`: part of checkAllServers, which sends the alerts for them all. */
async function checkServer(alias, { batch = false } = {}) {
  if (local.checking.has(alias)) return;
  local.checking.add(alias);
  refreshLocal();
  try {
    local.health[alias] = await api.localCheck(alias);
  } catch (e) {
    const err = asError(e);
    local.health[alias] = { level: 'error', error: err.message, statusText: err.message, issues: [], checkedAt: new Date().toISOString() };
  } finally {
    local.checking.delete(alias);
    refreshLocal();
    api.setAttention(attentionTotal());
    if (!batch) alertServers([alias]);
  }
}

/** Every server, six at a time (each check is one SSH connection). */
async function checkAllServers() {
  const queue = local.servers.map((s) => s.alias).filter((a) => !local.checking.has(a));
  const checked = [...queue];
  const worker = async () => {
    while (queue.length) await checkServer(queue.shift(), { batch: true });
  };
  await Promise.all(Array.from({ length: Math.min(6, queue.length) }, worker));
  alertServers(checked);
}

function attentionTotal() {
  const azure = resources().filter(needsAttention).length;
  const servers = Object.values(local.health).filter((x) => x.level === 'warning' || x.level === 'error').length;
  return azure + servers;
}

/**
 * Runs one command on one server and keeps its output. Asks first unless `confirmed` (a run
 * across several servers asks once). Returns whether it worked.
 */
async function runServerAction(alias, action, { confirmed = false, select = true } = {}) {
  const spec = SERVER_ACTIONS[action];
  if (!spec || local.runs[alias]?.state === 'running') return false;
  if (!confirmed && spec.confirm && !(await confirmDialog(spec.confirm([alias])))) return false;
  local.runs[alias] = { action, state: 'running', summary: spec.running, detail: null, licence: null, log: [], open: local.runs[alias]?.open ?? false };
  ownActions.set(alias, Date.now());
  if (select) local.selected = alias;
  refreshLocal();
  let ok = false;
  try {
    const result = await api.localAction(alias, action);
    ok = result.ok;
    Object.assign(local.runs[alias], {
      state: result.ok ? 'done' : 'failed',
      summary: result.ok ? (action === 'reboot' ? 'Restarted' : `${spec.title} finished`) : `${spec.title} failed: ${result.summary}`,
      detail: result.detail ?? null,
      licence: result.licence ?? null,
      finishedAt: new Date().toISOString(),
    });
    if (!result.ok && select) toast(`${spec.title} on ${alias} failed: ${result.summary}`);
  } catch (e) {
    const err = asError(e);
    Object.assign(local.runs[alias], { state: 'failed', summary: `${spec.title} failed: ${err.message}`, finishedAt: new Date().toISOString() });
    if (select) toast(errorText(err));
  }
  refreshLocal();
  loadActivity(alias, true);
  checkServer(alias);
  return ok;
}

/** One command on several servers: asks once, then runs them one at a time, as Lamplighter for Mac does. */
async function runOnServers(action, aliases) {
  const spec = SERVER_ACTIONS[action];
  const targets = aliases.filter((a) => !serverBusy(a));
  if (!spec || !targets.length) return;
  if (spec.confirm && !(await confirmDialog(spec.confirm(targets)))) return;
  for (const a of targets) local.runs[a] = { action, state: 'queued', summary: '', detail: null, licence: null, log: [], open: false };
  refreshLocal();
  const failed = [];
  for (const a of targets) {
    if (!(await runServerAction(a, action, { confirmed: true, select: false }))) failed.push(a);
  }
  toast(failed.length
    ? `${spec.title}: ${targets.length - failed.length} of ${targets.length} worked. It didn’t work on ${failed.join(', ')}.`
    : `${spec.title} finished on ${plural(targets.length, 'server', 'servers')}.`);
}

/** A server's last few commands, from either Lamplighter (read when its panel opens, and after each run). */
function loadActivity(alias, force = false) {
  if (!force && local.activity[alias]) return;
  const previous = local.activity[alias]?.items ?? [];
  local.activity[alias] = { status: 'loading', items: previous };
  api.localActivity(alias)
    .then((items) => { local.activity[alias] = { status: 'ready', items }; })
    .catch(() => { local.activity[alias] = { status: 'error', items: previous }; })
    .finally(() => { if (state.source === 'local' && local.selected === alias) scheduleLocalRender(); });
}

async function openRunLog(file) {
  try {
    await api.localOpenLog(file);
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

async function showRunLogs() {
  try {
    await api.localShowLogs();
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

async function connect(alias) {
  try {
    await api.localConnect(alias, chosenTerminal()?.id);
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

function serverLevel(alias) {
  return local.health[alias]?.level ?? 'unknown';
}

function sortedServers() {
  return [...local.servers].sort((a, b) => {
    const la = RANK[serverLevel(a.alias)];
    const lb = RANK[serverLevel(b.alias)];
    if (la !== lb && (la >= 2 || lb >= 2)) return lb - la;
    return a.alias.localeCompare(b.alias, undefined, { numeric: true, sensitivity: 'base' });
  });
}

/** The Local tab's selectionInView. */
function serverInView() {
  const list = visibleServers();
  if (list.length && !list.some((s) => s.alias === local.selected)) local.selected = list[0].alias;
}

function visibleServers() {
  const q = state.search.trim().toLowerCase();
  return sortedServers().filter((s) => {
    if (local.status !== 'all' && serverLevel(s.alias) !== local.status) return false;
    if (local.group !== null && s.group !== local.group) return false;
    return !q || [s.alias, s.summary, s.group, s.address].some((v) => v?.toLowerCase().includes(q));
  });
}

const usage = (percent, high = 75, critical = 90) => (percent >= critical ? 'error' : percent >= high ? 'warning' : 'ok');
const kbText = (kb) => {
  const gb = kb / 1048576;
  return gb >= 100 ? `${gb.toFixed(0)} GB` : gb >= 1 ? `${gb.toFixed(1)} GB` : `${(kb / 1024).toFixed(0)} MB`;
};
const uptimeText = (s) => {
  if (s == null) return '—';
  const d = Math.floor(s / 86400);
  const hr = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  return d > 0 ? `${d}d ${hr}h` : hr > 0 ? `${hr}h ${m}m` : `${m}m`;
};

/** Disk(s), memory and (when there is any) swap, as rings. */
function serverRings(h) {
  if (!h || h.error) return [];
  const rings = (h.shownFilesystems ?? []).map((fs) => ({
    label: fs.mount === '/' ? 'Disk' : fs.mount,
    percent: fs.percent,
    level: usage(fs.percent),
    detail: `${kbText(fs.usedKb)} of ${kbText(fs.sizeKb)}`,
  }));
  if (h.memory) {
    rings.push({ label: 'Memory', percent: h.memory.percent, level: usage(h.memory.percent), detail: `${kbText(h.memory.totalKb - h.memory.availableKb)} of ${kbText(h.memory.totalKb)}` });
    if (h.memory.swapTotalKb > 0) {
      rings.push({ label: 'Swap', percent: h.memory.swapPercent, level: usage(h.memory.swapPercent, 50, 80), detail: `${kbText(h.memory.swapTotalKb - h.memory.swapFreeKb)} of ${kbText(h.memory.swapTotalKb)}` });
    }
  }
  return rings;
}

function serverActionButton(alias, action, className, disabled, id) {
  const spec = SERVER_ACTIONS[action];
  return h('button', {
    id,
    type: 'button',
    class: `${className}${action === 'reboot' ? ' caution' : ''}`,
    title: spec.title,
    'aria-label': `${spec.title} on ${alias}`,
    disabled: disabled || serverBusy(alias),
    onClick: (e) => {
      e.stopPropagation();
      runServerAction(alias, action);
    },
  }, icon(spec.glyph, 16), spec.label);
}

function connectButton(alias, className, id) {
  return h('button', {
    id,
    type: 'button',
    class: className,
    title: `Open ${alias} in ${inTerminal()}`,
    'aria-label': `Connect to ${alias} in ${inTerminal()}`,
    disabled: !api.isApp,
    onClick: (e) => {
      e.stopPropagation();
      connect(alias);
    },
  }, icon('terminal', 16), 'SSH');
}

function serverCard(s) {
  const h_ = local.health[s.alias];
  const run = local.runs[s.alias];
  const selected = local.selected === s.alias;
  const checking = local.checking.has(s.alias) && !h_;
  const offline = h_?.level === 'error';
  let status;
  let statusClass;
  if (run?.state === 'queued') {
    status = SERVER_ACTIONS[run.action].waiting;
    statusClass = 'running';
  } else if (run?.state === 'running' || run?.state === 'failed') {
    status = run.summary;
    statusClass = run.state === 'running' ? 'running' : 'error';
  } else if (!h_) {
    status = checking ? 'Checking…' : 'Not checked yet';
    statusClass = 'unknown';
  } else {
    status = h_.statusText;
    statusClass = h_.level === 'ok' ? 'ok' : h_.level;
  }
  const rings = serverRings(h_).slice(0, 2);
  return h('article', {
    'data-key': `server:${s.alias}`,
    class: `card${selected ? ' selected' : ''}`,
    onClick: () => {
      if (local.selected === s.alias) return;
      local.selected = s.alias;
      resetDetailScroll = true;
      renderLayout();
    },
    onDblclick: () => connect(s.alias),
  },
    h('div', { class: 'card-head' },
      h('span', { class: 'glyph' }, icon('server', 30, 1.7)),
      h('div', { class: 'card-title' },
        h('h3', {}, h('button', { type: 'button', class: 'name-btn', 'aria-pressed': String(selected), title: s.alias }, s.alias)),
        h('p', { class: 'card-sub', title: s.summary || s.hostName }, s.summary || s.hostName)),
      checking || local.checking.has(s.alias) ? h('span', { class: 'spinner small', 'aria-label': 'Checking' }) : dot(serverLevel(s.alias))),
    h('p', { class: `status-line ${statusClass}`, title: status }, status),
    h('div', { class: 'metrics' }, rings.length ? rings.map(smallRing) : h('span', { class: 'muted' }, offline ? 'Couldn’t connect' : ' ')),
    h('div', { class: 'card-actions' },
      serverActionButton(s.alias, 'update', 'card-btn', offline),
      serverActionButton(s.alias, 'reboot', 'card-btn', offline),
      connectButton(s.alias, 'card-btn')),
  );
}

function localSidebar() {
  const all = local.servers;
  const rows = LOCAL_STATUSES.map(([id, label]) =>
    sideRow({
      label,
      count: id === 'all' ? all.length : all.filter((s) => serverLevel(s.alias) === id).length,
      glyph: id === 'all' ? icon('grid', 16) : dot(id),
      current: local.status === id && local.group === null,
      onClick: () => {
        local.status = id;
        local.group = null;
        serverInView();
        renderLayout();
      },
    }));
  const groups = [...new Set(all.map((s) => s.group))];
  const groupRows = groups.length > 1 || groups[0]
    ? groups.map((g) =>
        sideRow({
          label: g || 'Ungrouped',
          count: all.filter((s) => s.group === g).length,
          glyph: icon('layers', 16),
          current: local.group === g,
          onClick: () => {
            local.group = local.group === g ? null : g;
            local.status = 'all';
            serverInView();
            renderLayout();
          },
        }))
    : [];
  const checked = Object.values(local.health).map((x) => x.checkedAt).filter(Boolean).sort().pop();
  return h('aside', { class: 'sidebar' },
    h('nav', { 'aria-label': 'Server status' }, h('ul', { class: 'side-list' }, rows)),
    groupRows.length ? h('nav', { 'aria-labelledby': 'groups-heading' }, h('h2', { id: 'groups-heading', class: 'side-heading' }, 'Groups'), h('ul', { class: 'side-list' }, groupRows)) : null,
    h('div', { class: 'side-spacer' }),
    h('div', { class: 'side-bottom' }, sideUpdate(), h('div', {
      class: 'side-footer', 'data-tip-narrow': true, 'data-tip-side': 'right',
      'data-tip': `Servers from ${localFacts().hostsFile}\n${local.checking.size ? `Checking ${local.checking.size}…` : checked ? `Checked ${ago(checked)}` : `Checks every ${CHECK_EVERY_MINUTES} min`}`,
    },
      h('span', { class: local.error ? 'bad' : 'ok' }, icon('server', 15)),
      h('div', {},
        h('strong', { title: 'Your SSH servers. Edit this file to add or change them.' }, `Servers from ${localFacts().hostsFile}`),
        h('span', {}, local.checking.size ? `Checking ${local.checking.size}…` : checked ? `Checked ${ago(checked)} · every ${CHECK_EVERY_MINUTES} min` : `Checks every ${CHECK_EVERY_MINUTES} min`)))),
  );
}

function localGrid() {
  const list = visibleServers();
  const title = local.group !== null ? local.group || 'Ungrouped' : LOCAL_STATUSES.find(([id]) => id === local.status)?.[1];
  let content;
  if (local.error) {
    content = empty('server', 'Couldn’t read your server list', `${local.error.message}${local.error.ref ? ` Reference: ${local.error.ref}.` : ''}`);
  } else if (!local.loaded) {
    content = empty(null, 'Loading servers…');
  } else if (!local.servers.length) {
    content = empty('server', 'No servers yet', `Add a Host entry for each server to ${localFacts().hostsFile}, and they show up here.`);
  } else if (!list.length) {
    content = state.search ? empty('search', 'No matches', `Nothing matches “${state.search}”.`) : empty('check', 'Nothing here', 'No servers match this filter.');
  } else {
    content = h('div', { class: cardsClass() }, list.map(serverCard));
  }
  return roving(h('main', { class: 'grid-area', 'data-key': 'view:local', onKeydown: cardKeys },
    h('div', { class: 'grid-head' },
      h('div', {},
        h('h1', {}, title),
        local.servers.length ? h('p', {}, `${plural(list.length, 'server', 'servers')} · problems first`) : null),
      local.servers.length ? h('div', { class: 'grid-tools' }, commandsMenu(list), layoutSwitch()) : null),
    cardsHint(),
    content));
}

/** Commands for every server shown (all of them, or a group or filter), as in Lamplighter for Mac's toolbar. */
function commandsMenu(shown) {
  const names = shown.map((x) => x.alias);
  const ready = names.filter((a) => local.health[a] && !local.health[a].error && !serverBusy(a));
  const fpm = ready.filter((a) => local.health[a].php?.some((p) => p.runner.includes('fpm')));
  const reboot = ready.filter((a) => local.health[a].reboot);
  const all = names.length === local.servers.length;
  const count = (n) => (all && n === names.length ? `all ${plural(n, 'server', 'servers')}` : plural(n, 'server', 'servers'));
  const item = (action, label, targets, extra = {}) => ({
    label,
    glyph: SERVER_ACTIONS[action].glyph,
    hint: SERVER_ACTIONS[action].explain,
    disabled: !targets.length,
    onSelect: () => runOnServers(action, targets),
    ...extra,
  });
  return menuButton({
    id: 'local-commands',
    label: 'Commands',
    glyph: 'chevronDown',
    className: 'secondary-btn small menu-btn',
    ariaLabel: all ? 'Commands for all servers' : 'Commands for the servers shown',
    items: [
      all ? null : { heading: `For the ${plural(names.length, 'server', 'servers')} shown` },
      item('update', ready.length ? `Update ${count(ready.length)}…` : 'Update servers…', ready),
      item('restartPhp', fpm.length ? `Restart PHP-FPM on ${count(fpm.length)}…` : 'Restart PHP-FPM…', fpm),
      item('refresh', ready.length ? `Refresh package lists on ${count(ready.length)}` : 'Refresh package lists', ready),
      'separator',
      item('reboot', reboot.length ? `Restart ${plural(reboot.length, 'server', 'servers')} needing a reboot…` : 'No servers need a reboot', reboot, { danger: true }),
    ],
  });
}

function listSurface(title, aside, rows, more) {
  return surface(title, aside, h('ul', { class: 'plain-list' }, rows), more ? h('p', { class: 'expiry-summary' }, more) : null);
}

function row(level, main, meta, extra) {
  return h('li', { class: 'plain-row' }, level ? dot(level) : null, h('div', { class: 'plain-text' }, h('p', { class: 'plain-main' }, main), meta ? h('p', { class: 'plain-meta' }, meta) : null), extra ?? null);
}

/** A section the issue buttons can scroll to. */
function anchored(el, id) {
  if (el) {
    el.id = id;
    el.tabIndex = -1;
  }
  return el;
}

function showSection(id) {
  const el = document.getElementById(id);
  if (!el) return;
  el.scrollIntoView({ block: 'start', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
  el.focus({ preventScroll: true });
}

/** "6.8.1" is older than "6.9". */
function versionOlder(a, b) {
  const pa = String(a).split('.').map((n) => parseInt(n, 10) || 0);
  const pb = String(b).split('.').map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    if ((pa[i] ?? 0) !== (pb[i] ?? 0)) return (pa[i] ?? 0) < (pb[i] ?? 0);
  }
  return false;
}

function tag(level, text) {
  return h('span', { class: `tag-pill ${level}` }, text);
}

const hasFpm = (hl) => Boolean(hl?.php?.some((p) => p.runner.includes('fpm')));

/** Everything that isn't a main button: the rarer commands, a check, and the saved logs. */
function moreMenu(s, hl, offline) {
  const busy = serverBusy(s.alias);
  const command = (action, label) => ({
    label,
    glyph: SERVER_ACTIONS[action].glyph,
    hint: SERVER_ACTIONS[action].explain,
    disabled: offline || busy,
    onSelect: () => runServerAction(s.alias, action),
  });
  return menuButton({
    id: 'srv-more',
    label: 'More',
    glyph: 'more',
    className: 'strip-btn',
    ariaLabel: `More commands for ${s.alias}`,
    items: [
      command('refresh', 'Refresh package lists'),
      hasFpm(hl) ? command('restartPhp', 'Restart PHP-FPM…') : null,
      hl?.canUpdateWordPress ? command('updateWordPress', 'Update WordPress…') : null,
      hl?.wpcli && !hl.wpcli.fromPackage ? command('updateWpCli', 'Update WP-CLI…') : null,
      'separator',
      { label: 'Check now', glyph: 'stethoscope', disabled: local.checking.has(s.alias), onSelect: () => checkServer(s.alias) },
      { label: `Show logs in ${localFacts().fileManager}`, glyph: 'folder', disabled: !api.isApp, onSelect: showRunLogs },
    ],
  });
}

/** The command running or just finished: one status line, with its output a click away. */
function runCard(alias, run) {
  if (!run) return null;
  const spec = SERVER_ACTIONS[run.action];
  const active = serverBusy(alias);
  const last = [...run.log].reverse().find((l) => l.trim()) ?? '';
  const title = run.state === 'queued'
    ? spec.waiting
    : run.state === 'running' ? spec.running : run.licence ? `${spec.title} finished. Some updates need a licence` : run.summary;
  let line;
  if (run.state === 'queued') line = h('p', { class: 'run-line' }, 'It runs after the servers before it.');
  else if (active) line = h('p', { class: 'run-line mono' }, last || 'Connecting…');
  else if (run.licence) line = h('p', { class: 'run-line licence', title: 'These paid plugins or themes refused the download. Activate their licence on each site listed, or remove them if they’re no longer used.' }, run.licence);
  else line = h('p', { class: 'run-line' }, run.detail ?? `Ran ${ago(run.finishedAt)}`);
  const mark = active
    ? h('span', { class: 'spinner small', 'aria-hidden': 'true' })
    : dot(run.state === 'failed' ? 'error' : run.licence ? 'warning' : 'ok');
  const toggle = run.state === 'queued' ? null : h('button', {
    id: 'run-toggle',
    type: 'button',
    class: 'link-btn',
    'aria-expanded': String(Boolean(run.open)),
    'aria-controls': 'run-output',
    onClick: () => { run.open = !run.open; renderLayout(); },
  }, run.open ? 'Hide output' : 'View output');
  const dismiss = active ? null : h('button', {
    id: 'run-dismiss',
    type: 'button',
    class: 'icon-btn',
    'aria-label': 'Dismiss',
    title: api.isApp ? 'Dismiss. The output stays in Recent activity.' : 'Dismiss',
    onClick: () => { delete local.runs[alias]; renderLayout(); },
  }, icon('close', 14));
  return h('section', { class: `surface run ${run.state}${run.licence ? ' needs-licence' : ''}`, 'aria-label': `${spec.title} on ${alias}` },
    h('div', { class: 'run-head' }, mark, h('div', { class: 'run-text' }, h('p', { class: 'run-title', role: 'status' }, title), line), toggle, dismiss),
    run.open ? h('pre', { id: 'run-output', class: 'log-full run-log' }, run.log.length ? run.log.join('\n') : 'Connecting…') : null);
}

/** The button that deals with an issue, as Lamplighter for Mac pairs them, or null. */
function issueFix(s, hl, issue, offline, shown) {
  const busy = serverBusy(s.alias);
  const run = (action, label) => h('button', { type: 'button', class: 'secondary-btn small issue-fix', disabled: offline || busy, onClick: () => runServerAction(s.alias, action) }, label);
  const view = (id, label) => (shown.has(id) ? h('button', { type: 'button', class: 'secondary-btn small issue-fix', onClick: () => showSection(id) }, label) : null);
  const ssh = () => h('button', { type: 'button', class: 'secondary-btn small issue-fix', disabled: !api.isApp, title: `Open ${s.alias} in ${inTerminal()}`, onClick: () => connect(s.alias) }, 'SSH');
  switch (issue.kind) {
    case 'securityUpdates': return view('srv-updates', 'View updates');
    case 'phpRestart': return run('restartPhp', 'Restart PHP');
    case 'reboot': return run('reboot', 'Restart');
    case 'wpcliOutdated': return run('updateWpCli', 'Update WP-CLI');
    case 'wordpressCore': return hl.canUpdateWordPress ? run('updateWordPress', 'Update WordPress') : view('srv-wordpress', 'View WordPress');
    case 'unsupportedPhp': return view('srv-runtimes', 'View PHP');
    case 'siteDown':
    case 'certExpiring': return view('srv-websites', 'View websites');
    case 'container':
    case 'pm2':
    case 'failedService': return view('srv-services', 'View services');
    case 'disk':
    case 'memory':
    case 'certRenewal':
    case 'logrotateConfig': return ssh();
    default: return null;
  }
}

function issueRow(level, title, detail, fix) {
  return h('li', { class: `issue${level === 'info' ? ' info' : ''}` }, dot(level), h('div', { class: 'issue-text' }, h('p', { class: 'issue-title' }, title), detail ? h('p', { class: 'issue-detail' }, detail) : null), fix);
}

/** Each WordPress site with its plugin and theme updates, and WP-CLI on this server. */
function wordpressSurface(s, hl, offline) {
  const sites = hl.wordpress ?? [];
  if (!sites.length) return null;
  const busy = serverBusy(s.alias);
  const latest = hl.wordpressLatest;
  const updateAll = hl.canUpdateWordPress
    ? h('button', { type: 'button', class: 'secondary-btn small', disabled: offline || busy, title: SERVER_ACTIONS.updateWordPress.explain, onClick: () => runServerAction(s.alias, 'updateWordPress') }, 'Update WordPress…')
    : plural(sites.length, 'site', 'sites');
  const cli = hl.wpcli
    ? h('div', { class: 'wp-cli', title: hl.wpcli.path },
        icon('terminal', 14),
        h('span', { class: 'wp-cli-name' }, `WP-CLI ${hl.wpcli.version}`),
        hl.wpcliOutdated ? tag('warning', `${hl.wpcliLatest} available`) : hl.wpcliLatest ? tag('ok', 'Up to date') : null,
        hl.wpcli.fromPackage ? h('span', { class: 'wp-cli-note' }, 'from a system package') : null,
        hl.wpcliOutdated
          ? h('button', { type: 'button', class: 'secondary-btn small', disabled: offline || busy, title: SERVER_ACTIONS.updateWpCli.explain, onClick: () => runServerAction(s.alias, 'updateWpCli') }, 'Update WP-CLI…')
          : null)
    : h('p', { class: 'wp-note' }, 'WP-CLI isn’t installed on this server. Install it (wp-cli.org) to see plugin updates and update WordPress from Lamplighter.');
  const site = (w) => {
    const behind = latest && versionOlder(w.version, latest);
    const updates = [...(w.plugins ?? []).map((u) => ['Plugin', u]), ...(w.themes ?? []).map((u) => ['Theme', u])];
    let status;
    if (w.cliState === 0) status = h('p', { class: 'wp-note' }, 'Install WP-CLI on the server to see plugin and theme updates.');
    else if (w.cliState === 2) status = h('p', { class: 'wp-note warn' }, 'WP-CLI couldn’t read this site. Its database may be unreachable or wp-config.php may have an error.');
    else if (!updates.length) status = h('p', { class: 'wp-note' }, icon('check', 13, 2.6), 'Plugins and themes are up to date');
    else {
      status = [
        h('ul', { class: 'wp-updates', 'aria-label': `Updates for ${w.name}` }, updates.slice(0, 8).map(([kind, u]) =>
          h('li', {}, h('span', { class: 'wp-kind' }, kind), h('span', { class: 'wp-name', title: u.name }, u.name), h('span', { class: 'wp-ver mono' }, `${u.current} → ${u.available}`)))),
        updates.length > 8 ? h('p', { class: 'wp-note' }, `and ${updates.length - 8} more`) : null,
      ];
    }
    return h('div', { class: 'wp-site' },
      h('div', { class: 'wp-site-head' }, h('p', { class: 'wp-site-name' }, w.name), behind ? tag('warning', `${w.version} → ${latest}`) : tag('ok', `WordPress ${w.version}`)),
      h('p', { class: 'wp-site-path mono' }, w.path),
      status);
  };
  return anchored(surface('WordPress', updateAll, cli, sites.map(site)), 'srv-wordpress');
}

/** The last few commands run on this server, from the log folder (on a Mac, by either Lamplighter). */
function activitySurface(alias) {
  queueMicrotask(() => loadActivity(alias));
  const entry = local.activity[alias];
  const finder = h('button', { type: 'button', class: 'link-btn', disabled: !api.isApp, onClick: showRunLogs }, `Show in ${localFacts().fileManager}`);
  let content;
  if (!entry || (entry.status === 'loading' && !entry.items.length)) content = h('p', { class: 'all-clear' }, 'Reading the activity log…');
  else if (entry.status === 'error' && !entry.items.length) content = h('p', { class: 'all-clear' }, 'Couldn’t read the activity log.');
  else if (!entry.items.length) content = h('p', { class: 'all-clear' }, 'Commands you run on this server will show up here.');
  else {
    content = h('ul', { class: 'plain-list' }, entry.items.map((e) => row(e.ok ? 'ok' : 'error', e.status, ago(e.at),
      e.file ? h('button', { type: 'button', class: 'link-btn', disabled: !api.isApp, 'aria-label': `Open the output: ${e.status}, ${ago(e.at)}`, onClick: () => openRunLog(e.file) }, 'Open') : null)));
  }
  return surface('Recent activity', finder, content);
}

function localDetail() {
  const s = local.servers.find((x) => x.alias === local.selected);
  if (!s) return h('section', { class: 'detail', 'data-key': 'detail:none' }, empty('server', 'No server selected', `Click a server to see its health. Double-click to open it in ${inTerminal()}.`));
  const hl = local.health[s.alias];
  const run = local.runs[s.alias];
  const level = serverLevel(s.alias);
  const offline = hl?.level === 'error';

  const head = h('div', { class: 'detail-head' },
    h('span', { class: 'glyph' }, icon('server', 40, 1.6)),
    h('div', { class: 'detail-title' },
      h('div', { class: 'detail-name' }, dot(level, true), h('h2', { id: 'detail-name' }, s.alias)),
      h('p', { class: 'detail-sub' }, [s.summary || s.hostName, hl?.php?.[0] ? `PHP ${hl.php[0].branch}` : null].filter(Boolean).join(' · ')),
      h('p', { class: 'detail-address' }, h('span', { class: 'mono' }, s.address), copyButton(`ssh ${s.alias}`, 'Copy the SSH command'))),
    h('span', { class: `badge ${level}` }, level === 'error' ? 'Offline' : BADGE[level]));

  const facts = hl && !hl.error
    ? h('div', { class: 'facts' },
        [['System', hl.os || '—'], ['Uptime', uptimeText(hl.uptimeSeconds)], ['Load', hl.load ? hl.load.split(' ').join(' · ') : '—'], ['Web', (hl.web ?? []).join(', ') || '—']]
          .map(([k, v]) => h('div', { class: 'fact' }, h('span', { class: 'fact-label' }, k), h('span', { class: 'fact-value', title: v }, v))))
    : null;

  // The three things people do most; everything else is under More.
  const main = h('div', { class: 'strip main' },
    serverActionButton(s.alias, 'update', 'strip-btn prominent', offline, 'srv-update'),
    serverActionButton(s.alias, 'reboot', 'strip-btn', offline, 'srv-reboot'),
    connectButton(s.alias, 'strip-btn', 'srv-ssh'),
    moreMenu(s, hl, offline));

  const body = [];
  if (!hl) {
    body.push(surface('Health', null, h('p', { class: 'all-clear' }, local.checking.has(s.alias) ? 'Checking over SSH…' : 'Not checked yet.')));
  } else if (hl.error) {
    body.push(notice({ message: `Couldn’t check ${s.alias}: ${hl.error}`, ref: null }));
  } else {
    const services = [
      ...(hl.failedUnits ?? []).map((u) => row('error', u.replace('.service', ''), 'systemd service failed')),
      ...(hl.containers ?? []).map((c) => row(c.problem ? 'error' : c.state === 'running' ? 'ok' : 'unknown', c.name, `Docker · ${c.problem ?? c.state}${c.image ? ` · ${c.image}` : ''}`)),
      ...(hl.pm2 ?? []).map((a) => row(a.problem ? 'warning' : a.status === 'online' ? 'ok' : 'unknown', a.name, `PM2 as ${a.user} · ${a.problem ?? a.status}${a.nodeVersion ? ` · Node ${a.nodeVersion}` : ''}`)),
    ];
    const runtimes = [
      ...(hl.php ?? []).map((p) => row(p.needsRestart ? 'warning' : null, `PHP ${p.version}`, `${p.runner}${p.needsRestart ? ' · needs restart' : ''}`)),
      ...(hl.runtimes ?? []).map((r) => row(null, `${r.name} ${r.version}`, r.path)),
      // With WordPress sites it's shown under WordPress instead.
      ...(hl.wpcli && !hl.wordpress?.length ? [row(null, `WP-CLI ${hl.wpcli.version}`, `${hl.wpcli.path}${hl.wpcli.fromPackage ? ' · from a system package' : ''}`)] : []),
    ];
    const shown = new Set([
      hl.pending?.length ? 'srv-updates' : null,
      hl.wordpress?.length ? 'srv-wordpress' : null,
      hl.websites?.length ? 'srv-websites' : null,
      services.length ? 'srv-services' : null,
      runtimes.length ? 'srv-runtimes' : null,
    ].filter(Boolean));

    // Issues, each with the button that deals with it, then two things worth knowing that aren't problems.
    const rows = hl.issues.map((i) => issueRow(i.level, i.title, i.detail, issueFix(s, hl, i, offline, shown)));
    const routine = hl.updates - hl.securityUpdates;
    if (routine > 0) {
      const first = hl.pending?.find((p) => !p.security);
      rows.push(issueRow('info', plural(routine, 'package update available', 'package updates available'), first ? `${first.name}, ${first.oldVersion} → ${first.newVersion}` : 'Not security fixes',
        shown.has('srv-updates') ? h('button', { type: 'button', class: 'secondary-btn small issue-fix', onClick: () => showSection('srv-updates') }, 'View updates') : null));
    }
    const wpSites = hl.wordpress ?? [];
    const wpUpdates = wpSites.reduce((n, w) => n + (w.plugins?.length ?? 0) + (w.themes?.length ?? 0), 0);
    if (wpUpdates > 0) {
      const withUpdates = wpSites.filter((w) => w.plugins?.length || w.themes?.length).length;
      rows.push(issueRow('info', plural(wpUpdates, 'WordPress plugin or theme update', 'WordPress plugin and theme updates'), `Across ${withUpdates} of ${plural(wpSites.length, 'WordPress site', 'WordPress sites')}`,
        hl.canUpdateWordPress
          ? h('button', { type: 'button', class: 'secondary-btn small issue-fix', disabled: offline || serverBusy(s.alias), onClick: () => runServerAction(s.alias, 'updateWordPress') }, 'Update WordPress')
          : h('button', { type: 'button', class: 'secondary-btn small issue-fix', onClick: () => showSection('srv-wordpress') }, 'View WordPress')));
    }
    body.push(surface('Issues', hl.issues.length ? `${hl.issues.length} found · checked ${ago(hl.checkedAt)}` : `checked ${ago(hl.checkedAt)}`,
      hl.issues.length ? null : h('p', { class: 'all-clear' }, icon('check', 15, 2.6), 'No issues found.'),
      rows.length ? h('ul', { class: 'issues' }, rows) : null));

    const rings = serverRings(hl);
    if (rings.length) {
      body.push(surface('Resources', null, h('div', { class: 'donuts' }, rings.map((ring) =>
        h('div', { class: 'donut' }, h('div', { class: 'donut-ring' }, ringSvg(ring.percent, ring.level, 76), h('span', {}, `${ring.percent}%`)), h('span', { class: 'donut-label' }, ring.label), h('span', { class: 'donut-detail' }, ring.detail))))));
    }

    body.push(wordpressSurface(s, hl, offline));

    if (hl.pending?.length) {
      const list = hl.pending.slice(0, 25);
      body.push(anchored(listSurface('Updates waiting', `${hl.updates} · ${hl.securityUpdates} security`, list.map((p) =>
        row(p.security ? 'warning' : null, p.name, `${p.oldVersion} → ${p.newVersion}${p.security ? ' · security' : ''}`)), hl.pending.length > list.length ? `${hl.pending.length - list.length} more` : null), 'srv-updates'));
    }

    if (hl.websites?.length) {
      const siteLevel = (w) => (w.check ? (w.check.outcome === 'up' ? 'ok' : w.check.outcome === 'down' ? 'error' : w.check.outcome === 'warning' ? 'warning' : 'unknown') : 'unknown');
      body.push(anchored(listSurface('Websites', plural(hl.websites.length, 'domain', 'domains'), hl.websites.map((w) =>
        row(siteLevel(w), w.domain, [
          w.check?.summary,
          w.certDaysLeft != null ? (w.certDaysLeft < 0 ? 'certificate expired' : `certificate ${w.certDaysLeft} days`) : w.ssl ? null : 'no HTTPS',
          w.wordpress ? `WordPress ${w.wordpress}` : null,
        ].filter(Boolean).join(' · ')))), 'srv-websites'));
    }

    if (services.length) body.push(anchored(listSurface('Services', null, services), 'srv-services'));
    if (runtimes.length) body.push(anchored(listSurface('Runtimes', null, runtimes), 'srv-runtimes'));
  }
  body.push(activitySurface(s.alias));

  return h('section', { class: 'detail', 'data-key': `detail:server:${s.alias}`, 'aria-labelledby': 'detail-name' }, head, facts, main, runCard(s.alias, run), ...body.filter(Boolean));
}

function localView() {
  return h('div', { class: 'layout' }, localSidebar(), localGrid(), resizable(localDetail()));
}

// ---------- The detail panel's width ----------
// Drag the panel's left edge, or focus it and use the arrow keys. The width is a CSS variable on <html>,
// which renders never replace, so a render can't reset it; the CSS keeps it in bounds as the window changes.

/** The width in CSS pixels, remembered on this computer; empty for the default. */
const PANEL_WIDTH_KEY = 'lamplighter.panelWidth';
/** Keep these in step with .detail's min-width and max-width and .grid-area's min-width in styles.css. */
const PANEL_MIN = 340;
const PANEL_MAX = 960;
const CARDS_MIN = 360;
/** One arrow key press; four with Shift. */
const PANEL_STEP = 16;
/** The drag in progress: { id, startX, startWidth, scale, max, width, before }. */
let panelDrag = null;
/** A render that came during a drag (new results, SSH output); it happens when the drag ends. */
let renderAfterDrag = false;

function setPanelWidth(width) {
  if (width) document.documentElement.style.setProperty('--detail-width', `${width}px`);
  else document.documentElement.style.removeProperty('--detail-width');
}

{
  const saved = Number(recall(PANEL_WIDTH_KEY));
  setPanelWidth(saved >= PANEL_MIN ? Math.min(saved, PANEL_MAX) : null);
}

function savePanelWidth(width) {
  setPanelWidth(width);
  remember(PANEL_WIDTH_KEY, width ? String(width) : '');
  syncPanelHandle();
}

/**
 * The panel's width now and the widest it can be in this window, in CSS pixels, and screen pixels per
 * CSS pixel: the Windows look zooms the page, and pointer positions are in screen pixels.
 */
function panelBounds() {
  const panel = layoutEl?.querySelector('.detail');
  const cards = layoutEl?.querySelector('.grid-area');
  if (!panel || !cards) return null;
  const width = panel.offsetWidth;
  return {
    width,
    max: Math.max(PANEL_MIN, Math.min(PANEL_MAX, width + cards.offsetWidth - CARDS_MIN)),
    scale: panel.getBoundingClientRect().width / width || 1,
  };
}

/** Tells assistive technology the width and how far it can go, after a render, a resize or a change. */
function syncPanelHandle() {
  const handle = layoutEl?.querySelector('.panel-handle');
  const bounds = handle && panelBounds();
  if (!bounds) return;
  handle.setAttribute('aria-valuenow', String(bounds.width));
  handle.setAttribute('aria-valuemax', String(bounds.max));
  handle.setAttribute('aria-valuetext', `${bounds.width} pixels`);
}
window.addEventListener('resize', syncPanelHandle);

function startPanelDrag(e) {
  if (e.button !== 0 || !e.isPrimary) return;
  // A press with no release since the last one (the window lost the release): finish that drag first.
  if (panelDrag) endPanelDrag({ pointerId: panelDrag.id });
  const bounds = panelBounds();
  if (!bounds) return;
  e.preventDefault();
  e.currentTarget.setPointerCapture(e.pointerId);
  const before = document.documentElement.style.getPropertyValue('--detail-width');
  panelDrag = { id: e.pointerId, startX: e.clientX, startWidth: bounds.width, width: bounds.width, before, ...bounds };
  document.documentElement.classList.add('panel-resizing');
}

function movePanelDrag(e) {
  if (e.pointerId !== panelDrag?.id) return;
  // The handle is on the panel's left, so moving left makes it wider.
  const width = Math.round(panelDrag.startWidth + (panelDrag.startX - e.clientX) / panelDrag.scale);
  panelDrag.width = Math.min(Math.max(width, PANEL_MIN), panelDrag.max);
  setPanelWidth(panelDrag.width);
}

function endPanelDrag(e) {
  const drag = panelDrag;
  // Pointer up, then the capture's release: only the first ends the drag.
  if (e.pointerId !== drag?.id) return;
  panelDrag = null;
  document.documentElement.classList.remove('panel-resizing');
  if (drag.width !== drag.startWidth) savePanelWidth(drag.width);
  // Let go where it started (or a double-click's first click): as it was, the default included.
  else document.documentElement.style.setProperty('--detail-width', drag.before);
  if (renderAfterDrag) {
    renderAfterDrag = false;
    renderLayout();
  }
}

function panelKey(e) {
  const bounds = panelBounds();
  if (!bounds || e.altKey || e.ctrlKey || e.metaKey) return;
  const step = e.shiftKey ? PANEL_STEP * 4 : PANEL_STEP;
  let width;
  if (e.key === 'ArrowLeft') width = bounds.width + step;
  else if (e.key === 'ArrowRight') width = bounds.width - step;
  else if (e.key === 'Home') width = null;
  else return;
  e.preventDefault();
  savePanelWidth(width && Math.min(Math.max(width, PANEL_MIN), bounds.max));
}

/** The panel, with the handle on its left edge. Double-click the handle (or press Home) for the default width. */
function resizable(panel) {
  panel.id = 'detail-panel';
  const handle = h('div', {
    id: 'panel-handle', class: 'panel-handle', role: 'separator', tabindex: 0,
    'aria-orientation': 'vertical', 'aria-label': 'Panel width', 'aria-controls': 'detail-panel',
    'aria-valuemin': PANEL_MIN, 'aria-valuemax': PANEL_MAX,
    onPointerdown: startPanelDrag, onPointermove: movePanelDrag,
    onPointerup: endPanelDrag, onPointercancel: endPanelDrag, onLostpointercapture: endPanelDrag,
    onKeydown: panelKey, onDblclick: () => savePanelWidth(null),
  });
  return [handle, panel];
}

// ---------- Limits ----------
// When usage, server errors and expiry dates count as needing attention (orange) or urgent (red).
// Rust keeps them (limits.rs) and scores the cards; a change re-scores the last check straight
// away, without asking Azure again.

const LIMIT_FIELDS = {
  cpu: { label: 'CPU', unit: '%', max: 100 },
  memory: { label: 'Memory', unit: '%', max: 100 },
  storage: { label: 'Storage', unit: '%', max: 100 },
  errors: { label: 'Server errors', unit: 'in 24 h', max: 1000000, optionalUrgent: true },
  expiry: { label: 'Expiry', unit: 'days before', max: 90 },
};
const LIMIT_KEYS = ['cpu', 'memory', 'storage', 'errors', 'expiry'];
/** The limits each kind of card can have its own of. */
const OWN_LIMITS = { appServicePlan: ['cpu', 'memory'], sqlManagedInstance: ['cpu', 'storage'], appService: ['errors'], functionApp: ['errors'] };

function limitValue(key, n) {
  if (n == null) return 'never';
  if (LIMIT_FIELDS[key].unit === '%') return `${n}%`;
  return key === 'errors' ? n.toLocaleString('en-CA') : plural(n, 'day', 'days');
}

/** "Attention at 80% · urgent at 90%" */
function limitText(key, band) {
  if (key === 'expiry') return `Attention ${limitValue(key, band.warning)} before · urgent ${limitValue(key, band.urgent)} before`;
  return `Attention at ${limitValue(key, band.warning)} · urgent ${band.urgent == null ? 'never' : `at ${limitValue(key, band.urgent)}`}`;
}

/** Number boxes for some limits: a row each, with Needs Attention and Urgent columns. Read back with readLimitInputs. */
function limitInputs(prefix, keys, values, onChange = null) {
  const box = (key, which) => {
    const f = LIMIT_FIELDS[key];
    const id = `${prefix}-${key}-${which}`;
    return h('div', { class: 'limit-box' },
      h('label', { class: 'sr-only', for: id }, `${f.label}, ${which === 'warning' ? 'needs attention' : 'urgent'} at (${f.unit})`),
      h('input', {
        id,
        type: 'number',
        min: '1',
        max: String(f.max),
        step: '1',
        inputmode: 'numeric',
        value: values[key][which] == null ? '' : String(values[key][which]),
        placeholder: f.optionalUrgent && which === 'urgent' ? 'never' : '',
        title: f.optionalUrgent && which === 'urgent' ? 'Leave it blank for never' : null,
        onChange,
      }),
      h('span', { class: 'limit-unit', 'aria-hidden': 'true' }, f.unit));
  };
  return h('div', { class: 'limit-grid' },
    h('span', { class: 'limit-col', 'aria-hidden': 'true' }),
    h('span', { class: 'limit-col', 'aria-hidden': 'true' }, 'Needs attention'),
    h('span', { class: 'limit-col', 'aria-hidden': 'true' }, 'Urgent'),
    keys.flatMap((key) => [h('span', { class: 'limit-name', 'aria-hidden': 'true' }, LIMIT_FIELDS[key].label), box(key, 'warning'), box(key, 'urgent')]));
}

/** What the boxes say; a box left blank keeps `fallback`'s value (except Urgent server errors, where blank means never). */
function readLimitInputs(container, prefix, keys, fallback) {
  const out = {};
  for (const key of keys) {
    const read = (which) => {
      const text = container.querySelector(`#${prefix}-${key}-${which}`)?.value.trim() ?? '';
      const n = Number(text);
      return text === '' || !Number.isFinite(n) ? null : n;
    };
    const warning = read('warning') ?? fallback[key].warning;
    const urgent = read('urgent');
    out[key] = { warning, urgent: urgent ?? (LIMIT_FIELDS[key].optionalUrgent ? null : fallback[key].urgent) };
  }
  return out;
}

/** Settings → Limits: your defaults for every card. */
function limitSettings() {
  const l = state.limits;
  if (!l?.defaults) return null;
  const note = h('p', { class: 'settings-note', 'aria-live': 'polite' });
  const ownCount = () => {
    const n = Object.keys(state.limits.resources ?? {}).length;
    return n ? `${n === 1 ? '1 resource has its' : `${n} resources have their`} own limits, set in their details.` : 'A plan, app or SQL managed instance can also have its own, in its details.';
  };
  const own = h('p', { class: 'settings-hint' }, ownCount());
  // Shows what was saved (whole numbers, in order) without redrawing the box you've moved to.
  const show = () => {
    for (const key of LIMIT_KEYS) {
      for (const which of ['warning', 'urgent']) {
        const input = group.querySelector(`#limit-${key}-${which}`);
        const v = state.limits.defaults[key][which];
        if (input && input !== document.activeElement) input.value = v == null ? '' : String(v);
      }
    }
    own.textContent = ownCount();
  };
  const save = async (defaults) => {
    const before = state.limits.defaults;
    try {
      state.limits = await api.setLimits(defaults);
      show();
      if (defaults) note.textContent = 'Saved. The cards use your limits now.';
      else {
        // Undo here rather than in a toast: the toast can't be clicked past the dialog.
        const changed = JSON.stringify(before) !== JSON.stringify(state.limits.defaults);
        note.replaceChildren('Back to Lamplighter’s defaults.', changed ? ' ' : '',
          changed ? h('button', { type: 'button', class: 'link-btn', onClick: () => save(before) }, 'Undo') : '');
      }
      limitsChanged();
    } catch (e) {
      note.textContent = errorText(asError(e));
    }
  };
  const group = h('section', { class: 'settings-group', 'aria-labelledby': 'limits-title' },
    h('h3', { id: 'limits-title', class: 'settings-heading' }, 'Limits'),
    h('p', { class: 'settings-hint' }, 'When a card needs attention (orange) or is urgent (red). Expiry counts the days before a secret, key or certificate runs out.'),
    limitInputs('limit', LIMIT_KEYS, l.defaults, () => save(readLimitInputs(group, 'limit', LIMIT_KEYS, state.limits.defaults))),
    own,
    h('div', { class: 'settings-test' },
      h('button', { id: 'limits-reset', type: 'button', class: 'secondary-btn small', onClick: () => save(null) }, 'Use Lamplighter’s Defaults'),
      note));
  return group;
}

/** A limit changed: score the cards again straight away (after the check, if one is running). */
function limitsChanged() {
  if (state.checking) rescoreAfterCheck = true;
  else rescore();
  if (state.source === 'azure') renderLayout();
}

async function rescore() {
  const tenantId = state.tenantId;
  if (!tenantId) return;
  try {
    const snapshot = await api.rescore(tenantId);
    if (tenantId !== state.tenantId) return;
    if (state.checking) {
      rescoreAfterCheck = true;
      return;
    }
    // Nothing read in this session yet (the cards are last time's): check instead.
    if (!snapshot) {
      runCheck();
      return;
    }
    showSnapshot(snapshot);
    // What your new limits flag isn't news: it's remembered, not alerted.
    alertAzure(snapshot, tenantId, { quiet: true });
    render();
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

/** In a plan's, app's or SQL managed instance's details: its limits, and a way to give it its own. */
function limitsSurface(r) {
  const keys = OWN_LIMITS[r.kind];
  const l = state.limits;
  if (!keys || !l?.defaults) return null;
  const own = l.resources?.[r.id.toLowerCase()] ?? {};
  const hasOwn = keys.some((k) => own[k]);
  return surface('Limits', hasOwn ? 'its own' : 'your defaults',
    h('ul', { class: 'limits' }, keys.map((k) =>
      h('li', { class: 'limit-row' },
        h('span', { class: 'limit-name' }, LIMIT_FIELDS[k].label),
        h('span', { class: 'limit-text' }, limitText(k, own[k] ?? l.defaults[k])),
        own[k] ? h('span', { class: 'tag-pill quiet' }, 'Its own') : null))),
    h('div', { class: 'surface-actions' },
      h('button', { type: 'button', class: 'secondary-btn small', onClick: () => openLimitsDialog(r) }, icon('sliders', 13), 'Change Limits…'),
      hasOwn ? h('button', { type: 'button', class: 'link-btn', onClick: () => saveOwnLimits(r, null) }, 'Use your defaults') : null));
}

function openLimitsDialog(r) {
  const keys = OWN_LIMITS[r.kind];
  const d = state.limits.defaults;
  const own = state.limits.resources?.[r.id.toLowerCase()] ?? {};
  const start = Object.fromEntries(keys.map((k) => [k, own[k] ?? d[k]]));
  const dialog = h('dialog', { class: 'confirm limits-dialog', 'aria-labelledby': 'limits-dialog-title', 'aria-describedby': 'limits-dialog-hint' });
  const finish = () => {
    dialog.close();
    dialog.remove();
  };
  const cancel = h('button', { type: 'button', class: 'secondary-btn', onClick: finish }, 'Cancel');
  const save = h('button', { type: 'submit', class: 'primary-btn' }, 'Save');
  const buttons = document.documentElement.dataset.platform === 'windows' ? [save, cancel] : [cancel, save];
  const form = h('form', {
    onSubmit: (e) => {
      e.preventDefault();
      const read = readLimitInputs(form, 'own', keys, start);
      // A limit set back to your default follows the default from then on.
      const overrides = {};
      for (const k of keys) {
        if (read[k].warning !== d[k].warning || read[k].urgent !== d[k].urgent) overrides[k] = read[k];
      }
      finish();
      saveOwnLimits(r, Object.keys(overrides).length ? overrides : null);
    },
  },
    h('h2', { id: 'limits-dialog-title' }, `Limits for ${nameOf(r)}`),
    h('p', { id: 'limits-dialog-hint', class: 'settings-hint' },
      `Only for this ${r.typeLabel}. Your defaults: ${keys.map((k) => `${LIMIT_FIELDS[k].label} ${limitValue(k, d[k].warning)} and ${limitValue(k, d[k].urgent)}`).join(', ')}.`),
    limitInputs('own', keys, start),
    h('div', { class: 'confirm-actions' }, buttons));
  dialog.append(form);
  dialog.addEventListener('cancel', (e) => {
    e.preventDefault();
    finish();
  });
  document.body.append(dialog);
  dialog.showModal();
  dialog.querySelector('input')?.select();
}

async function saveOwnLimits(r, overrides) {
  const before = state.limits?.resources?.[r.id.toLowerCase()] ?? null;
  try {
    state.limits = await api.setResourceLimits(r.id, overrides);
    toast(overrides ? `${nameOf(r)} has its own limits now` : `${nameOf(r)} uses your default limits again`,
      !overrides && before ? { label: 'Undo', onClick: () => saveOwnLimits(r, before) } : null);
    limitsChanged();
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

// ---------- Watch list ----------
// What Lamplighter checks in an account: everything it has checks for plus what's on the list, or
// only what's on the list. Rust keeps it (watch.rs) and applies it in each check; other types get
// a card with Azure Resource Health.

function freshWatchFind() {
  return { text: '', loading: false, result: null, error: null };
}

/** Rust's rule for search text: 2 to 80 letters, digits, spaces or - _ . ( ) /. */
const WATCH_SEARCH_OK = /^[A-Za-z0-9 \-_.()/]{2,80}$/;
let watchSeq = 0;
let watchTimer = null;
let watchCheckTimer = null;

async function loadWatch(tenantId) {
  try {
    const list = await api.watchList(tenantId);
    if (tenantId !== state.tenantId) return;
    state.watch = list;
    if (state.source === 'azure') renderLayout();
  } catch (e) {
    console.error(e);
  }
}

function openWatch() {
  state.view = 'watch';
  state.renaming = null;
  renderLayout();
  document.getElementById('watch-text')?.focus();
}

function onWatchText(text) {
  const find = state.watchFind;
  find.text = text;
  clearTimeout(watchTimer);
  const q = text.trim();
  if (!WATCH_SEARCH_OK.test(q)) {
    watchSeq++;
    Object.assign(find, { loading: false, result: null, error: null });
    renderLayout();
    return;
  }
  watchTimer = setTimeout(() => findForWatch(q), 300);
}

async function findForWatch(q) {
  const seq = ++watchSeq;
  const tenantId = state.tenantId;
  const find = state.watchFind;
  find.loading = true;
  find.error = null;
  renderLayout();
  try {
    const result = await api.findResources(tenantId, q);
    if (seq === watchSeq && tenantId === state.tenantId) find.result = result;
  } catch (e) {
    if (seq === watchSeq) find.error = asError(e);
  } finally {
    if (seq === watchSeq) {
      find.loading = false;
      renderLayout();
    }
  }
}

const sameText = (a, b) => (a ?? '').toLowerCase() === (b ?? '').toLowerCase();

function sameRule(a, b) {
  if (a.kind !== b.kind) return false;
  if (a.kind === 'group') return sameText(a.subscriptionId, b.subscriptionId) && sameText(a.resourceGroup, b.resourceGroup);
  if (a.kind === 'type') return sameText(a.subscriptionId, b.subscriptionId) && sameText(a.resourceType, b.resourceType);
  return sameText(a.id, b.id);
}

const onWatchList = (rule) => state.watch.rules.some((r) => sameRule(r, rule));

/** Saves the list, then checks again shortly, so a few quick changes make one check. */
async function saveWatch(next) {
  const tenantId = state.tenantId;
  try {
    const saved = await api.setWatchList(tenantId, next);
    if (tenantId !== state.tenantId) return;
    state.watch = saved;
    renderLayout();
    quietNewOnes = true;
    clearTimeout(watchCheckTimer);
    watchCheckTimer = setTimeout(() => {
      if (tenantId !== state.tenantId) return;
      if (state.checking) checkAgain = true;
      else runCheck();
    }, 1200);
  } catch (e) {
    toast(errorText(asError(e)));
  }
}

function addRule(rule) {
  if (!onWatchList(rule)) saveWatch({ ...state.watch, rules: [...state.watch.rules, rule] });
}

function removeRule(rule) {
  const at = state.watch.rules.findIndex((r) => sameRule(r, rule));
  saveWatch({ ...state.watch, rules: state.watch.rules.filter((r) => !sameRule(r, rule)) });
  toast(`Removed ${describeRule(rule)[0]} from your watch list`, {
    label: 'Undo',
    onClick: () => {
      if (state.watch.rules.some((r) => sameRule(r, rule))) return;
      const rules = [...state.watch.rules];
      rules.splice(Math.min(Math.max(at, 0), rules.length), 0, rule);
      saveWatch({ ...state.watch, rules });
    },
  });
}

const capitalised = (text) => (text ? text.charAt(0).toUpperCase() + text.slice(1) : text);

/** "Storage account" for a type Rust knows the name of, else the type's last part. */
function typeName(type) {
  return capitalised(state.typeNames[(type ?? '').toLowerCase()] ?? (type ?? '').split('/').pop());
}

/** [name, description, glyph] for a rule on the list. */
function describeRule(rule) {
  if (rule.kind === 'group') return [rule.resourceGroup, `Resource group · ${subscriptionName(rule.subscriptionId.toLowerCase())}`, 'folder'];
  if (rule.kind === 'type') return [typeName(rule.resourceType), `Every one in ${rule.subscriptionId ? subscriptionName(rule.subscriptionId.toLowerCase()) : 'all subscriptions'}`, 'grid'];
  const group = rule.id.split('/')[4] ?? '';
  return [nicknameFor(rule.id) ?? (rule.name || rule.id.split('/').pop()), `${typeName(rule.resourceType)} · ${group}`, 'box'];
}

function watchRow(name, meta, glyph, button, tag = null) {
  return h('li', { class: 'watch-row' },
    h('span', { class: 'watch-icon' }, icon(glyph, 16)),
    h('div', { class: 'watch-text' },
      h('p', { class: 'watch-name', title: name }, name),
      h('p', { class: 'watch-meta', title: meta }, meta, tag ? h('span', { class: `tag-pill ${tag === 'Resource Health only' ? 'quiet' : 'ok'}` }, tag) : null)),
    button);
}

/** Types Lamplighter has its own checks for are checked anyway, unless you check only the list. */
function checkTag(supported) {
  return supported ? (state.watch.only ? null : 'Checked already') : 'Resource Health only';
}

function foundRow(name, meta, glyph, rule, tag) {
  const added = onWatchList(rule);
  return watchRow(name, meta, glyph,
    h('button', {
      type: 'button',
      class: 'row-btn',
      disabled: added,
      'aria-label': added ? `${name} is on the watch list` : `Add ${name} to the watch list`,
      onClick: () => addRule(rule),
    }, icon(added ? 'check' : 'plus', 13), added ? 'Added' : 'Add'),
    tag);
}

function watchResults() {
  const find = state.watchFind;
  const q = find.text.trim();
  if (!q) return null;
  if (!WATCH_SEARCH_OK.test(q)) {
    return h('p', { class: 'watch-hint' }, q.length < 2 ? 'Type at least two letters.' : 'Use letters, numbers, spaces and - _ . ( ) / only.');
  }
  if (find.error) return notice(find.error);
  if (!find.result) return h('p', { class: 'watch-hint' }, loader('Searching…'), 'Searching this account…');
  const { groups, types, resources: found } = find.result;
  if (!groups.length && !types.length && !found.length) return h('p', { class: 'watch-hint' }, `Nothing matches “${q}” in this account.`);
  const section = (title, rows) => (rows.length
    ? h('div', { class: 'watch-found' }, h('h4', {}, title), h('ul', { class: 'watch-list' }, rows))
    : null);
  return h('div', { class: 'watch-results', 'aria-busy': find.loading ? 'true' : null },
    section('Resource groups', groups.map((g) => foundRow(g.name, `Resource group · ${g.subscriptionName}`, 'folder', { kind: 'group', subscriptionId: g.subscriptionId, resourceGroup: g.name }, null))),
    section('Types', types.map((t) => foundRow(capitalised(t.label), `${plural(t.count, 'resource', 'resources')} · ${t.subscriptionName}`, 'grid', { kind: 'type', subscriptionId: t.subscriptionId, resourceType: t.resourceType }, checkTag(t.supported)))),
    section('Resources', found.map((r) => foundRow(r.name, `${capitalised(r.typeLabel)} · ${r.resourceGroup} · ${r.subscriptionName}`, 'box', { kind: 'resource', id: r.id, name: r.name, resourceType: r.resourceType }, checkTag(r.supported)))));
}

function watchView() {
  const w = state.watch;
  const find = state.watchFind;
  const mode = settingsChoice({
    name: 'watch-mode',
    legend: 'Check',
    style: 'toggle',
    options: [['plus', 'Everything, Plus This List', 'grid'], ['only', 'Only This List', 'eye']],
    current: w.only ? 'only' : 'plus',
    onPick: (value) => saveWatch({ ...w, only: value === 'only' }),
  });
  mode.append(h('p', { class: 'settings-hint' }, w.only
    ? 'Only what’s on the list is checked, and app registrations you own.'
    : 'Every App Service, plan, SQL managed instance, Logic App, Data Factory and Key Vault you can see is checked. Add anything else here.'));

  const input = h('input', {
    id: 'watch-text',
    type: 'search',
    placeholder: 'Resource group, type or name…',
    autocomplete: 'off',
    spellcheck: 'false',
    maxlength: '80',
    value: find.text,
    onInput: (e) => onWatchText(e.target.value),
  });
  const rules = w.rules.map((rule) => {
    const [name, meta, glyph] = describeRule(rule);
    return watchRow(name, meta, glyph,
      h('button', { type: 'button', class: 'row-btn', 'aria-label': `Remove ${name} from the watch list`, onClick: () => removeRule(rule) }, icon('close', 13), 'Remove'));
  });

  return h('main', { class: 'watch-area', 'data-key': 'view:watch' },
    h('div', { class: 'grid-head' },
      h('div', {},
        h('h1', {}, 'Watch List'),
        h('p', {}, `What Lamplighter checks in ${currentTenant()?.name ?? 'this account'}${state.checking ? ' · checking…' : ''}`))),
    h('section', { class: 'surface watch-mode' }, mode),
    surface('Add to the List', null,
      h('div', { class: 'watch-search' },
        icon('search', 14),
        h('label', { class: 'sr-only', for: 'watch-text' }, 'Search this account by resource group, type or name'),
        input,
        find.loading ? loader('Searching…') : null),
      watchResults()),
    surface('On the List', w.rules.length ? plural(w.rules.length, 'entry', 'entries') : null,
      w.rules.length
        ? h('ul', { class: 'watch-list' }, rules)
        : h('p', { class: 'watch-hint' }, w.only ? 'Nothing yet, so only app registrations you own are checked.' : 'Nothing yet. Search to add a resource group, a type or one resource.')),
    h('p', { class: 'watch-foot' }, 'Resources of types Lamplighter has no checks for show what Azure Resource Health says, with a link to the portal. Changes are checked a moment after you make them.'));
}

// ---------- Rendering ----------

/** A thin bar under the toolbar while a check runs: moving until Azure has listed the resources,
 *  then filling as each one's check comes back. It stays in the page and fades when done. */
function checkProgress() {
  const on = state.checking;
  const sure = on && state.listed && state.checkTotal > 0;
  const percent = sure ? Math.round(((state.checkTotal - state.pending.size) / state.checkTotal) * 100) : 0;
  return h('div', {
    class: `check-progress${on ? ' on' : ''}${on && !sure ? ' unsure' : ''}`,
    'data-key': 'check-progress',
    role: on ? 'progressbar' : null,
    'aria-label': on ? 'Checking Azure' : null,
    'aria-valuemin': sure ? 0 : null,
    'aria-valuemax': sure ? 100 : null,
    'aria-valuenow': sure ? percent : null,
    'aria-hidden': on ? null : 'true',
  }, h('div', { class: 'check-progress-bar', style: { width: on ? (sure ? `${Math.max(4, percent)}%` : '') : '100%' } }));
}

function renderLayout() {
  // Replacing the layout would drop the dragged handle and end the drag; render when it's let go.
  if (panelDrag) {
    renderAfterDrag = true;
    return;
  }
  // In Key Vaults, the toolbar search also looks inside the vaults.
  const box = document.getElementById('search');
  if (box && state.source === 'azure') box.placeholder = state.kind === 'keyVault' ? 'Search vaults, secrets, keys…' : 'Search resources…';
  const scrollTop = (selector) => layoutEl?.querySelector(selector)?.scrollTop ?? 0;
  const gridTop = scrollTop('.grid-area');
  const detailTop = scrollTop('.detail');
  const detailKey = layoutEl?.querySelector('.detail')?.dataset.key;
  const logsTop = scrollTop('.logs-area');
  const flowTop = scrollTop('.flow-area');
  const watchTop = scrollTop('.watch-area');
  const focused = document.activeElement;
  const refocus = KEEP_FOCUS.includes(focused?.id)
    ? { id: focused.id, at: focused.selectionStart, end: focused.selectionEnd, top: focused.scrollTop, left: focused.scrollLeft }
    : null;
  const editorTop = scrollTop('.kql-editor');
  // Any other control with an id (the Local panel's buttons) keeps focus too, as output streams in.
  const keepId = !refocus && focused?.id && layoutEl?.contains(focused) ? focused.id : null;
  const runLog = layoutEl?.querySelector('.run-log');
  const logAtEnd = !runLog || runLog.scrollTop + runLog.clientHeight >= runLog.scrollHeight - 8;
  const logTop = runLog?.scrollTop ?? 0;
  const boxes = stillCards ? null : cardBoxes();
  stillCards = false;

  let next;
  if (state.source === 'local') next = localView();
  else if (state.view === 'logs') next = h('div', { class: 'layout' }, checkProgress(), sidebar(), logsView());
  else if (state.view === 'flow') next = h('div', { class: 'layout' }, checkProgress(), sidebar(), flowView());
  else if (state.view === 'watch') next = h('div', { class: 'layout' }, checkProgress(), sidebar(), watchView());
  else next = h('div', { class: 'layout' }, checkProgress(), sidebar(), gridArea(), resizable(detailPanel()));
  if (layoutEl) {
    layoutEl = morph(layoutEl, next);
  } else {
    root.append(next);
    layoutEl = next;
  }
  next = layoutEl;

  const restore = (selector, top) => {
    const el = next.querySelector(selector);
    if (el) el.scrollTop = top;
  };
  restore('.grid-area', gridTop);
  // Another resource's details start at the top.
  restore('.detail', resetDetailScroll || next.querySelector('.detail')?.dataset.key !== detailKey ? 0 : detailTop);
  restore('.logs-area', logsTop);
  restore('.flow-area', flowTop);
  restore('.watch-area', watchTop);
  restore('.kql-editor', editorTop);
  resetDetailScroll = false;
  syncPanelHandle();
  const newLog = next.querySelector('.run-log');
  if (newLog) newLog.scrollTop = logAtEnd ? newLog.scrollHeight : logTop;
  if (keepId) document.getElementById(keepId)?.focus({ preventScroll: true });
  // A card that moved was taken out and put back, which loses focus: give it back.
  else if (!refocus && focused && focused !== document.activeElement && focused.isConnected && layoutEl.contains(focused)) {
    focused.focus({ preventScroll: true });
  }
  animateCards(boxes);
  if (refocus) {
    const el = document.getElementById(refocus.id);
    if (el) {
      el.focus({ preventScroll: true });
      if (refocus.at != null) el.setSelectionRange(refocus.at, refocus.end ?? refocus.at);
      el.scrollTop = refocus.top ?? 0;
      el.scrollLeft = refocus.left ?? 0;
    }
  }
}

function render() {
  const nextToolbar = renderToolbar();
  if (toolbarEl) {
    toolbarEl = morph(toolbarEl, nextToolbar);
  } else {
    root.prepend(nextToolbar);
    toolbarEl = nextToolbar;
  }
  renderLayout();
}

// ---------- Platform look ----------

const LOOK_KEY = 'lamplighter.preview.look';

/** "windows" or "mac" from the web view's user agent; the preview can override it. */
function detectPlatform() {
  const ua = navigator.userAgent;
  if (/Windows/i.test(ua)) return 'windows';
  if (/Mac/i.test(ua)) return 'mac';
  return 'other';
}

const APPEARANCE_KEY = 'lamplighter.appearance';
const APPEARANCES = [
  ['system', 'System'],
  ['light', 'Light'],
  ['dark', 'Dark'],
];
const APPEARANCE_GLYPH = { system: 'contrast', light: 'sun', dark: 'moon' };

/** The person's choice: "system" (the default), "light" or "dark". Kept on this computer. */
function savedAppearance() {
  const v = recall(APPEARANCE_KEY);
  return APPEARANCES.some(([id]) => id === v) ? v : 'system';
}

/** Light or dark palette (or neither, so the system's setting decides), plus the window's own title bar. */
function applyAppearance(theme) {
  const root = document.documentElement;
  if (theme === 'light' || theme === 'dark') root.dataset.theme = theme;
  else delete root.dataset.theme;
  api.setAppearance(theme);
}

function appearancePicker() {
  const current = savedAppearance();
  return h('div', { class: 'appearance', title: 'Appearance: follow the system, or always light or dark' },
    icon(current === 'light' ? 'sun' : current === 'dark' ? 'moon' : 'contrast', 15),
    h('label', { class: 'sr-only', for: 'appearance' }, 'Appearance'),
    h('select', {
      id: 'appearance',
      class: 'select',
      onChange: (e) => {
        remember(APPEARANCE_KEY, e.target.value);
        applyAppearance(e.target.value);
        render();
      },
    }, APPEARANCES.map(([id, label]) => h('option', { value: id, selected: id === current }, label))));
}

// ---------- Alerts ----------

// A desktop alert when a check finds a problem that wasn't there last time. Clicking it shows
// the window, opened on that resource or server. The Rust side shows it (alerts.rs); this side
// decides what's new and writes the words.

const ALERTS_KEY = 'lamplighter.alerts';
/** [value, label, glyph, caption] */
const ALERT_CHOICES = [
  ['all', 'New issues', 'bell', 'Any new problem'],
  ['down', 'Only when down', 'alert', 'Marked Down'],
  ['off', 'Off', 'bellOff', 'No alerts'],
];
/** What the last check found, per Azure account and for the Local tab, kept on this computer. */
const ALERT_SEEN_KEY = 'lamplighter.alerts.seen.';
/** A problem that clears and comes back within an hour isn't alerted twice (unless it got worse). */
const REALERT_AFTER_MS = 60 * 60 * 1000;
/** For ten minutes after you restart, stop or update something, its own new issues don't alert. */
const OWN_ACTION_QUIET_MS = 10 * 60 * 1000;
/** When more resources than this have new issues in one check, they share one alert. */
const ALERTS_AT_ONCE = 3;

function alertChoice() {
  const v = recall(ALERTS_KEY);
  return ALERT_CHOICES.some(([id]) => id === v) ? v : 'all';
}

/** Lower-cased resource id, slot id or server alias → when you last ran an action on it. */
const ownActions = new Map();

function actedOnRecently(owner, now) {
  for (const [id, at] of ownActions) {
    if (now - at > OWN_ACTION_QUIET_MS) ownActions.delete(id);
    else if (id === owner || id.startsWith(`${owner}/`)) return true;
  }
  return false;
}

/** Names an issue from one check to the next, however its wording changes. */
function issueKey(i) {
  return i.subject ? `${i.kind}:${i.subject}` : i.kind;
}

function loadSeen(scope) {
  try {
    const v = JSON.parse(recall(ALERT_SEEN_KEY + scope));
    if (v && typeof v.active === 'object' && typeof v.alerted === 'object') return v;
  } catch {
    /* start again */
  }
  return null;
}

/**
 * Compares this check with the last one and remembers this one. `things` are what was checked:
 * { owner, issues, partial }. `partial` means it couldn't be read properly this time (offline,
 * or nothing could be checked), so what it had before is kept rather than forgotten, and it
 * doesn't alert again once it can be read. Returns [{ owner, issues }] to alert about: issues
 * that are new, or went from needing attention to down. The first check ever only remembers.
 */
function newIssues(scope, things, isDown, { quiet = false, quietOwners = null } = {}) {
  const now = Date.now();
  const before = loadSeen(scope);
  const choice = alertChoice();
  const checked = new Set(things.map((t) => t.owner));
  const active = {};
  const alerted = {};
  for (const [key, entry] of Object.entries(before?.alerted ?? {})) {
    if (Array.isArray(entry) && now - entry[0] < REALERT_AFTER_MS) alerted[key] = entry;
  }
  const keep = (key) => !checked.has(key.slice(0, key.indexOf('\n')));
  for (const [key, level] of Object.entries(before?.active ?? {})) {
    if (keep(key)) active[key] = level;
  }
  const found = [];
  for (const { owner, issues, partial } of things) {
    if (partial) {
      for (const [key, level] of Object.entries(before?.active ?? {})) {
        if (key.startsWith(`${owner}\n`)) active[key] = level;
      }
    }
    const hush = quiet || quietOwners?.has(owner) || actedOnRecently(owner, now);
    const fresh = [];
    for (const i of issues) {
      if (i.level !== 'warning' && i.level !== 'error') continue;
      const key = `${owner}\n${issueKey(i)}`;
      const was = before?.active[key];
      active[key] = i.level;
      if (!before || choice === 'off' || hush) continue;
      if (choice === 'down' && !isDown(i)) continue;
      if (was && !(was === 'warning' && i.level === 'error')) continue;
      const last = alerted[key];
      if (last && RANK[i.level] <= RANK[last[1]]) continue;
      alerted[key] = [now, i.level];
      fresh.push(i);
    }
    if (fresh.length) found.push({ owner, issues: fresh });
  }
  remember(ALERT_SEEN_KEY + scope, JSON.stringify({ active, alerted }));
  return found;
}

/** Shows an alert; if the system won't, the same words inside the window, with a Show button. */
async function sendAlert(title, body, target) {
  let outcome = 'unavailable';
  try {
    outcome = await api.showAlert(title, body, JSON.stringify(target));
  } catch (e) {
    console.error(e);
  }
  if (outcome !== 'shown') toast(`${title}. ${body.split('\n')[0]}`, { label: 'Show', onClick: () => openFromAlert(target) });
  return outcome;
}

/** "Tuition API: Down", then what it means, anything else new, and where it is. */
function alertText(name, issues, where) {
  const [first, ...rest] = issues;
  const lines = [first.detail || first.title];
  if (rest.length) lines.push(`Also: ${rest.map((i) => i.title).join('; ')}`);
  if (where) lines.push(where);
  return { title: `${name}: ${first.title}`, body: lines.join('\n') };
}

/** One alert per resource, or one for them all when there are more than a few. */
function sendAlerts(found, describe, summaryTarget, noun) {
  if (found.length > ALERTS_AT_ONCE) {
    const issues = found.reduce((n, f) => n + f.issues.length, 0);
    const lines = found.slice(0, 2).map((f) => `${describe(f).name}: ${f.issues[0].title}`);
    lines.push(`and ${plural(found.length - 2, `more ${noun}`, `more ${noun}s`)}`);
    sendAlert(`${plural(issues, 'new issue', 'new issues')} on ${found.length} ${noun}s`, lines.join('\n'), summaryTarget(found[0]));
    return;
  }
  for (const f of found) {
    const { name, where, target } = describe(f);
    const { title, body } = alertText(name, f.issues, where);
    sendAlert(title, body, target);
  }
}

/**
 * `known`: after a watch list change, the resources shown before it; any others remember their
 * issues without alerting. `quiet`: remember only, as after changing a limit.
 */
function alertAzure(snapshot, tenantId, { known = null, quiet = false } = {}) {
  const things = snapshot.resources.map((r) => ({ owner: r.id.toLowerCase(), issues: r.issues, partial: r.level === 'unknown' }));
  const quietOwners = known ? new Set(things.map((t) => t.owner).filter((o) => !known.has(o))) : null;
  const found = newIssues(`azure.${tenantId}`, things, (i) => i.level === 'error', { quiet, quietOwners });
  if (!found.length) return;
  const byOwner = new Map(snapshot.resources.map((r) => [r.id.toLowerCase(), r]));
  sendAlerts(
    found,
    (f) => {
      const r = byOwner.get(f.owner);
      return { name: nameOf(r), where: `${r.typeLabel} · ${subscriptionName(subscriptionKey(r))}`, target: { source: 'azure', tenantId, id: r.id } };
    },
    (f) => ({ source: 'azure', tenantId, id: byOwner.get(f.owner).id, summary: true }),
    'resource',
  );
}

/** After checking these servers. An offline server alerts as down, and keeps its other issues. */
function alertServers(aliases) {
  const things = aliases.filter((a) => local.health[a]).map((alias) => {
    const hl = local.health[alias];
    if (hl.error) return { owner: alias, partial: true, issues: [{ kind: 'offline', level: 'error', title: 'Can’t be reached', detail: hl.statusText || hl.error }] };
    return { owner: alias, issues: hl.issues ?? [] };
  });
  if (!things.length) return;
  const found = newIssues('local', things, (i) => i.level === 'error' || i.kind === 'siteDown');
  sendAlerts(
    found,
    (f) => ({ name: f.owner, where: 'Server', target: { source: 'local', alias: f.owner } }),
    (f) => ({ source: 'local', alias: f.owner, summary: true }),
    'server',
  );
}

/** A tenant to open once its check has finished: { tenantId, id }. */
let revealAfterCheck = null;

/** A clicked alert (or its Show button): open the resource or server it was about. */
function openFromAlert(target) {
  let t = target;
  if (typeof t === 'string') {
    try {
      t = JSON.parse(t);
    } catch {
      return;
    }
  }
  if (settingsDialog || document.querySelector('dialog.confirm[open]')) return;
  if (t?.source === 'azure' && typeof t.id === 'string') {
    // Clicked as Lamplighter started: loadTenants picks its account, and the first check opens it.
    if (!state.tenants.length) {
      revealAfterCheck = t;
      return;
    }
    if (t.tenantId && t.tenantId !== state.tenantId) {
      if (!state.tenants.some((x) => x.id === t.tenantId)) return;
      revealAfterCheck = t;
      chooseTenant(t.tenantId);
      return;
    }
    if (!state.snapshot) {
      revealAfterCheck = t;
      return;
    }
    revealResource(t.id, t.summary);
  } else if (t?.source === 'local' && typeof t.alias === 'string' && localShown()) {
    state.source = 'local';
    if (t.summary) {
      local.status = 'all';
      local.group = null;
    }
    if (!local.loaded || local.servers.some((s) => s.alias === t.alias)) local.selected = t.alias;
    render();
    document.querySelector('.card.selected')?.scrollIntoView({ block: 'nearest' });
  }
}

/** Shows one resource, clearing whatever filter would hide it. */
function revealResource(id, summary = false) {
  state.source = 'azure';
  state.view = 'resources';
  state.renaming = null;
  if (!resources().some((r) => r.id === id)) {
    render();
    return;
  }
  if (summary || !visible().some((r) => r.id === id)) {
    state.status = 'all';
    state.kind = null;
    state.search = '';
    const box = document.getElementById('search');
    if (box) box.value = '';
    // Shown for now; the subscription you chose is still the one remembered.
    if (!inScope().some((r) => r.id === id)) state.subscription = null;
  }
  if (state.selectedId !== id) {
    state.selectedId = id;
    state.vaultFilter = '';
    resetDetailScroll = true;
  }
  render();
  document.querySelector('.card.selected')?.scrollIntoView({ block: 'nearest' });
}

const ALERT_TEST_RESULT = {
  shown: () => `Sent. If it didn’t appear, check that ${isMacLook() ? 'Focus' : 'Do not disturb'} is off.`,
  blocked: () => isMacLook()
    ? 'macOS has alerts turned off for Lamplighter. Turn them on in System Settings → Notifications → Lamplighter.'
    : 'Windows has notifications turned off for Lamplighter. Turn them on in Settings → System → Notifications.',
  unavailable: () => 'This copy can’t show system alerts (a development build on a Mac can’t), so they appear inside the window instead.',
  preview: () => 'The browser preview shows alerts inside the window.',
};

function alertSettings() {
  const group = settingsChoice({
    name: 'set-alerts',
    legend: 'Alerts',
    options: ALERT_CHOICES,
    current: alertChoice(),
    onPick: (value) => remember(ALERTS_KEY, value),
  });
  const note = h('p', { id: 'alert-test-result', class: 'settings-note', 'aria-live': 'polite' });
  const test = h('button', {
    id: 'alert-test',
    type: 'button',
    class: 'secondary-btn small',
    onClick: async () => {
      test.disabled = true;
      note.textContent = 'Sending…';
      let outcome = 'unavailable';
      try {
        outcome = await api.showAlert('Lamplighter alerts are on', 'New issues look like this. Click one to open its resource or server.', JSON.stringify({ source: 'test' }));
      } catch (e) {
        console.error(e);
      }
      note.textContent = (ALERT_TEST_RESULT[outcome] ?? ALERT_TEST_RESULT.unavailable)();
      test.disabled = false;
    },
  }, icon('bell', 13), h('span', {}, 'Send a test alert'));
  group.querySelector('legend').after(h('p', { class: 'settings-hint' }, 'A notification when a check finds a problem that wasn’t there before. Click it to open the problem.'));
  group.append(h('div', { class: 'settings-test' }, test, note));
  return group;
}

// ---------- Updates ----------
// Settings → About says whether a newer Lamplighter is out and installs it. Rust does the
// checking, downloading and signature check; this side only shows the answer.

/**
 * The latest answer: what Rust returned ({ status: 'upToDate' | 'available' | 'off', current,
 * version?, date?, notes? }), or { status: 'checking' }, { status: 'error', error }, or an
 * available update with status 'installing' (and `percent`) or an `installError`.
 */
let updateState = null;

function publishedOn(date) {
  const d = new Date(date ?? '');
  return Number.isNaN(d.getTime()) ? null : d.toLocaleDateString('en-CA', { year: 'numeric', month: 'long', day: 'numeric' });
}

async function checkForUpdate() {
  if (updateState?.status === 'checking' || updateState?.status === 'installing') return;
  updateState = { status: 'checking' };
  renderUpdateBox();
  try {
    updateState = await api.checkForUpdate();
  } catch (e) {
    updateState = { status: 'error', error: asError(e) };
  }
  renderUpdateBox();
}

async function installUpdate() {
  const found = updateState;
  if (found?.status !== 'available') return;
  updateState = { ...found, status: 'installing', percent: 0, installError: null };
  renderUpdateBox();
  try {
    // Lamplighter restarts into the new version, so this only comes back when there was
    // nothing to install after all (and in the preview).
    updateState = await api.installUpdate((percent) => {
      if (updateState?.status !== 'installing') return;
      updateState.percent = percent;
      showUpdateProgress();
    });
  } catch (e) {
    updateState = { ...found, installError: asError(e) };
  }
  renderUpdateBox();
}

/** Moves the progress bar along without redrawing, so the button keeps focus. */
function showUpdateProgress() {
  const bar = document.getElementById('update-progress');
  if (bar) bar.value = updateState.percent ?? 0;
  const label = document.querySelector('#update-install span');
  if (label) label.textContent = (updateState.percent ?? 0) >= 100 ? 'Installing…' : 'Downloading…';
}

/**
 * Above the signed-in area, on both tabs: a newer version is out (or installing), so nobody has
 * to open About to find out. Empty otherwise, so it can be filled in place when a check finds one.
 */
function sideUpdate() {
  const u = updateState;
  const slot = h('div', { id: 'side-update', class: 'side-update-slot' });
  if (u?.status !== 'available' && u?.status !== 'installing') return slot;
  const installing = u.status === 'installing';
  slot.append(h('button', {
    id: 'side-update-btn',
    type: 'button',
    class: 'side-update',
    'data-tip-side': 'right',
    title: installing ? `Updating to version ${u.version}…` : `Version ${u.version} is ready.\nOpen Settings at About, with Install and restart`,
    onClick: () => openSettings({ focusUpdate: true }),
  },
  h('span', { class: 'side-update-icon' }, installing ? h('span', { class: 'spinner small', 'aria-hidden': 'true' }) : icon('upCircle', 16)),
  h('span', { class: 'side-update-text' },
    h('strong', {}, installing ? 'Updating Lamplighter…' : 'Update available'),
    h('span', {}, installing ? `Version ${u.version}` : `Version ${u.version} · Install from Settings`))));
  return slot;
}

/** Redraws the sidebar notice in place, keeping focus on it if it had it. */
function refreshSideUpdate() {
  const slot = document.getElementById('side-update');
  if (!slot) return;
  const hadFocus = slot.contains(document.activeElement);
  const next = sideUpdate();
  slot.replaceWith(next);
  if (hadFocus) (next.querySelector('button') ?? document.getElementById('settings-btn'))?.focus({ preventScroll: true });
}

/** Redraws the update part of About, and the sidebar notice. If a button in About had focus, its replacement gets focus. */
function renderUpdateBox() {
  refreshSideUpdate();
  const box = document.getElementById('update-box');
  if (!box) return;
  const hadFocus = box.contains(document.activeElement);
  box.replaceChildren(...updateBoxContent().filter(Boolean));
  if (hadFocus) (box.querySelector('#update-install') ?? box.querySelector('#update-check'))?.focus();
}

function updateBoxContent() {
  const u = updateState ?? { status: 'checking' };
  const line = (glyph, text, cls = '') => h('p', { class: `update-line ${cls}`.trim() }, icon(glyph, 14), h('span', {}, text));
  // Busy buttons are aria-disabled rather than disabled, so they keep keyboard focus.
  const checkNow = h('button', {
    id: 'update-check',
    type: 'button',
    class: 'link-btn',
    'aria-disabled': u.status === 'checking' ? 'true' : null,
    onClick: () => checkForUpdate(),
  }, 'Check now');
  switch (u.status) {
    case 'checking':
      return [h('div', { class: 'update-head' }, line('refresh', 'Checking for a newer version…', 'quiet'), checkNow)];
    case 'upToDate':
      return [h('div', { class: 'update-head' }, line('check', 'Lamplighter is up to date.'), checkNow)];
    case 'off':
      return [line('wrench', 'Your own build doesn’t update itself. Build it again, or install the published version from GitHub Releases.', 'quiet')];
    case 'error':
      return [h('div', { class: 'update-head' }, line('alert', errorText(u.error), 'problem'), checkNow)];
    default: {
      const installing = u.status === 'installing';
      const published = publishedOn(u.date);
      const install = h('button', {
        id: 'update-install',
        type: 'button',
        class: 'primary-btn small',
        'aria-disabled': installing ? 'true' : null,
        onClick: () => installUpdate(),
      }, h('span', {}, installing ? ((u.percent ?? 0) >= 100 ? 'Installing…' : 'Downloading…') : 'Install and restart'));
      return [
        h('div', { class: 'update-head' }, line('upCircle', `Version ${u.version} is available`, 'found'), install),
        published ? h('p', { class: 'update-detail' }, `Published ${published}`) : null,
        u.notes ? h('p', { class: 'update-notes' }, u.notes) : null,
        installing ? h('progress', { id: 'update-progress', max: 100, value: u.percent ?? 0, 'aria-label': 'Download progress' }) : null,
        u.installError ? h('p', { class: 'update-line problem' }, icon('alert', 14), h('span', {}, errorText(u.installError))) : null,
      ];
    }
  }
}

/** The background check found a newer version (once per version). */
function updateFound(found) {
  if (updateState?.status === 'installing') return;
  updateState = found;
  renderUpdateBox();
  if (!settingsDialog) toast(`Lamplighter ${found.version} is available.`, { label: 'Details', onClick: () => openSettings({ focusUpdate: true }) });
}

// ---------- Settings ----------

/** Local tab: which terminal SSH opens, when there's more than one to choose from. */
function terminalSettings() {
  const list = localFacts().terminals ?? [];
  if (!localShown() || list.length < 2) return null;
  const group = settingsChoice({
    name: 'set-terminal',
    legend: 'SSH opens in',
    style: 'toggle',
    options: list.map((t) => [t.id, t.name, 'terminal']),
    current: chosenTerminal()?.id,
    onPick: (value) => {
      remember(TERMINAL_KEY, value);
      renderLayout();
    },
  });
  group.querySelector('legend').after(h('p', { class: 'settings-hint' }, 'Where the SSH button, and double-clicking a server, run ssh with that server’s name.'));
  return group;
}

const isMacLook = () => document.documentElement.dataset.platform !== 'windows';

function settingsButton() {
  const label = `Settings and version (${isMacLook() ? '⌘,' : 'Ctrl+,'})`;
  return h('button', { id: 'settings-btn', type: 'button', class: 'tool-btn', 'aria-label': 'Settings', title: label, onClick: () => openSettings() },
    icon('settings', 16));
}

/** "Lamplighter 0.1.7 (Windows, Azure only)": the line to quote when reporting a problem. */
function versionLine() {
  const info = state.info ?? {};
  return `Lamplighter ${info.version ?? 'unknown version'} (${isMacLook() ? 'Mac' : 'Windows'}, ${info.localEnabled ? 'Azure and Local tab' : 'Azure only'})`;
}

/** The keyboard shortcuts, in General. */
function shortcutList() {
  const rows = [
    [shortcut('K'), 'Go to a resource, view or command'],
    [`/  or  ${shortcut('F')}`, 'Search'],
    ['← → ↑ ↓', 'Move between cards'],
    [shortcut(','), 'Settings'],
    ['Esc', 'Clear the search, or close a dialog'],
  ];
  return h('section', { class: 'settings-group', 'aria-labelledby': 'keys-title' },
    h('h3', { id: 'keys-title', class: 'settings-heading' }, 'Keyboard'),
    h('dl', { class: 'shortcut-list' }, rows.flatMap(([keys, what]) => [
      h('dt', {}, keys.split('  or  ').flatMap((k, i) => (i ? [' or ', h('kbd', {}, k)] : [h('kbd', {}, k)]))),
      h('dd', {}, what),
    ])));
}

/**
 * A labelled group of choices, drawn as `style` "tiles" (an icon above each label, with an
 * optional caption) or a "toggle" (a segmented control). They're radio buttons underneath, so
 * arrow keys move between them and screen readers announce a group, as on both platforms.
 * `options` are [value, label, glyph, caption].
 */
function settingsChoice({ name, legend, options, current, onPick, style = 'tiles' }) {
  const radio = (value) => h('input', { type: 'radio', name, id: `${name}-${value}`, value, checked: value === current, onChange: () => onPick(value) });
  const choices = style === 'toggle'
    ? h('div', { class: 'segmented small settings-toggle' },
      options.map(([value, label, glyph]) => h('label', { class: 'segment' }, radio(value), icon(glyph, 14), label)))
    : h('div', { class: 'settings-tiles' },
      options.map(([value, label, glyph, caption]) => h('label', { class: 'settings-tile' },
        radio(value),
        icon(glyph, 22, 1.7),
        h('span', { class: 'tile-label' }, label),
        caption ? h('span', { class: 'tile-caption' }, caption) : null)));
  return h('fieldset', { class: 'settings-group' }, h('legend', {}, legend), choices);
}

let settingsDialog = null;

/** Appearance, the card layout, and which version this is. Windows has no app menu with an About item. */
/** `focusUpdate`: start on About's update part (Install and restart), as the sidebar notice does. */
/** The section Settings opened on last; the shortcut opens it there again. */
let settingsSection = 'general';

function openSettings({ focusUpdate = false, section = null } = {}) {
  if (settingsDialog) return;
  closeMenu({ restoreFocus: false });
  const opener = document.activeElement;
  const info = state.info ?? {};
  const dialog = h('dialog', { class: 'confirm settings', 'aria-labelledby': 'settings-title' });
  const finish = () => {
    dialog.close();
    dialog.remove();
    settingsDialog = null;
    // Opened by the shortcut or the tray, nothing had focus: the gear button gets it.
    const back = opener && opener !== document.body && opener.isConnected ? opener : document.getElementById('settings-btn');
    back?.focus();
  };
  const copy = h('button', {
    id: 'copy-version',
    type: 'button',
    class: 'secondary-btn small',
    onClick: async () => {
      // The button itself says how it went: it's where you're looking.
      try {
        await navigator.clipboard.writeText(versionLine());
        copy.lastChild.textContent = 'Copied';
      } catch {
        copy.lastChild.textContent = 'Couldn’t copy';
      }
      setTimeout(() => { if (copy.isConnected) copy.lastChild.textContent = 'Copy version'; }, 2000);
    },
  }, icon('copy', 13), h('span', {}, 'Copy version'));

  const general = [
    settingsChoice({
      name: 'set-appearance',
      legend: 'Appearance',
      options: APPEARANCES.map(([id, label]) => [id, label, APPEARANCE_GLYPH[id], id === 'system' ? `Follows ${isMacLook() ? 'macOS' : 'Windows'}` : null]),
      current: savedAppearance(),
      onPick: (value) => {
        remember(APPEARANCE_KEY, value);
        applyAppearance(value);
        render();
      },
    }),
    settingsChoice({
      name: 'set-layout',
      legend: 'Cards',
      style: 'toggle',
      options: LAYOUTS,
      current: state.layout,
      onPick: (value) => {
        state.layout = value;
        remember(LAYOUT_KEY, value);
        stillCards = true;
        renderLayout();
      },
    }),
    terminalSettings(),
    shortcutList(),
  ];
  const about = h('section', { class: 'settings-group', 'aria-labelledby': 'about-title' },
    h('h3', { id: 'about-title', class: 'settings-heading' }, 'About'),
    h('div', { class: 'about' },
      h('span', { class: 'brand-mark about-mark' }, icon('lighthouse', 22, 1.8)),
      h('div', { class: 'about-lines' },
        h('strong', {}, 'Lamplighter'),
        h('span', { id: 'about-version' }, `Version ${info.version ?? 'unknown'}`),
        h('span', {}, info.localEnabled ? 'Azure and the Local tab' : 'Azure only')),
      copy,
      h('div', { id: 'update-box', class: 'update-box', 'aria-live': 'polite' }, updateBoxContent()),
      h('p', { class: 'about-credit' },
        h('span', {}, 'Made by Chad Holden.'),
        h('span', {}, 'Released under the MIT License.'))));
  const limits = limitSettings();
  const sections = [
    ['general', 'General', 'sliders', general],
    ['alerts', 'Alerts', 'bell', [alertSettings()]],
    limits ? ['limits', 'Limits', 'metrics', [limits]] : null,
    ['about', 'About', 'lighthouse', [about]],
  ].filter(Boolean);
  let current = focusUpdate ? 'about' : section ?? settingsSection;
  if (!sections.some(([id]) => id === current)) current = 'general';

  const tabs = sections.map(([id, label, glyph]) => h('button', {
    type: 'button', role: 'tab', id: `settings-tab-${id}`, class: 'settings-tab',
    'aria-controls': `settings-panel-${id}`, 'aria-selected': String(id === current), tabindex: id === current ? '0' : '-1',
    onClick: () => show(id),
  }, icon(glyph, 15), label));
  const panels = sections.map(([id, , , body]) => h('div', {
    role: 'tabpanel', id: `settings-panel-${id}`, class: 'settings-panel', 'aria-labelledby': `settings-tab-${id}`, hidden: id !== current,
  }, body));
  const panelArea = h('div', { class: 'settings-panels' }, panels);
  function show(id, focusTab = false) {
    current = id;
    settingsSection = id;
    tabs.forEach((t, i) => {
      const on = sections[i][0] === id;
      t.setAttribute('aria-selected', String(on));
      t.tabIndex = on ? 0 : -1;
      if (on && focusTab) t.focus();
    });
    panels.forEach((p, i) => { p.hidden = sections[i][0] !== id; });
    panelArea.scrollTop = 0;
  }
  const tablist = h('div', {
    role: 'tablist', class: 'settings-tabs', 'aria-orientation': 'vertical', 'aria-label': 'Settings sections',
    onKeydown: (e) => {
      const i = sections.findIndex(([id]) => id === current);
      let to = null;
      if (e.key === 'ArrowDown' || e.key === 'ArrowRight') to = (i + 1) % sections.length;
      else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') to = (i - 1 + sections.length) % sections.length;
      else if (e.key === 'Home') to = 0;
      else if (e.key === 'End') to = sections.length - 1;
      if (to == null) return;
      e.preventDefault();
      show(sections[to][0], true);
    },
  }, tabs);

  dialog.append(
    h('div', { class: 'settings-layout' },
      h('nav', { class: 'settings-nav' }, h('h2', { id: 'settings-title' }, 'Settings'), tablist),
      panelArea),
    h('div', { class: 'confirm-actions' }, h('button', { type: 'button', class: 'secondary-btn', onClick: finish }, 'Close')),
  );
  dialog.addEventListener('cancel', (e) => {
    e.preventDefault();
    finish();
  });
  document.body.append(dialog);
  settingsDialog = dialog;
  dialog.showModal();
  const updateStart = focusUpdate ? (dialog.querySelector('#update-install') ?? dialog.querySelector('#update-check')) : null;
  (updateStart ?? dialog.querySelector(`#settings-panel-${current} input:checked`) ?? dialog.querySelector(`#settings-panel-${current} input`) ?? dialog.querySelector('[role="tab"][aria-selected="true"]'))?.focus();
  updateStart?.scrollIntoView({ block: 'nearest' });
  // A version the background check found is still current: installing checks again anyway.
  if (!['available', 'installing', 'off'].includes(updateState?.status)) checkForUpdate();
}

function applyLook(look) {
  document.documentElement.dataset.platform = look.platform;
}

/** Browser preview only: a switch for checking the Mac and Windows looks side by side. */
function lookSwitch(look) {
  const group = (label, key, options) =>
    h('nav', { class: 'segmented', 'aria-label': label },
      options.map(([value, text]) =>
        h('button', {
          type: 'button',
          class: 'segment',
          'aria-pressed': String(look[key] === value),
          onClick: () => {
            look[key] = value;
            remember(LOOK_KEY, JSON.stringify(look));
            applyLook(look);
            document.querySelector('.look-switch')?.replaceWith(lookSwitch(look));
          },
        }, text)));
  return h('div', { class: 'look-switch', role: 'group', 'aria-label': 'Preview look' },
    'Preview',
    group('Platform', 'platform', [['mac', 'Mac'], ['windows', 'Windows']]));
}

function setUpLook(info) {
  applyAppearance(savedAppearance());
  if (api.isApp) {
    applyLook({ platform: detectPlatform() });
    // Rust sets this only once Mica is really on (Windows 11), so the window is never left see-through.
    if (info.backdrop) document.documentElement.dataset.backdrop = info.backdrop;
    return;
  }
  let look = { platform: detectPlatform() === 'windows' ? 'windows' : 'mac' };
  try {
    look = { ...look, ...JSON.parse(recall(LOOK_KEY) ?? '{}') };
  } catch {
    /* keep the default */
  }
  const params = new URLSearchParams(location.search);
  if (params.get('platform')) look.platform = params.get('platform');
  // For screenshots: ?theme=light|dark|system sets the Appearance choice.
  if (['light', 'dark', 'system'].includes(params.get('theme'))) {
    remember(APPEARANCE_KEY, params.get('theme'));
    applyAppearance(params.get('theme'));
  }
  applyLook(look);
  document.body.append(lookSwitch(look));
}


// ---------- Quick jump (⌘K) ----------
// One box to go anywhere: a resource or server by name, a view, an account or a subscription, or
// a command. Letters only have to come in order ("tapi" finds Tuition API); runs of letters and
// the starts of words count for more.

const shortcut = (key) => (isMacLook() ? `⌘${key}` : `Ctrl+${key}`);
const WORD_START = /[\s\-_.·/(]/;

/** { score, hits } when every letter of `query` is in `text` in order (higher is better), else null. */
function fuzzy(text, query) {
  const t = text.toLowerCase();
  const q = query.toLowerCase().replace(/\s+/g, ' ');
  if (!q) return { score: 0, hits: [] };
  const at = t.indexOf(q);
  if (at >= 0) {
    const start = at === 0 || WORD_START.test(t[at - 1]);
    return { score: 1000 + (start ? 300 : 0) - at * 3 - (t.length - q.length), hits: Array.from({ length: q.length }, (_, i) => at + i) };
  }
  const hits = [];
  let score = 0;
  let from = 0;
  let run = 0;
  for (const ch of q) {
    if (ch === ' ') continue;
    const found = t.indexOf(ch, from);
    if (found < 0) return null;
    run = found === from && hits.length ? run + 1 : 0;
    const start = found === 0 || WORD_START.test(t[found - 1]);
    score += 10 + run * 10 + (start ? 20 : 0) - Math.min(found - from, 12);
    hits.push(found);
    from = found + 1;
  }
  score -= t.length * 0.3;
  // Letters scattered across the whole name aren't a match anyone meant.
  return score >= hits.length * 8 ? { score, hits } : null;
}

/** The label with the matched letters marked. */
function marked(text, hits) {
  if (!hits?.length) return text;
  const set = new Set(hits);
  const parts = [];
  let plain = '';
  let bold = '';
  for (let i = 0; i < text.length; i++) {
    if (set.has(i)) {
      if (plain) parts.push(plain);
      plain = '';
      bold += text[i];
    } else {
      if (bold) parts.push(h('mark', {}, bold));
      bold = '';
      plain += text[i];
    }
  }
  if (plain) parts.push(plain);
  if (bold) parts.push(h('mark', {}, bold));
  return parts;
}

/** Shows the Azure tab (if the Local one is up) and does `fn` there. */
function onAzure(fn) {
  const switching = state.source !== 'azure';
  state.source = 'azure';
  fn();
  if (switching) render();
}

function showServer(alias) {
  state.source = 'local';
  local.status = 'all';
  local.group = null;
  state.search = '';
  local.selected = alias;
  render();
}

/** Everything the box can go to. `kind` is shown at the end of the row. */
function paletteItems() {
  const items = [];
  const add = (kind, label, glyph, run, extra = {}) => items.push({ kind, label, glyph, run, ...extra });
  const all = inScope();
  if (state.tenantId) {
    for (const [id, label] of STATUSES) {
      const n = id === 'all' ? all.length : all.filter((r) => r.level === id).length;
      add('View', label, id === 'all' ? icon('grid', 15) : dot(id), () => onAzure(() => {
        state.view = 'resources';
        state.status = id;
        state.kind = null;
        selectionInView();
        renderLayout();
      }), { count: state.snapshot ? n : null });
    }
    for (const [id, label] of KINDS.filter(([k]) => all.some((r) => r.kind === k))) {
      add('Type', label, kindIcon(id, 15), () => onAzure(() => {
        state.view = 'resources';
        state.status = 'all';
        state.kind = id;
        selectionInView();
        renderLayout();
      }), { count: all.filter((r) => r.kind === id).length });
    }
    add('View', 'Watch List', icon('eye', 15), () => onAzure(() => openWatch()), { words: 'add resources groups types' });
    if (state.snapshot?.logSources?.length) add('View', 'Log Search', icon('logs', 15), () => onAzure(() => openLogs()), { words: 'application insights kql' });
  }
  if (localShown()) add('View', 'Local servers', icon('server', 15), () => { state.source = 'local'; render(); }, { words: 'ssh' });
  add('Command', 'Check All', icon('stethoscope', 15), () => {
    if (state.source === 'local') checkAllServers();
    else runCheck({ fresh: true });
  }, { words: 'refresh reload' });
  add('Command', 'Settings', icon('settings', 15), () => openSettings(), { key: shortcut(','), words: 'preferences alerts limits' });
  add('Command', 'Limits', icon('sliders', 15), () => openSettings({ section: 'limits' }), { words: 'thresholds cpu memory' });
  for (const [id, label] of APPEARANCES) {
    add('Appearance', `Appearance: ${label}`, icon(APPEARANCE_GLYPH[id], 15), () => {
      remember(APPEARANCE_KEY, id);
      applyAppearance(id);
      render();
    }, { words: id === 'dark' ? 'theme night' : 'theme', current: savedAppearance() === id });
  }
  if (state.tenants.length > 1) {
    for (const t of state.tenants) {
      add('Account', t.name, icon('cloud', 15), () => { if (t.id !== state.tenantId) chooseTenant(t.id); }, { words: t.account ?? '', current: t.id === state.tenantId });
    }
  }
  if (hasManySubscriptions()) {
    add('Subscription', 'All subscriptions', icon('layers', 15), () => onAzure(() => chooseSubscription(null)), { current: !chosenSubscription() });
    for (const g of subscriptionGroups()) {
      add('Subscription', g.id === TENANT_WIDE ? 'Tenant-wide (app registrations)' : g.name, icon('layers', 15),
        () => onAzure(() => chooseSubscription(g.id)), { current: chosenSubscription() === g.id, count: g.items.length });
    }
  }
  for (const r of sorted(resources())) {
    const nickname = nicknameFor(r.id);
    add(r.typeLabel || 'Resource', nameOf(r), kindIcon(r.kind, 15), () => revealResource(r.id), {
      level: r.level,
      resource: true,
      sub: r.resourceGroup,
      words: [nickname ? r.name : '', r.resourceGroup, r.typeLabel, r.address ?? ''].join(' '),
    });
  }
  if (localShown()) {
    for (const srv of sortedServers()) {
      add('Server', srv.alias, icon('server', 15), () => showServer(srv.alias), { level: serverLevel(srv.alias), resource: true, sub: srv.group ?? srv.address ?? '', words: [srv.summary, srv.group, srv.address].filter(Boolean).join(' ') });
    }
  }
  return items;
}

const PALETTE_LIMIT = 60;

/** With nothing typed: where to go, then whatever needs attention. With text: the best matches. */
function paletteResults(items, query) {
  const q = query.trim();
  if (!q) {
    const places = items.filter((i) => i.kind === 'View' || i.kind === 'Command');
    const attention = items.filter((i) => i.resource && (i.level === 'error' || i.level === 'warning'));
    return [...places, ...attention].slice(0, PALETTE_LIMIT).map((item) => ({ item, hits: [] }));
  }
  const found = [];
  for (const item of items) {
    const onLabel = fuzzy(item.label, q);
    // The rest (resource group, type, Azure name) only by whole words typed: "rg-sample", "vault".
    const words = item.words?.toLowerCase();
    const onWords = words && q.toLowerCase().split(/\s+/).every((w) => words.includes(w)) ? 400 : null;
    const score = Math.max(onLabel?.score ?? -Infinity, onWords ?? -Infinity);
    if (score === -Infinity) continue;
    // Resources and servers come first among matches as good as each other.
    found.push({ item, hits: onLabel?.hits ?? [], score: score + (item.resource ? 5 : 0) });
  }
  return found.sort((a, b) => b.score - a.score).slice(0, PALETTE_LIMIT);
}

let paletteEl = null;

/** Closes it and takes it out of the page straight away (the close event can come late in a hidden window). */
function closePalette() {
  if (!paletteEl) return;
  const dialog = paletteEl;
  paletteEl = null;
  dialog.close();
  dialog.remove();
}

function openPalette() {
  if (paletteEl) {
    paletteEl.querySelector('input')?.focus();
    return;
  }
  closeMenu({ restoreFocus: false });
  const items = paletteItems();
  let shown = [];
  let active = 0;
  const input = h('input', {
    id: 'palette-input', type: 'text', role: 'combobox', autocomplete: 'off', spellcheck: 'false',
    'aria-expanded': 'true', 'aria-controls': 'palette-list', 'aria-autocomplete': 'list',
    'aria-label': 'Go to', placeholder: 'Go to a resource, view or command…',
  });
  const list = h('ul', { id: 'palette-list', class: 'palette-list', role: 'listbox', 'aria-label': 'Results' });
  const dialog = h('dialog', { class: 'palette', 'aria-label': 'Quick jump' },
    h('div', { class: 'palette-field' }, icon('search', 16), input, h('kbd', {}, 'esc')),
    list,
    h('p', { class: 'palette-foot' },
      h('span', {}, h('kbd', {}, '↑'), h('kbd', {}, '↓'), ' to move'),
      h('span', {}, h('kbd', {}, isMacLook() ? 'return' : 'Enter'), ' to go'),
      h('span', {}, h('kbd', {}, shortcut('K')), ' opens this anywhere')));
  paletteEl = dialog;

  const sync = () => {
    list.querySelectorAll('[role="option"]').forEach((li, i) => li.setAttribute('aria-selected', String(i === active)));
    if (shown.length) {
      input.setAttribute('aria-activedescendant', `palette-opt-${active}`);
      list.querySelector(`#palette-opt-${active}`)?.scrollIntoView({ block: 'nearest' });
    } else {
      input.removeAttribute('aria-activedescendant');
    }
  };
  const choose = (i) => {
    const pick = shown[i]?.item;
    if (!pick) return;
    closePalette();
    pick.run();
    // On to the card it showed, so the arrow keys carry on from there.
    if (pick.resource) document.querySelector('.card.selected .name-btn')?.focus({ preventScroll: true });
  };
  const row = ({ item, hits }, i) => h('li', {
    id: `palette-opt-${i}`, role: 'option', class: 'palette-item', 'aria-selected': 'false',
    onClick: () => choose(i),
    onPointermove: () => {
      if (active !== i) {
        active = i;
        sync();
      }
    },
  },
  h('span', { class: 'palette-glyph' }, item.glyph),
  h('span', { class: 'palette-label' }, h('span', { class: 'palette-name' }, marked(item.label, hits)), item.sub ? h('span', { class: 'palette-sub' }, item.sub) : null),
  item.level && item.level !== 'ok' && item.level !== 'unknown' ? dot(item.level) : null,
  item.current ? h('span', { class: 'palette-current' }, icon('check', 13)) : null,
  item.count != null ? h('span', { class: 'palette-count' }, String(item.count)) : null,
  item.key ? h('kbd', {}, item.key) : null,
  h('span', { class: 'palette-kind' }, item.kind));
  const draw = () => {
    shown = paletteResults(items, input.value);
    active = Math.min(active, Math.max(0, shown.length - 1));
    list.replaceChildren(...(shown.length
      ? shown.map(row)
      : [h('li', { class: 'palette-none', role: 'presentation' }, `Nothing matches “${input.value.trim()}”.`)]));
    sync();
  };

  input.addEventListener('input', () => {
    active = 0;
    draw();
  });
  input.addEventListener('keydown', (e) => {
    const n = shown.length;
    if (e.key === 'ArrowDown' || (e.key === 'n' && e.ctrlKey)) active = n ? (active + 1) % n : 0;
    else if (e.key === 'ArrowUp' || (e.key === 'p' && e.ctrlKey)) active = n ? (active - 1 + n) % n : 0;
    else if (e.key === 'PageDown') active = Math.min(n - 1, active + 8);
    else if (e.key === 'PageUp') active = Math.max(0, active - 8);
    else if (e.key === 'Enter') {
      e.preventDefault();
      choose(active);
      return;
    } else return;
    e.preventDefault();
    sync();
  });
  // A click on the dimmed window around it closes it.
  dialog.addEventListener('click', (e) => {
    if (e.target === dialog) closePalette();
  });
  dialog.addEventListener('cancel', (e) => {
    e.preventDefault();
    closePalette();
  });
  document.body.append(dialog);
  dialog.showModal();
  input.focus();
  draw();
}

/** Typing in a field (or a dialog being open) means the single-key shortcuts are letters. */
function typingSomewhere(e) {
  const t = e.target;
  return t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement || t?.isContentEditable;
}

function onGlobalKey(e) {
  const mod = isMacLook() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  const key = e.key.toLowerCase();
  // ⌘, on a Mac and Ctrl+, on Windows, as in most apps.
  if (mod && !e.altKey && !e.shiftKey && key === ',') {
    e.preventDefault();
    openSettings();
    return;
  }
  if (mod && !e.altKey && !e.shiftKey && key === 'k') {
    e.preventDefault();
    if (paletteEl) closePalette();
    else if (!document.querySelector('dialog[open]')) openPalette();
    return;
  }
  if (document.querySelector('dialog[open]')) return;
  const search = () => {
    const box = document.getElementById('search');
    if (!box) return false;
    box.focus();
    box.select();
    return true;
  };
  if (mod && !e.altKey && !e.shiftKey && key === 'f') {
    if (search()) e.preventDefault();
    return;
  }
  if (e.key === '/' && !mod && !e.altKey && !typingSomewhere(e)) {
    if (search()) e.preventDefault();
  }
}

async function start() {
  try {
    state.info = await api.appInfo();
  } catch (e) {
    console.error(e);
  }
  setUpLook(state.info);
  setUpTips();
  try {
    state.nicknames = await api.nicknames();
  } catch (e) {
    console.error(e);
  }
  api.onCheckProgress(onCheckProgress);
  api.limits().then((l) => { state.limits = l; }).catch((e) => console.error(e));
  api.typeNames().then((n) => { state.typeNames = n ?? {}; }).catch((e) => console.error(e));
  render();
  api.onOpenSettings(() => openSettings());
  api.onAlertOpen((target) => openFromAlert(target)).catch((e) => console.error(e));
  api.onUpdateAvailable((found) => updateFound(found));
  document.addEventListener('keydown', onGlobalKey);
  api.onCheckNow(() => {
    runCheck({ fresh: true });
    if (localShown()) checkAllServers();
  });
  setInterval(() => {
    if (!state.checking && state.tenantId) runCheck();
    if (localShown()) {
      if (!local.checking.size) checkAllServers();
    } else if (state.info.localEnabled) {
      loadLocalInfo();
    }
  }, CHECK_EVERY_MINUTES * 60 * 1000);
  if (state.info.localEnabled) {
    api.onLocalOutput(({ alias, text }) => {
      const run = local.runs[alias];
      if (!run) return;
      run.log.push(text);
      if (run.log.length > 4000) run.log.splice(0, run.log.length - 3000);
      if (state.source === 'local' && local.selected === alias) scheduleLocalRender();
    });
    // A hosts.conf made while Lamplighter is open shows the tab the next time its window is used.
    window.addEventListener('focus', () => {
      if (!localShown()) loadLocalInfo();
    });
    if (api.isApp) await loadLocalInfo();
    else loadServers();
  }
  setInterval(() => {
    const label = document.getElementById('checked-label');
    if (label) label.textContent = checkedLabel();
  }, 60 * 1000);
  // Last time's accounts and cards at once; the fresh account list and the check start together
  // (Rust shares one az account list between them).
  if (await showCached()) {
    runCheck();
    await loadTenants({ check: false });
  } else {
    await loadTenants();
  }
}

start();
