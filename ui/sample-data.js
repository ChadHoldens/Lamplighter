// Made-up data for the browser preview only (npm run preview). The real app never loads it.
// Shapes match src-tauri/src/model.rs.

const WORK = '00000000-0000-0000-0000-0000000000a1';
const PERSONAL = '00000000-0000-0000-0000-0000000000b2';

export const SAMPLE_TENANTS = [
  {
    id: WORK,
    name: 'Work (sample)',
    isDefault: true,
    account: 'you@example.ca',
    accountType: 'user',
    subscriptions: [
      { id: '11111111-0000-0000-0000-000000000001', name: 'Sample Production' },
      { id: '11111111-0000-0000-0000-000000000002', name: 'Sample Development' },
      { id: '11111111-0000-0000-0000-000000000003', name: 'Sample Shared' },
      { id: '11111111-0000-0000-0000-000000000004', name: 'Sample Data' },
    ],
  },
  {
    id: PERSONAL,
    name: 'Second account (sample)',
    isDefault: false,
    account: 'you@second.example',
    accountType: 'user',
    subscriptions: [{ id: '22222222-0000-0000-0000-000000000001', name: 'Sample Personal' }],
  },
];

const SUB = '11111111-0000-0000-0000-000000000001';
const APPI = `/subscriptions/${SUB}/resourceGroups/rg-sample/providers/microsoft.insights/components/appi-sample-prod`;
const LOG_SOURCES = [
  { id: APPI, name: 'appi-sample-prod', resourceGroup: 'rg-sample', subscriptionId: SUB, roles: ['Grant Sample (Worker)', 'payment-api', 'SampleQueue (Production)', 'student-sample-hub', 'tuition-api'], readable: true, note: null },
  {
    id: `/subscriptions/${SUB}/resourceGroups/rg-sample/providers/microsoft.insights/components/appi-sample-restricted`,
    name: 'appi-sample-restricted',
    resourceGroup: 'rg-sample',
    subscriptionId: SUB,
    roles: [],
    readable: false,
    note: 'private network only',
  },
];
const TYPE_PATH = {
  appService: 'Microsoft.Web/sites',
  functionApp: 'Microsoft.Web/sites',
  appServicePlan: 'Microsoft.Web/serverfarms',
  sqlManagedInstance: 'Microsoft.Sql/managedInstances',
  logicApp: 'Microsoft.Logic/workflows',
  dataFactory: 'Microsoft.DataFactory/factories',
  keyVault: 'Microsoft.KeyVault/vaults',
};
const LABEL = {
  appService: 'App Service',
  functionApp: 'Function App',
  appServicePlan: 'App Service Plan',
  sqlManagedInstance: 'SQL Managed Instance',
  logicApp: 'Logic App',
  dataFactory: 'Data Factory',
  keyVault: 'Key Vault',
};

function resource(name, kind, fields) {
  const site = kind === 'appService' || kind === 'functionApp';
  return {
    id: `/subscriptions/${SUB}/resourceGroups/rg-sample/providers/${TYPE_PATH[kind]}/${name}`,
    name,
    kind,
    typeLabel: LABEL[kind],
    subtitle: LABEL[kind],
    address: site ? `${name}.azurewebsites.net` : null,
    subscriptionId: SUB,
    resourceGroup: 'rg-sample',
    location: 'canadacentral',
    level: 'ok',
    statusText: 'All good',
    issues: [],
    passed: site ? ['HTTPS only', 'FTP off', 'TLS 1.2 or later', 'Remote debugging off', 'Supported runtime'] : [],
    stats: site ? [stat('5xx · 24 h', '0'), stat('Response', '160 ms')] : [],
    rings: [],
    facts: [
      ...(site ? [{ label: 'Plan', value: 'asp-sample-prod · P1v3' }] : []),
      { label: 'Region', value: 'Canada Central' },
      { label: 'Resource group', value: 'rg-sample' },
      { label: 'Subscription', value: 'Sample Production' },
    ],
    hourly: site ? hours(1) : [],
    links: [...(site ? ['site', 'logStream', 'portal'] : kind === 'appServicePlan' || kind === 'sqlManagedInstance' ? ['metrics', 'portal'] : kind === 'keyVault' ? ['secrets', 'portal'] : ['portal']), ...(kind === 'certificate' ? [] : ['diagnose'])],
    actions: site ? ['restart', 'stop'] : [],
    targets: [],
    expiries: [],
    expirySummary: null,
    note: null,
    // grant-sample-api is linked by Azure's tag, but its telemetry goes by another name: All apps.
    logs: !site ? null : ['payment-api', 'tuition-api', 'student-sample-hub'].includes(name) ? { sourceId: APPI, role: name } : name === 'grant-sample-api' ? { sourceId: APPI, role: '' } : null,
    ...fields,
  };
}

// Made-up items for the sample production vault (names, dates and tags only, as in the app).
const vaultItem = (name, kind, expires, expiryLevel, extra = {}) => ({
  name,
  kind,
  uri: `https://kv-sample-prod.vault.azure.net/${kind}s/${name}`,
  enabled: true,
  expires,
  expiryLevel,
  updated: '2 Nov 2026',
  contentType: null,
  tags: [],
  ...extra,
});
const SAMPLE_VAULT_ITEMS = [
  vaultItem('sample-api-key', 'secret', '12 Dec 2026', 'warning', { tags: ['app: payment-api'] }),
  vaultItem('sample-old-token', 'secret', '2 Jun 2026', 'error'),
  vaultItem('sample-db-connection', 'secret', null, null, { contentType: 'text/plain', tags: ['app: tuition-api', 'owner: platform'] }),
  vaultItem('sample-storage-key', 'secret', '1 Aug 2027', 'ok', { tags: ['app: sample-functions'] }),
  vaultItem('sample-redis-password', 'secret', null, null),
  vaultItem('sample-smtp-password', 'secret', '30 Apr 2027', 'ok'),
  vaultItem('sample-graph-client-secret', 'secret', '1 Mar 2027', 'ok', { tags: ['app: student-sample-hub'] }),
  vaultItem('sample-payments-webhook', 'secret', null, null, { tags: ['app: payment-api'] }),
  vaultItem('sample-feature-flags', 'secret', null, null, { contentType: 'application/json' }),
  vaultItem('sample-legacy-ftp', 'secret', null, null, { enabled: false, tags: ['retire: 2027'] }),
  vaultItem('sample-wildcard', 'certificate', '26 Dec 2026', 'warning', { contentType: 'application/x-pkcs12' }),
  vaultItem('sample-internal-ca', 'certificate', '9 Sep 2028', 'ok', { contentType: 'application/x-pem-file' }),
  vaultItem('sample-signing-key', 'key', '14 Feb 2027', 'ok'),
  vaultItem('sample-encryption-key', 'key', null, null, { tags: ['owner: platform'] }),
  ...Array.from({ length: 24 }, (_, i) => vaultItem(`sample-service-${String(i + 1).padStart(2, '0')}`, 'secret', i % 3 ? null : '15 Jun 2027', i % 3 ? null : 'ok')),
].sort((a, b) => a.name.localeCompare(b.name));

const siteId = (name) => `/subscriptions/${SUB}/resourceGroups/rg-sample/providers/Microsoft.Web/sites/${name}`;

function target(site, slot, level, statusText, actions = ['restart', 'stop']) {
  return {
    id: slot ? `${siteId(site)}/slots/${slot}` : siteId(site),
    siteId: siteId(site),
    siteName: site,
    slot,
    level,
    statusText,
    address: slot ? `${site}-${slot}.azurewebsites.net` : `${site}.azurewebsites.net`,
    actions,
  };
}

const TUITION_SLOTS = [target('tuition-api', 'dev', 'unknown', 'Stopped', ['start']), target('tuition-api', 'staging', 'ok', 'Running')];

function expiry(name, what, date, relative, level, state) {
  return { name, what, date, relative, level, state };
}

function stat(label, value, level = 'ok') {
  return { label, value, level };
}

function ring(label, percent, detail) {
  return { label, percent, level: percent >= 90 ? 'error' : percent >= 80 ? 'warning' : 'ok', detail };
}

function issue(kind, level, title, detail) {
  return { kind, level, title, detail };
}

const SHAPE = [22, 18, 15, 14, 13, 15, 22, 38, 58, 72, 80, 84, 86, 82, 78, 80, 76, 70, 58, 46, 38, 32, 28, 24];
function hours(scale, errorHours = []) {
  return SHAPE.map((v, i) => ({ requests: Math.round(v * 24 * scale), errors: errorHours.includes(i) ? 4 : 0 }));
}

const SAMPLE = {
  [WORK]: [
    resource('payment-api', 'appService', {
      subtitle: 'App Service · .NET 10',
      level: 'error',
      statusText: 'Down · +1 more',
      issues: [
        issue('down', 'error', 'Down', 'Your web app is unavailable. Azure is looking into what caused it.'),
        issue('errorSpike', 'warning', '1,284 server errors in 24 h', 'HTTP 5xx responses in the last 24 hours. The log stream usually shows why.'),
      ],
      stats: [stat('5xx · 24 h', '1,284', 'warning'), stat('Response', '—')],
      hourly: hours(0.6, [16, 17, 18, 19, 20, 21, 22, 23]),
    }),
    resource('sqlmi-sample-prod', 'sqlManagedInstance', {
      subtitle: 'SQL Managed Instance · 8 vCores',
      level: 'warning',
      statusText: 'Storage 86% of 1.0 TB',
      issues: [issue('storage', 'warning', 'Storage 86% of 1.0 TB', 'Writes fail once it’s full. Raise the reserved storage or clean up first.')],
      rings: [ring('Storage', 86, '880 GB of 1.0 TB'), ring('CPU', 34, 'average, last 15 min')],
      facts: [
        { label: 'Tier', value: 'GeneralPurpose · 8 vCores' },
        { label: 'Region', value: 'Canada Central' },
        { label: 'Resource group', value: 'rg-sample-data' },
        { label: 'Subscription', value: 'Sample Data' },
      ],
    }),
    resource('tuition-api', 'appService', {
      subtitle: 'App Service · .NET 8',
      level: 'warning',
      statusText: 'Certificate expires in 9 days · +2 more',
      issues: [
        issue('certExpiring', 'warning', 'Certificate expires in 9 days', '*.sample.example on 2 custom domains, expires 9 Dec 2026.'),
        issue('unsupportedRuntime', 'warning', '.NET 8 support ended 10 Nov 2026', 'Microsoft no longer patches this runtime. Move the app to a supported version.'),
        issue('ftpOn', 'warning', 'FTP is turned on', 'FTPS state is “All allowed”. Turn it off unless a deploy still uses FTP.'),
      ],
      passed: ['HTTPS only', 'TLS 1.2 or later', 'Remote debugging off', 'Health check path'],
      stats: [stat('5xx · 24 h', '12'), stat('Response', '210 ms')],
      hourly: hours(2, [9, 13, 17]),
      facts: [
        { label: 'Plan', value: 'asp-sample-prod · P1v3' },
        { label: 'Region', value: 'Canada Central' },
        { label: 'Resource group', value: 'rg-sample' },
        { label: 'Subscription', value: 'Sample Production' },
        { label: 'Deployment slots', value: 'dev, staging' },
      ],
      targets: TUITION_SLOTS,
    }),
    resource('asp-sample-prod', 'appServicePlan', {
      subtitle: 'App Service Plan · P1v3 · 14 apps',
      level: 'warning',
      statusText: 'Memory 88% across 14 apps',
      issues: [issue('memory', 'warning', 'Memory 88% across 14 apps', 'Apps on this plan may slow down or restart. Scale up, or move an app to another plan.')],
      rings: [ring('CPU', 41, 'average, last 5 min'), ring('Memory', 88, 'average, last 5 min')],
      facts: [{ label: 'Pricing tier', value: 'P1v3' }, { label: 'Region', value: 'Canada Central' }, { label: 'Resource group', value: 'rg-sample' }],
      targets: [
        target('grant-sample-api', null, 'warning', '.NET 8 support ended 10 Nov 2026'),
        target('payment-api', null, 'error', 'Down · +1 more'),
        target('student-sample-hub', null, 'ok', 'All good'),
        target('tuition-api', null, 'warning', 'Certificate expires in 9 days · +2 more'),
        ...TUITION_SLOTS,
      ],
    }),
    resource('asp-sample-old', 'appServicePlan', {
      subtitle: 'App Service Plan · S1 · 0 apps',
      level: 'warning',
      statusText: 'No apps on this plan',
      issues: [issue('emptyPlan', 'warning', 'No apps on this plan', 'You’re still paying for its S1 instances. Delete the plan if nothing will move onto it.')],
      rings: [ring('CPU', 2, 'average, last 5 min'), ring('Memory', 31, 'average, last 5 min')],
    }),
    resource('grant-sample-api', 'appService', {
      subtitle: 'App Service · .NET 8',
      level: 'warning',
      statusText: '.NET 8 support ended 10 Nov 2026',
      issues: [issue('unsupportedRuntime', 'warning', '.NET 8 support ended 10 Nov 2026', 'Microsoft no longer patches this runtime. Move the app to a supported version.')],
      passed: ['HTTPS only', 'FTP off', 'TLS 1.2 or later', 'Remote debugging off'],
      stats: [stat('5xx · 24 h', '0'), stat('Response', '145 ms')],
    }),
    resource('legacy-sample-api', 'appService', {
      subtitle: 'App Service · .NET 10',
      level: 'warning',
      statusText: 'Minimum TLS is 1.0',
      issues: [issue('oldTls', 'warning', 'Minimum TLS is 1.0', 'Clients can still connect with outdated TLS. Set the minimum to 1.2.')],
      passed: ['HTTPS only', 'FTP off', 'Remote debugging off', 'Supported runtime'],
    }),
    resource('student-sample-hub', 'appService', { subtitle: 'App Service · Node 22 LTS', stats: [stat('5xx · 24 h', '0'), stat('Response', '180 ms')] }),
    resource('sample-functions', 'functionApp', { subtitle: 'Function App · .NET 10', stats: [stat('5xx · 24 h', '0'), stat('Response', '95 ms')] }),
    resource('la-sample-upload', 'logicApp', { subtitle: 'Logic App · Enabled', statusText: 'Available' }),
    resource('adf-sample-factory', 'dataFactory', { statusText: 'Available' }),
    resource('kv-sample-prod', 'keyVault', {
      level: 'warning',
      statusText: 'Secret “sample-api-key” expires in 12 days · +1 more',
      issues: [
        issue('secretExpiring', 'warning', 'Secret “sample-api-key” expires in 12 days', 'In kv-sample-prod. Expiry date: 12 Dec 2026.'),
        issue('secretExpiring', 'warning', 'Certificate “sample-wildcard” expires in 26 days', 'In kv-sample-prod. Expiry date: 26 Dec 2026.'),
      ],
      stats: [stat('Items', '38'), stat('Next expiry', '12 Dec 2026', 'warning')],
      expiries: [
        expiry('sample-old-token', 'Secret', '2 Jun 2026', 'expired 181 days ago', 'unknown', 'stale'),
        expiry('sample-api-key', 'Secret', '12 Dec 2026', 'expires in 12 days', 'warning', 'soon'),
        expiry('sample-wildcard', 'Certificate', '26 Dec 2026', 'expires in 26 days', 'warning', 'soon'),
        expiry('sample-signing-key', 'Key', '14 Feb 2027', 'expires in 76 days', 'ok', 'later'),
      ],
      expirySummary: '21 more expire after 90 days · 13 have no expiry date',
      vaultItems: SAMPLE_VAULT_ITEMS,
    }),
    resource('kv-sample-private', 'keyVault', {
      level: 'unknown',
      statusText: 'Can’t read expiry dates',
      note: 'The vault’s firewall doesn’t allow this computer, so its expiry dates weren’t read.',
    }),
    resource('Sample Tuition API', 'keyVault', {
      id: '/applications/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0',
      kind: 'appRegistration',
      typeLabel: 'App Registration',
      subtitle: 'App Registration · 2 client secrets',
      level: 'warning',
      statusText: 'Client secret “prod” expires in 13 days',
      issues: [issue('secretExpiring', 'warning', 'Client secret “prod” expires in 13 days', 'There’s no newer one on this app registration yet. Add one, and update whatever signs in with it. Expiry date: 13 Dec 2026.')],
      stats: [stat('Credentials', '2'), stat('Next expiry', '13 Dec 2026', 'warning')],
      expiries: [
        expiry('2024 secret', 'Client secret', '1 Mar 2026', 'expired 274 days ago', 'unknown', 'stale'),
        expiry('prod', 'Client secret', '13 Dec 2026', 'expires in 13 days', 'warning', 'soon'),
      ],
      facts: [
        { label: 'Application (client) ID', value: '0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0' },
        { label: 'Credentials', value: '2 client secrets' },
        { label: 'Directory', value: 'Entra ID' },
      ],
      links: ['credentials'],
    }),
  ],
  [PERSONAL]: [
    resource('sample-site', 'appService', { subtitle: 'App Service · PHP 8.4', stats: [stat('5xx · 24 h', '0'), stat('Response', '240 ms')] }),
    resource('asp-sample-personal', 'appServicePlan', {
      subtitle: 'App Service Plan · B1 · 1 app',
      statusText: 'All good · 1 app',
      rings: [ring('CPU', 12, 'average, last 5 min'), ring('Memory', 46, 'average, last 5 min')],
    }),
  ],
};

// Spreads the sample resources over the sample subscriptions and resource groups, so the preview shows the per-subscription view.
const SAMPLE_PLACES = {
  'sqlmi-sample-prod': 'Sample Data',
  'adf-sample-factory': 'Sample Data',
  'asp-sample-old': 'Sample Development',
  'grant-sample-api': 'Sample Development',
  'legacy-sample-api': 'Sample Development',
  'kv-sample-prod': 'Sample Shared',
  'kv-sample-private': 'Sample Shared',
  'la-sample-upload': 'Sample Shared',
};

// Sites stay in rg-sample: the plan's app list points at them there.
const SAMPLE_GROUPS = {
  'sqlmi-sample-prod': 'rg-sample-data',
  'adf-sample-factory': 'rg-sample-data',
  'kv-sample-prod': 'rg-sample-shared',
  'kv-sample-private': 'rg-sample-shared',
  'la-sample-upload': 'rg-sample-shared',
  'asp-sample-old': 'rg-sample-dev',
};

function placeSample(tenant, r) {
  // App registrations belong to the tenant, not to a subscription (as in the real app).
  if (r.kind === 'appRegistration') return { ...r, subscriptionId: '' };
  const sub = tenant.subscriptions.length === 1
    ? tenant.subscriptions[0]
    : tenant.subscriptions.find((s) => s.name === (SAMPLE_PLACES[r.name] ?? 'Sample Production'));
  const group = SAMPLE_GROUPS[r.name] ?? r.resourceGroup;
  return {
    ...r,
    id: r.id.replace('/resourceGroups/rg-sample/', `/resourceGroups/${group}/`),
    resourceGroup: group,
    subscriptionId: sub.id,
    facts: r.facts.map((f) => (f.label === 'Subscription' ? { ...f, value: sub.name } : f.label === 'Resource group' ? { ...f, value: group } : f)),
  };
}

// ---------- Your limits and watch list, as the app applies them (src-tauri/src/limits.rs, watch.rs) ----------

export const DEFAULT_LIMITS = {
  cpu: { warning: 80, urgent: 90 },
  memory: { warning: 80, urgent: 90 },
  storage: { warning: 80, urgent: 90 },
  errors: { warning: 100, urgent: null },
  expiry: { warning: 30, urgent: 7 },
};

const KIND_ORDER = ['down', 'certExpiring', 'secretExpiring', 'degraded', 'stopped', 'errorSpike', 'storage', 'memory', 'cpu', 'unsupportedRuntime', 'httpsOff', 'ftpOn', 'oldTls', 'remoteDebugging', 'emptyPlan'];
const LEVEL_ORDER = ['unknown', 'ok', 'warning', 'error'];
const usageLevel = (percent, b) => (percent >= b.urgent ? 'error' : percent >= b.warning ? 'warning' : 'ok');

function limitsFor(limits, id) {
  const own = limits?.resources?.[id.toLowerCase()] ?? {};
  const d = limits?.defaults ?? DEFAULT_LIMITS;
  return { ...d, ...Object.fromEntries(Object.entries(own).filter(([, v]) => v)) };
}

/** A sample card scored again against your limits, as azure_rescore does in the app. */
function scored(r, limits) {
  const L = limitsFor(limits, r.id);
  const pct = (label) => r.rings.find((g) => g.label === label)?.percent;
  const bandOf = { CPU: L.cpu, Memory: L.memory, Storage: L.storage };
  let issues = r.issues;
  let { stats } = r;
  let allGood = 'All good';
  if (r.kind === 'appServicePlan' || r.kind === 'sqlManagedInstance') {
    issues = issues.filter((i) => !['cpu', 'memory', 'storage'].includes(i.kind));
    const add = (kind, percent, band, title, detail) => {
      const level = percent == null ? 'ok' : usageLevel(percent, band);
      if (level !== 'ok') issues.push(issue(kind, level, title, detail));
    };
    if (r.kind === 'appServicePlan') {
      const apps = r.subtitle.split(' · ').pop();
      allGood = `All good · ${apps}`;
      add('memory', pct('Memory'), L.memory, `Memory ${pct('Memory')}% across ${apps}`, 'Apps on this plan may slow down or restart. Scale up, or move an app to another plan.');
      add('cpu', pct('CPU'), L.cpu, `CPU ${pct('CPU')}% across ${apps}`, 'Sustained high CPU slows every app on the plan. Scale up or out.');
    } else {
      const total = r.rings.find((g) => g.label === 'Storage')?.detail.split(' of ').pop();
      add('storage', pct('Storage'), L.storage, `Storage ${pct('Storage')}% of ${total}`, 'Writes fail once it’s full. Raise the reserved storage or clean up first.');
      add('cpu', pct('CPU'), L.cpu, `CPU ${pct('CPU')}%`, 'Sustained high CPU slows every database on the instance.');
    }
  }
  const fives = stats.find((st) => st.label === '5xx · 24 h');
  if (fives && fives.value !== '—') {
    const n = Number(fives.value.replace(/,/g, ''));
    const level = L.errors.urgent != null && n >= L.errors.urgent ? 'error' : n >= L.errors.warning ? 'warning' : 'ok';
    issues = issues.filter((i) => i.kind !== 'errorSpike');
    if (level !== 'ok') issues.push(issue('errorSpike', level, `${n.toLocaleString('en-CA')} server errors in 24 h`, 'HTTP 5xx responses in the last 24 hours. The log stream usually shows why.'));
    stats = stats.map((st) => (st === fives ? { ...st, level } : st));
  }
  if (issues === r.issues) return r;
  issues = [...issues].sort((a, b) => LEVEL_ORDER.indexOf(b.level) - LEVEL_ORDER.indexOf(a.level) || KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind));
  const level = issues.reduce((worst, i) => (LEVEL_ORDER.indexOf(i.level) > LEVEL_ORDER.indexOf(worst) ? i.level : worst), 'ok');
  const statusText = issues.length === 0 ? allGood : issues.length === 1 ? issues[0].title : `${issues[0].title} · +${issues.length - 1} more`;
  return { ...r, issues, stats, level, statusText, rings: r.rings.map((g) => ({ ...g, level: usageLevel(g.percent, bandOf[g.label] ?? L.cpu) })) };
}

const QUIET_TYPES = new Set(['microsoft.insights/actiongroups', 'microsoft.insights/metricalerts', 'microsoft.insights/scheduledqueryrules', 'microsoft.insights/activitylogalerts', 'microsoft.insights/autoscalesettings', 'microsoft.insights/workbooks', 'microsoft.insights/webtests', 'microsoft.insights/datacollectionrules', 'microsoft.alertsmanagement/smartdetectoralertrules', 'microsoft.portal/dashboards', 'microsoft.network/networkwatchers', 'microsoft.security/automations']);
const SUPPORTED_TYPES = new Set(Object.values(TYPE_PATH).map((t) => t.toLowerCase()).concat(['microsoft.web/sites/slots', 'microsoft.web/certificates']));
export const SAMPLE_TYPE_NAMES = {
  'microsoft.web/sites': 'App Service',
  'microsoft.web/serverfarms': 'App Service plan',
  'microsoft.sql/managedinstances': 'SQL Managed Instance',
  'microsoft.logic/workflows': 'Logic App',
  'microsoft.datafactory/factories': 'Data Factory',
  'microsoft.keyvault/vaults': 'Key Vault',
  'microsoft.storage/storageaccounts': 'Storage account',
  'microsoft.documentdb/databaseaccounts': 'Cosmos DB account',
  'microsoft.cache/redis': 'Azure Cache for Redis',
  'microsoft.app/containerapps': 'Container App',
  'microsoft.servicebus/namespaces': 'Service Bus namespace',
  'microsoft.insights/components': 'Application Insights',
  'microsoft.insights/actiongroups': 'Action group',
};
const typeLabel = (t) => SAMPLE_TYPE_NAMES[t] ?? t.split('/').pop();
const typeOf = (r) => (r.resourceType ?? TYPE_PATH[r.kind] ?? '').toLowerCase();

function ruleMatches(rule, c) {
  const t = typeOf(c);
  const same = (a, b) => (a ?? '').toLowerCase() === (b ?? '').toLowerCase();
  if (rule.kind === 'group') return same(c.subscriptionId, rule.subscriptionId) && same(c.resourceGroup, rule.resourceGroup);
  if (rule.kind === 'type') return (t === rule.resourceType || t === `${rule.resourceType}/slots`) && (!rule.subscriptionId || same(c.subscriptionId, rule.subscriptionId));
  const id = c.id.toLowerCase();
  const want = rule.id.toLowerCase();
  return id === want || id.startsWith(`${want}/slots/`);
}

// Resources of types Lamplighter has no checks of its own for: they show up only when your watch list adds them.
function otherSample(name, resourceType, group, subscription, sku, health) {
  const label = typeLabel(resourceType);
  const title = label[0].toUpperCase() + label.slice(1);
  const issues = health === 'Degraded' ? [issue('degraded', 'warning', 'Degraded', 'Azure Resource Health reports reduced performance.')] : [];
  const provider = resourceType.split('/');
  return {
    id: `/subscriptions/${SUB}/resourceGroups/${group}/providers/${provider[0]}/${provider[1]}/${name}`,
    name,
    resourceType,
    subscriptionName: subscription,
    kind: 'other',
    typeLabel: title,
    subtitle: sku ? `${title} · ${sku}` : title,
    address: null,
    subscriptionId: SUB,
    resourceGroup: group,
    location: 'canadacentral',
    level: health ? (issues.length ? 'warning' : 'ok') : 'unknown',
    statusText: health ? (issues[0]?.title ?? 'Available') : 'No Resource Health data from Azure',
    issues,
    passed: [],
    stats: [],
    rings: [],
    facts: [
      { label: 'Type', value: resourceType },
      { label: 'Region', value: 'Canada Central' },
      { label: 'Resource group', value: group },
      { label: 'Subscription', value: subscription },
    ],
    hourly: [],
    links: ['portal', 'diagnose'],
    actions: [],
    targets: [],
    expiries: [],
    expirySummary: null,
    note: null,
    logs: null,
  };
}

const SAMPLE_OTHER = {
  [WORK]: [
    otherSample('stsampledata', 'microsoft.storage/storageaccounts', 'rg-sample-data', 'Sample Data', 'Standard_GRS', 'Available'),
    otherSample('cosmos-sample', 'microsoft.documentdb/databaseaccounts', 'rg-sample-data', 'Sample Data', null, 'Available'),
    otherSample('ca-sample-worker', 'microsoft.app/containerapps', 'rg-sample', 'Sample Production', null, 'Degraded'),
    otherSample('redis-sample', 'microsoft.cache/redis', 'rg-sample', 'Sample Production', 'Standard', 'Available'),
    otherSample('appi-sample-prod', 'microsoft.insights/components', 'rg-sample', 'Sample Production', null, null),
    otherSample('sb-sample-events', 'microsoft.servicebus/namespaces', 'rg-sample-shared', 'Sample Shared', 'Standard', 'Available'),
    otherSample('stsamplelogs', 'microsoft.storage/storageaccounts', 'rg-sample-shared', 'Sample Shared', 'Standard_LRS', 'Available'),
    otherSample('ag-sample-oncall', 'microsoft.insights/actiongroups', 'rg-sample', 'Sample Production', null, null),
  ],
  [PERSONAL]: [],
};

function placeOther(tenant, r) {
  const sub = tenant.subscriptions.find((s) => s.name === r.subscriptionName) ?? tenant.subscriptions[0];
  const { resourceType, subscriptionName, ...card } = r;
  return { ...card, subscriptionId: sub.id, resourceType };
}

/**
 * The sample account checked against your watch list and limits, as the app does:
 * `watch` { only, rules }, `limits` { defaults, resources }.
 */
export function sampleSnapshot(tenantId, { watch = { only: false, rules: [] }, limits = null } = {}) {
  const tenant = SAMPLE_TENANTS.find((t) => t.id === tenantId) ?? SAMPLE_TENANTS[0];
  const rules = watch.rules ?? [];
  const known = (SAMPLE[tenant.id] ?? []).map((r) => placeSample(tenant, r)).filter((r) => r.kind === 'appRegistration' || !watch.only || rules.some((rule) => ruleMatches(rule, r)));
  const other = (SAMPLE_OTHER[tenant.id] ?? [])
    .map((r) => placeOther(tenant, r))
    .filter((r) => rules.some((rule) => ruleMatches(rule, r) && !(rule.kind === 'group' && QUIET_TYPES.has(r.resourceType))))
    .map(({ resourceType, ...r }) => r);
  const resources = [...known.filter((r) => r.kind !== 'appRegistration'), ...other, ...known.filter((r) => r.kind === 'appRegistration')];
  return {
    tenantId: tenant.id,
    checkedAt: new Date().toISOString(),
    subscriptionCount: tenant.subscriptions.length,
    resources: resources.map((r) => scored(r, limits)),
    logSources: tenant.id === WORK ? LOG_SOURCES : [],
    notes: [],
  };
}

/** What a search finds in the sample account, shaped as azure_find's answer. */
export function sampleFind(tenantId, text) {
  const tenant = SAMPLE_TENANTS.find((t) => t.id === tenantId) ?? SAMPLE_TENANTS[0];
  const q = text.trim().toLowerCase();
  const subName = (id) => tenant.subscriptions.find((s) => s.id === id)?.name ?? id;
  const all = [
    ...(SAMPLE[tenant.id] ?? []).filter((r) => r.kind !== 'appRegistration').map((r) => placeSample(tenant, r)),
    ...(SAMPLE_OTHER[tenant.id] ?? []).map((r) => placeOther(tenant, r)),
  ].map((r) => ({ ...r, type: typeOf(r) }));
  const namedTypes = new Set(Object.entries(SAMPLE_TYPE_NAMES).filter(([, label]) => label.toLowerCase().includes(q)).map(([t]) => t));
  const hit = (r) => r.name.toLowerCase().includes(q) || r.resourceGroup.toLowerCase().includes(q) || r.type.includes(q) || namedTypes.has(r.type);
  const resources = all.filter(hit).sort((a, b) => a.name.localeCompare(b.name)).map((r) => ({
    id: r.id,
    name: r.name,
    resourceType: r.type,
    typeLabel: typeLabel(r.type),
    resourceGroup: r.resourceGroup,
    subscriptionId: r.subscriptionId,
    subscriptionName: subName(r.subscriptionId),
    supported: SUPPORTED_TYPES.has(r.type),
  }));
  const groups = [...new Map(all.filter((r) => r.resourceGroup.toLowerCase().includes(q)).map((r) => [`${r.subscriptionId}/${r.resourceGroup}`, { subscriptionId: r.subscriptionId, subscriptionName: subName(r.subscriptionId), name: r.resourceGroup }])).values()]
    .sort((a, b) => a.name.localeCompare(b.name));
  const counts = new Map();
  for (const r of all.filter((x) => x.type.includes(q) || namedTypes.has(x.type))) {
    const key = `${r.type}|${r.subscriptionId}`;
    counts.set(key, { resourceType: r.type, label: typeLabel(r.type), subscriptionId: r.subscriptionId, subscriptionName: subName(r.subscriptionId), count: (counts.get(key)?.count ?? 0) + 1, supported: SUPPORTED_TYPES.has(r.type) });
  }
  return { groups, types: [...counts.values()].sort((a, b) => b.count - a.count), resources };
}

// ---------- Local tab: made-up servers (the real list comes from ~/.ssh/hosts.conf) ----------

export const SAMPLE_SERVERS = [
  { alias: 'sample-shop', summary: 'Sample shop (WordPress)', group: 'Clients', hostName: '203.0.113.10', user: 'root', port: '', address: 'root@203.0.113.10' },
  { alias: 'sample-legacy', summary: 'Sample legacy site', group: 'Clients', hostName: '203.0.113.11', user: 'root', port: '', address: 'root@203.0.113.11' },
  { alias: 'sample-api', summary: 'Sample Node API', group: 'Clients', hostName: '203.0.113.12', user: 'deploy', port: '2222', address: 'deploy@203.0.113.12:2222' },
  { alias: 'sample-blog', summary: 'Sample blog', group: 'Personal', hostName: '203.0.113.13', user: 'root', port: '', address: 'root@203.0.113.13' },
  { alias: 'sample-old', summary: 'Sample retired box', group: 'Personal', hostName: '203.0.113.14', user: 'root', port: '', address: 'root@203.0.113.14' },
];

const fs = (mount, sizeGb, percent) => {
  const sizeKb = sizeGb * 1048576;
  const usedKb = Math.round((sizeKb * percent) / 100);
  return { mount, fsType: 'ext4', sizeKb, usedKb, availableKb: sizeKb - usedKb, percent, inodePercent: 10 };
};
const mem = (totalGb, percent, swapGb = 0, swapPercent = 0) => ({
  totalKb: totalGb * 1048576,
  availableKb: Math.round(totalGb * 1048576 * (1 - percent / 100)),
  swapTotalKb: swapGb * 1048576,
  swapFreeKb: Math.round(swapGb * 1048576 * (1 - swapPercent / 100)),
  percent,
  swapPercent,
});
const warn = (kind, title, detail) => ({ kind, level: 'warning', title, detail });

function server(fields) {
  const disks = fields.filesystems ?? [fs('/', 50, 38)];
  return {
    level: 'ok',
    error: null,
    checkedAt: new Date(Date.now() - 2 * 60 * 1000).toISOString(),
    statusText: 'All good',
    issues: [],
    os: 'Ubuntu 24.04.3 LTS',
    osVersion: '24.04',
    kernel: '6.8.0-88-generic',
    uptimeSeconds: 864000,
    load: '0.08 0.11 0.09',
    reboot: false,
    updates: 0,
    securityUpdates: 0,
    pending: [],
    filesystems: disks,
    shownFilesystems: disks,
    memory: mem(2, 41, 1, 3),
    php: [{ version: '8.3.6', branch: '8.3', runner: 'php8.3-fpm.service', package: '8.3.6-0ubuntu0.24.04.5', needsRestart: false }],
    web: ['nginx'],
    websites: [],
    containers: [],
    pm2: [],
    failedUnits: [],
    runtimes: [{ name: 'Node.js', version: '22.11.0', path: '/usr/bin/node' }],
    wpcli: null,
    wordpress: [],
    canUpdateWordPress: false,
    wordpressLatest: '6.9',
    ...fields,
  };
}

const SAMPLE_HEALTH = {
  'sample-shop': server({
    level: 'warning',
    statusText: '2 security updates · Reboot needed',
    issues: [
      warn('securityUpdates', '2 security updates', 'openssl, curl'),
      warn('wordpressCore', 'WordPress update for sample-shop', 'sample-shop 6.8.1 → 6.9'),
      warn('wpcliOutdated', 'WP-CLI 2.10.0 is out of date', 'Latest is 2.12.0. Old versions can crash when updating WordPress.'),
      warn('reboot', 'Reboot needed', 'Earlier updates (often the kernel) only take effect after a restart'),
    ],
    reboot: true,
    updates: 5,
    securityUpdates: 2,
    pending: [
      { name: 'curl', newVersion: '8.5.0-2ubuntu10.7', oldVersion: '8.5.0-2ubuntu10.6', security: true },
      { name: 'openssl', newVersion: '3.0.13-0ubuntu3.6', oldVersion: '3.0.13-0ubuntu3.5', security: true },
      { name: 'vim', newVersion: '2:9.1.0016-1ubuntu7.9', oldVersion: '2:9.1.0016-1ubuntu7.8', security: false },
    ],
    websites: [
      { domain: 'shop.example', ssl: true, check: { domain: 'shop.example', outcome: 'up', summary: '200 · 184 ms' }, certificate: 'shop.example', certDaysLeft: 61, wordpress: '6.8.1' },
      { domain: 'www.shop.example', ssl: true, check: { domain: 'www.shop.example', outcome: 'up', summary: '200 · 201 ms' }, certificate: 'shop.example', certDaysLeft: 61, wordpress: '6.8.1' },
    ],
    wpcli: { version: '2.10.0', path: '/usr/local/bin/wp', fromPackage: false },
    wpcliLatest: '2.12.0',
    wpcliOutdated: true,
    wordpress: [
      {
        name: 'sample-shop',
        path: '/var/www/sample-shop/public',
        version: '6.8.1',
        cliState: 1,
        plugins: [
          { name: 'akismet', current: '5.3', available: '5.4' },
          { name: 'woocommerce', current: '9.4.1', available: '9.5.0' },
          { name: 'sample-pro-forms', current: '3.2.0', available: '3.3.1' },
        ],
        themes: [{ name: 'storefront', current: '4.6.0', available: '4.6.1' }],
      },
      { name: 'sample-shop-staging', path: '/var/www/staging/public', version: '6.9', cliState: 2, plugins: [], themes: [] },
    ],
    canUpdateWordPress: true,
  }),
  'sample-legacy': server({
    level: 'warning',
    statusText: 'Disk 92% full · PHP 7.4 unsupported',
    issues: [
      warn('disk', 'Disk 92% full', '3.9 GB free of 50.0 GB. Full disks stop databases and uploads'),
      warn('unsupportedPhp', 'PHP 7.4 unsupported', 'Upstream security fixes ended 28 Nov 2022. Plan a move to PHP 8.3 or newer.'),
    ],
    filesystems: [fs('/', 50, 92)],
    shownFilesystems: [fs('/', 50, 92)],
    php: [{ version: '7.4.33', branch: '7.4', runner: 'php7.4-fpm.service', package: '7.4.33-1', needsRestart: false }],
    os: 'Ubuntu 22.04.5 LTS',
  }),
  'sample-api': server({
    statusText: 'PHP 8.3 · up 10d 0h',
    php: [],
    web: ['nginx'],
    pm2: [{ name: 'sample-api', status: 'online', restarts: 2, user: 'deploy', nodeVersion: '22.11.0', problem: null }],
    containers: [{ name: 'redis', state: 'running', exitCode: 0, health: 'healthy', restartPolicy: 'always', image: 'redis:7', problem: null }],
  }),
  'sample-blog': server({
    level: 'warning',
    statusText: 'PHP 8.3 needs a restart',
    issues: [warn('phpRestart', 'PHP 8.3 needs a restart', 'It was updated, but the running pool still uses the old version')],
    php: [{ version: '8.3.6', branch: '8.3', runner: 'php8.3-fpm.service', package: '8.3.6-0ubuntu0.24.04.5', needsRestart: true }],
    wpcli: { version: '2.12.0', path: '/usr/local/bin/wp', fromPackage: false },
    wpcliLatest: '2.12.0',
    wordpress: [{ name: 'sample-blog', path: '/var/www/blog', version: '6.9', cliState: 1, plugins: [], themes: [] }],
    canUpdateWordPress: true,
  }),
  'sample-old': { level: 'error', error: 'Unreachable (timed out)', statusText: 'Unreachable (timed out)', checkedAt: new Date().toISOString(), issues: [] },
};

export function sampleServerHealth(alias) {
  return SAMPLE_HEALTH[alias] ?? SAMPLE_HEALTH['sample-blog'];
}

export const SAMPLE_ACTION_LINES = {
  update: ['Hit:1 http://archive.ubuntu.com/ubuntu noble InRelease', 'Reading package lists...', 'The following packages will be upgraded:', '  curl openssl vim', '3 upgraded, 0 newly installed, 0 to remove.', 'Done. A reboot is needed to finish these updates.'],
  refresh: ['Hit:1 http://archive.ubuntu.com/ubuntu noble InRelease', 'Reading package lists...', '', '5 updates available (2 security).'],
  restartPhp: ['Checking php8.3-fpm.service config…', 'configuration file test is successful', 'Restarting php8.3-fpm.service…', '  php8.3-fpm.service is running.'],
  reboot: ['Rebooting sample now.', 'Still waiting (32s)…', 'Back online after 48 seconds.'],
  updateWordPress: ['Backing up sample-shop to ~/wp-backups…', 'Updating WordPress 6.8.1 → 6.9…', 'Updating plugins: akismet, woocommerce', 'sample-pro-forms: the update needs a licence', 'Loading https://shop.example/ … 200', 'WordPress: 1 site updated', 'Needs a licence: sample-pro-forms (sample-shop)'],
  updateWpCli: ['Downloading WP-CLI 2.12.0…', 'SHA-512 checksum matches', 'WP-CLI 2.12.0 installed'],
};

/** What each made-up command reports when it's done. */
export const SAMPLE_ACTION_RESULTS = {
  update: { detail: 'System update completed (3 packages)' },
  refresh: { detail: '5 updates available (2 security).' },
  restartPhp: { detail: 'Every running PHP pool came back up.' },
  reboot: { detail: 'Back online after 48 seconds.' },
  updateWordPress: { detail: 'WordPress: 1 site updated', licence: 'sample-pro-forms (sample-shop)' },
  updateWpCli: { detail: 'WP-CLI 2.12.0 installed' },
};

const TITLES = { update: 'Install Updates', refresh: 'Refresh Package Lists', restartPhp: 'Restart PHP-FPM', updateWordPress: 'Update WordPress', updateWpCli: 'Update WP-CLI', reboot: 'Restart Server' };
const hoursAgo = (n) => new Date(Date.now() - n * 3600 * 1000).toISOString();
const SAMPLE_ACTIVITY = {
  'sample-shop': [
    { at: hoursAgo(3), title: 'Install Updates', status: 'Install Updates finished', ok: true, file: 'sample.log' },
    { at: hoursAgo(30), title: 'Update WordPress', status: 'Update WordPress failed: a site stopped loading after the update; backups are in ~/wp-backups', ok: false, file: 'sample.log' },
    { at: hoursAgo(80), title: 'Restart Server', status: 'Restarted', ok: true, file: null },
  ],
  'sample-legacy': [{ at: hoursAgo(200), title: 'Refresh Package Lists', status: 'Refresh Package Lists finished', ok: true, file: 'sample.log' }],
};

/** Recent activity: this preview session's runs first, then made-up older ones. */
export function sampleActivity(alias, runs) {
  const fresh = runs.map((r) => ({
    at: r.at,
    title: TITLES[r.action],
    status: r.ok ? (r.action === 'reboot' ? 'Restarted' : `${TITLES[r.action]} finished`) : `${TITLES[r.action]} failed`,
    ok: r.ok,
    file: 'sample.log',
  }));
  return [...fresh, ...(SAMPLE_ACTIVITY[alias] ?? [])].slice(0, 6);
}

// Made-up log entries: [type, severity, message, operation, app].
const LOG_TEMPLATES = [
  ['request', 1, 'GET /api/fees/estimate → 200 · 142 ms', 'GET /api/fees/estimate', 'tuition-api'],
  ['dependency', 1, 'SQL sqlmi-sample-prod · sample_db → 0', 'GET /api/fees/estimate', 'tuition-api'],
  ['trace', 1, 'Sample trace: fee schedule cache refreshed', 'GET /api/fees/estimate', 'tuition-api'],
  ['request', 3, 'POST /api/payments → 503 · 30012 ms', 'POST /api/payments', 'payment-api'],
  ['dependency', 3, 'HTTP sample-gateway.example · POST /charge → 504', 'POST /api/payments', 'payment-api'],
  ['exception', 3, 'System.TimeoutException: The sample gateway didn’t answer within 30 s.\n   at Sample.Payments.Gateway.ChargeAsync()\n   at Sample.Payments.Api.PaymentsController.Post()', 'POST /api/payments', 'payment-api'],
  ['trace', 2, 'Sample warning: retrying the gateway call (attempt 2 of 3)', 'GET /health', 'student-sample-hub'],
  ['request', 1, 'GET /health → 200 · 4 ms', 'GET /health', 'student-sample-hub'],
  ['trace', 0, 'Sample verbose: request pipeline started', 'GET /health', 'student-sample-hub'],
  // Logged through Serilog's sink: no role name, so the app name comes from customDimensions.Application.
  ['trace', 1, 'Sample worker heartbeat sent', '', 'SampleQueue (Production)'],
];

export function sampleLogs(sourceId, query) {
  if (sourceId !== APPI) return { rows: [], truncated: false };
  const now = Date.now();
  const text = (query.text ?? '').toLowerCase();
  const rows = Array.from({ length: 90 }, (_, i) => {
    const [kind, severity, message, operation, role] = LOG_TEMPLATES[i % LOG_TEMPLATES.length];
    return {
      time: new Date(now - i * 95 * 1000).toISOString(),
      kind,
      severity,
      level: severity >= 3 ? 'error' : severity === 2 ? 'warning' : severity === 1 ? 'ok' : 'unknown',
      message,
      operation,
      role,
      operationId: `sampleop${String(Math.floor(i / 3)).padStart(4, '0')}`,
    };
  }).filter((r) =>
    (!query.kinds?.length || query.kinds.includes(r.kind)) &&
    (!query.errorsOnly || r.severity >= 3) &&
    (!query.role || r.role.toLowerCase() === query.role.toLowerCase()) &&
    (!query.operationId || r.operationId === query.operationId) &&
    (!text || r.message.toLowerCase().includes(text) || r.operation.toLowerCase().includes(text)) &&
    (query.range !== '1h' || now - new Date(r.time).getTime() <= 3600 * 1000));
  return { rows, truncated: false };
}

// The KQL editor in the preview. The word "oops" stands in for a syntax error (with its line
// and column), "nosuch" for a name Azure can't resolve, "summarize" for an aggregate, and
// "take N" sets how many rows come back (more than 500 shows the cut-off).
export function sampleKql(sourceId, query) {
  const none = { columns: [], rows: [], total: 0, truncated: false, problem: null };
  const lines = query.split('\n');
  const line = lines.findIndex((l) => /\boops\b/.test(l));
  if (line >= 0) {
    const column = lines[line].search(/\boops\b/) + 1;
    return { ...none, problem: { message: `Query could not be parsed at 'oops' on line [${line + 1},${column}]`, line: line + 1, column } };
  }
  const missing = /\b(nosuch\w*)/.exec(query);
  if (missing) return { ...none, problem: { message: `'where' operator: Failed to resolve column or scalar expression named '${missing[1]}'`, line: null, column: null } };
  if (sourceId !== APPI) return none;
  if (/\bsummarize\b/.test(query)) {
    const apps = [...new Set(LOG_TEMPLATES.map((t) => t[4]))];
    return {
      columns: [{ name: 'app', type: 'string' }, { name: 'count_', type: 'long' }, { name: 'failed', type: 'long' }],
      rows: apps.map((a, i) => [a, String(1200 - i * 310), String(i === 0 ? 14 : 0)]),
      total: apps.length,
      truncated: false,
      problem: null,
    };
  }
  const total = Math.min(Number(/\btake\s+(\d+)/.exec(query)?.[1] ?? 100), 5000);
  const now = Date.now();
  const rows = Array.from({ length: Math.min(total, 500) }, (_, i) => {
    const [kind, severity, message, operation, app] = LOG_TEMPLATES[i % LOG_TEMPLATES.length];
    const request = kind === 'request' || kind === 'dependency';
    return [
      new Date(now - i * 95 * 1000).toISOString().replace('Z', '1234Z'),
      kind,
      app,
      operation || null,
      message.split('\n')[0],
      request ? null : String(severity),
      request ? (severity >= 3 ? 'False' : 'True') : null,
      request ? (severity >= 3 ? '503' : '200') : null,
      request ? String(severity >= 3 ? 30012.4 : 142.7) : null,
      operation ? `sampleop${String(Math.floor(i / 3)).padStart(4, '0')}` : null,
      JSON.stringify(app.includes('(') ? { Application: app, SourceContext: 'Sample.Worker.Heartbeat' } : { Region: 'canadacentral' }),
    ];
  });
  return {
    columns: [
      { name: 'timestamp', type: 'datetime' }, { name: 'itemType', type: 'string' }, { name: 'app', type: 'string' },
      { name: 'operation_Name', type: 'string' }, { name: 'message', type: 'string' }, { name: 'severityLevel', type: 'int' },
      { name: 'success', type: 'string' }, { name: 'resultCode', type: 'string' }, { name: 'duration', type: 'real' },
      { name: 'operation_Id', type: 'string' }, { name: 'customDimensions', type: 'dynamic' },
    ],
    rows,
    total,
    truncated: total > 500,
    problem: null,
  };
}

/** The same text src-tauri/src/azure/logs.rs `starter` builds, for the preview. */
export function sampleKqlStarter(q) {
  const lit = (v) => `"${v.replace(/\\/g, '\\\\').replace(/"/g, '\\"')}"`;
  const names = { request: 'requests', exception: 'exceptions', trace: 'traces', dependency: 'dependencies' };
  const tables = q.kinds?.length ? q.kinds.map((k) => names[k]) : Object.values(names);
  const out = [tables.length === 1 ? tables[0] : `union ${tables.join(', ')}`,
    '| extend app = iff(isnotempty(cloud_RoleName), cloud_RoleName, tostring(customDimensions.Application))'];
  if (q.role) out.push(`| where app =~ ${lit(q.role)}`);
  if (q.operationId) out.push(`| where operation_Id == ${lit(q.operationId)}`);
  if (q.errorsOnly) out.push('| where success == false or severityLevel >= 3 or (itemType == "exception" and isnull(severityLevel))');
  if (q.text) {
    const t = lit(q.text);
    out.push(`| where message contains ${t} or outerMessage contains ${t} or name contains ${t} or operation_Name contains ${t}`);
  }
  out.push('| project timestamp, itemType, app, operation_Name, message = coalesce(message, outerMessage, name), severityLevel, success, resultCode, duration, operation_Id, customDimensions',
    '| order by timestamp desc', '| take 100');
  return out.join('\n');
}

// A made-up failing request for the flow view, shaped like src-tauri/src/azure/flow.rs output.
function flowItem(start, offsetMs, fields) {
  const severity = fields.severity ?? 1;
  return {
    time: new Date(start + offsetMs).toISOString(),
    offsetMs,
    itemType: 'trace',
    severity,
    level: severity >= 3 ? 'error' : severity === 2 ? 'warning' : severity === 1 ? 'ok' : 'unknown',
    name: '',
    detail: '',
    resultCode: '',
    success: null,
    durationMs: null,
    id: '',
    parentId: 'span-req',
    depth: 1,
    role: 'payment-api',
    instance: 'pay-sample-1',
    operation: 'POST /api/payments',
    depType: '',
    target: '',
    props: [],
    exception: [],
    ...fields,
  };
}

export function sampleFlow(id) {
  if (id.toLowerCase().includes('none')) return { flows: [], searched: 1, failed: 1 };
  const start = Date.now() - 4 * 86400 * 1000;
  const frames = [
    ['Sample.Payments.Gateway.ChargeAsync', 'Gateway.cs', 88],
    ['Sample.Payments.Gateway.SendWithRetryAsync', 'Gateway.cs', 141],
    ['Sample.Payments.Services.PaymentService.CaptureAsync', 'PaymentService.cs', 57],
    ['Sample.Payments.Api.PaymentsController.Post', 'PaymentsController.cs', 34],
    ['Microsoft.AspNetCore.Mvc.Infrastructure.ActionMethodExecutor.Execute', '', 0],
    ['Microsoft.AspNetCore.Mvc.Infrastructure.ControllerActionInvoker.InvokeActionMethodAsync', '', 0],
    ['Microsoft.AspNetCore.Mvc.Infrastructure.ControllerActionInvoker.Next', '', 0],
    ['Microsoft.AspNetCore.Mvc.Infrastructure.ResourceInvoker.InvokeFilterPipelineAsync', '', 0],
    ['Microsoft.AspNetCore.Routing.EndpointMiddleware.Invoke', '', 0],
    ['Microsoft.AspNetCore.Authorization.AuthorizationMiddleware.Invoke', '', 0],
    ['Microsoft.AspNetCore.Authentication.AuthenticationMiddleware.Invoke', '', 0],
    ['Microsoft.AspNetCore.Server.Kestrel.Core.Internal.Http.HttpProtocol.ProcessRequests', '', 0],
  ].map(([method, file, line]) => ({ method, file, line: line || null, assembly: file ? 'Sample.Payments' : 'Microsoft.AspNetCore' }));
  const failing = {
    operationId: 'sampleop0001',
    sourceName: 'appi-sample-prod',
    startedAt: new Date(start).toISOString(),
    durationMs: 30012,
    status: 'error',
    title: 'System.TimeoutException: The sample gateway didn’t answer within 30 s.',
    root: 0,
    apps: ['payment-api'],
    instances: ['pay-sample-1'],
    sdks: ['dotnetc:2.23.0-29'],
    appVersions: ['1.4.0'],
    truncated: false,
    items: [
      flowItem(start, 0, {
        itemType: 'request', severity: 3, name: 'POST /api/payments', detail: 'https://payment-api.example/api/payments',
        resultCode: '503', success: false, durationMs: 30012, id: 'span-req', parentId: 'sampleop0001', depth: 0,
        props: [{ key: 'Client', value: 'sample-web' }, { key: 'CorrelationId', value: id }],
      }),
      flowItem(start, 8, {
        itemType: 'dependency', name: 'SELECT fee_schedule', detail: 'SELECT * FROM sample.fee_schedule WHERE term = @term',
        resultCode: '0', success: true, durationMs: 14, id: 'span-sql', depType: 'SQL', target: 'sqlmi-sample-prod | sample_db',
      }),
      flowItem(start, 25, { name: 'Charging the card through the sample gateway', props: [{ key: 'Attempt', value: '1' }, { key: 'CorrelationId', value: id }] }),
      flowItem(start, 120, {
        itemType: 'dependency', severity: 3, name: 'POST /charge', detail: 'https://sample-gateway.example/charge',
        resultCode: '504', success: false, durationMs: 29880, id: 'span-http', depType: 'HTTP', target: 'sample-gateway.example',
      }),
      flowItem(start, 15100, { severity: 2, name: 'Retrying the gateway call (attempt 2 of 3)', parentId: 'span-http', depth: 2 }),
      flowItem(start, 30005, {
        itemType: 'exception', severity: 3, name: 'The sample gateway didn’t answer within 30 s.', detail: 'System.TimeoutException',
        exception: [{ typeName: 'System.TimeoutException', message: 'The sample gateway didn’t answer within 30 s.', frames, rawStack: null }],
      }),
      flowItem(start, 30010, { severity: 3, name: 'Payment failed; returning 503 with the correlation ID to the caller' }),
      flowItem(start, 30011, { itemType: 'event', name: 'PaymentFailed', props: [{ key: 'Reason', value: 'GatewayTimeout' }] }),
    ],
  };
  const earlier = start - 3600 * 1000;
  const succeeded = {
    operationId: 'sampleop0000',
    sourceName: 'appi-sample-prod',
    startedAt: new Date(earlier).toISOString(),
    durationMs: 48,
    status: 'ok',
    title: 'GET /api/payments/status',
    root: 0,
    apps: ['payment-api'],
    instances: ['pay-sample-1'],
    sdks: ['dotnetc:2.23.0-29'],
    appVersions: ['1.4.0'],
    truncated: false,
    items: [
      flowItem(earlier, 0, { itemType: 'request', name: 'GET /api/payments/status', detail: 'https://payment-api.example/api/payments/status', resultCode: '200', success: true, durationMs: 48, id: 'r0', parentId: 'sampleop0000', depth: 0, operation: 'GET /api/payments/status' }),
      flowItem(earlier, 6, { itemType: 'dependency', name: 'SELECT status', resultCode: '0', success: true, durationMs: 9, id: 'd0', parentId: 'r0', depType: 'SQL', target: 'sqlmi-sample-prod | sample_db', operation: 'GET /api/payments/status' }),
    ],
  };
  return { flows: [failing, succeeded], searched: 2, failed: 1 };
}

// ---------- App identity and permissions (made up) ----------

const GRAPH_API = 'Microsoft Graph';
const SAMPLE_B2C = { directory: 'samplecampus.onmicrosoft.com', directoryId: '5a5a5a5a-1b1b-4c4c-8d8d-9e9e9e9e9e9e' };
const B2C_APP = (n) => `b2b2b2b2-0000-4000-8000-00000000000${n}`;
const SAMPLE_TUITION_API = {
  ...SAMPLE_B2C,
  name: 'Sample Tuition API',
  appId: B2C_APP(1),
  matchedBy: 'Its name matches the app’s',
  grantsKnown: true,
  offers: [
    {
      permission: 'tuition.read', kind: 'Delegated', label: 'Read the signed-in student’s tuition', enabled: true,
      grantedTo: [{ name: 'Sample Student Portal', appId: B2C_APP(2) }, { name: 'Sample Mobile App', appId: B2C_APP(3) }],
      askedBy: [], users: 0, groups: 0,
    },
    {
      permission: 'tuition.readall', kind: 'Application', label: 'Read all tuition records', enabled: true,
      grantedTo: [{ name: 'Sample Reporting Job', appId: B2C_APP(4) }],
      askedBy: [{ name: 'Sample Partner Sync', appId: B2C_APP(5) }], users: 0, groups: 0,
    },
    {
      permission: 'tuition.write', kind: 'Application', label: 'Update tuition records', enabled: true,
      grantedTo: [], askedBy: [], users: 0, groups: 1,
    },
  ],
  asksFor: [
    { api: 'Sample DocStore', permission: 'read.all', kind: 'Application', label: 'Read All', granted: true, identity: null },
    { api: 'Sample Tuition API', permission: 'tuition.read', kind: 'Delegated', label: 'Read the signed-in student’s tuition', granted: true, identity: null },
    { api: GRAPH_API, permission: 'User.Read.All', kind: 'Application', label: 'Read all users’ full profiles', granted: true, identity: null },
    { api: GRAPH_API, permission: 'openid', kind: 'Delegated', label: 'Sign users in', granted: true, identity: null },
    { api: GRAPH_API, permission: 'offline_access', kind: 'Delegated', label: 'Maintain access to data you have given it access to', granted: true, identity: null },
    { api: 'Sample Queue', permission: 'write.all', kind: 'Application', label: 'Write All', granted: false, identity: null },
  ],
};
const SAMPLE_B2C_CHOICES = [
  { ...SAMPLE_B2C, appId: B2C_APP(6), name: 'Sample Payments API' },
  { ...SAMPLE_B2C, appId: B2C_APP(1), name: 'Sample Tuition API' },
];
const NO_B2C = { directoryApps: [], directoryChoices: SAMPLE_B2C_CHOICES, directories: 1, directoriesRead: 1, directoryNotes: [] };
const SAMPLE_IDENTITY = {
  'payment-api': {
    signIn: { enabled: true, providers: ['Microsoft Entra ID'], unauthenticated: 'Sent to sign in', clientId: '0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0', appName: 'Sample Payments (sign-in)' },
    identities: [{ kind: 'System-assigned', name: 'System-assigned', principalId: '11111111-2222-3333-4444-555555555555', clientId: null }],
    azureRoles: [
      { role: 'Key Vault Secrets User', scope: 'Key Vault kv-sample-prod', identity: 'System-assigned' },
      { role: 'Storage Blob Data Reader', scope: 'Storage account stsampledata', identity: 'System-assigned' },
    ],
    apiPermissions: [{ api: GRAPH_API, permission: 'User.Read.All', kind: 'Application', label: 'Read all users’ full profiles', granted: true, identity: 'System-assigned' }],
    clientPermissions: [
      { api: GRAPH_API, permission: 'User.Read', kind: 'Delegated', label: 'Sign in and read user profile', granted: true, identity: null },
      { api: GRAPH_API, permission: 'GroupMember.Read.All', kind: 'Delegated', label: 'Read group memberships', granted: false, identity: null },
      { api: 'Sample Payments API', permission: 'payments.write', kind: 'Delegated', label: 'Make payments', granted: true, identity: null },
    ],
    ...NO_B2C,
    notes: [],
  },
  'tuition-api': {
    signIn: { enabled: false, providers: [], unauthenticated: null, clientId: null, appName: null },
    identities: [
      { kind: 'System-assigned', name: 'System-assigned', principalId: '22222222-3333-4444-5555-666666666666', clientId: null },
      { kind: 'User-assigned', name: 'id-sample-shared', principalId: '33333333-4444-5555-6666-777777777777', clientId: '44444444-5555-6666-7777-888888888888' },
    ],
    azureRoles: [
      { role: 'Key Vault Secrets User', scope: 'Key Vault kv-sample-prod', identity: 'System-assigned' },
      { role: 'Reader', scope: 'Resource group rg-sample', identity: 'id-sample-shared' },
    ],
    apiPermissions: [],
    clientPermissions: [],
    ...NO_B2C,
    directoryApps: [SAMPLE_TUITION_API],
    notes: [],
  },
};

export function sampleIdentity(siteId, chosen = null) {
  const name = siteId.split('/').pop();
  const unread = name === 'legacy-sample-api';
  const found = SAMPLE_IDENTITY[name] ?? {
    signIn: { enabled: unread ? null : false, providers: [], unauthenticated: null, clientId: null, appName: null },
    identities: [],
    azureRoles: [],
    apiPermissions: [],
    clientPermissions: [],
    ...NO_B2C,
    ...(unread ? {
      directories: 2,
      directoryNotes: ['Not signed in to othersample.onmicrosoft.com. To read one, run “az login --tenant othersample.onmicrosoft.com --allow-no-subscriptions”, then Refresh.'],
    } : {}),
    // The second account's site: no B2C directory found at all.
    ...(name === 'sample-site' ? { directories: 0, directoriesRead: 0, directoryChoices: [] } : {}),
    notes: unread ? ['Your account can’t read the app’s sign-in settings.'] : [],
  };
  // A registration chosen by hand replaces the name guesses.
  const pick = chosen && SAMPLE_B2C_CHOICES.find((c) => c.directoryId === chosen.directoryId && c.appId === chosen.appId);
  if (!pick) return found;
  const base = pick.appId === SAMPLE_TUITION_API.appId ? SAMPLE_TUITION_API : { ...SAMPLE_TUITION_API, name: pick.name, offers: SAMPLE_TUITION_API.offers.slice(0, 1).map((o) => ({ ...o, permission: 'payments.read', label: 'Read payments' })) };
  return { ...found, directoryApps: [{ ...base, appId: pick.appId, name: pick.name, matchedBy: 'You chose it' }] };
}

// ---------- App settings, by name (the Rust side never sends values) ----------

const plain = (name, sticky = false) => ({ name, kind: 'plain', sticky });
const vaultRef = (name, store, key, sticky = false) => ({ name, kind: 'keyVault', store, key, sticky });
const configRef = (name, store, key) => ({ name, kind: 'appConfig', store, key, sticky: false });
const conn = (setting, dbType) => ({ ...setting, dbType });

const TUITION_SETTINGS = [
  plain('APPLICATIONINSIGHTS_CONNECTION_STRING'),
  plain('ASPNETCORE_ENVIRONMENT', true),
  plain('AzureAd__ClientId'),
  vaultRef('AzureAd__ClientSecret', 'kv-sample-prod', 'tuition-api-client-secret'),
  configRef('FeatureManagement__Checkout', 'appcs-sample', 'Checkout:Enabled'),
  vaultRef('Payments__WebhookSecret', 'kv-sample-prod', 'sample-payments-webhook'),
  plain('SLOT_NAME', true),
  plain('Storage__AccountName'),
  plain('WEBSITE_RUN_FROM_PACKAGE'),
  plain('WEBSITE_TIME_ZONE'),
];
const TUITION_STRINGS = [conn(plain('Redis'), 'RedisCache'), conn(vaultRef('TuitionDb', 'kv-sample-prod', 'tuition-db'), 'SQLAzure')];

const SAMPLE_APP_SETTINGS = {
  'tuition-api': {
    production: { settings: TUITION_SETTINGS, connectionStrings: TUITION_STRINGS },
    dev: {
      settings: [
        ...TUITION_SETTINGS.filter((s) => s.name !== 'Payments__WebhookSecret' && s.name !== 'AzureAd__ClientSecret'),
        vaultRef('AzureAd__ClientSecret', 'kv-sample-dev', 'tuition-api-client-secret'),
        plain('Logging__LogLevel__Default'),
      ],
      connectionStrings: [conn(plain('Redis'), 'RedisCache'), conn(plain('TuitionDb'), 'SQLAzure')],
    },
    staging: {
      settings: TUITION_SETTINGS
        .filter((s) => s.name !== 'FeatureManagement__Checkout')
        .map((s) => (s.name === 'Payments__WebhookSecret' ? plain(s.name) : s)),
      connectionStrings: TUITION_STRINGS,
    },
  },
};

const byName = (a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase());

/**
 * One app's settings, as `app_settings` returns them. In the preview's address, ?settings=denied
 * makes one slot unreadable, and ?settings=forbidden makes the whole read refused.
 */
export function sampleAppSettings(siteId, targets = [], mode = null) {
  if (mode === 'forbidden') {
    throw { code: 'settingsForbidden', message: 'Your account can’t list this app’s settings. Website Contributor on the app or its resource group is enough. Reader isn’t, because Azure sends the values with the names.', correlationId: 'a1b2c3d4' };
  }
  const name = siteId.split('/').pop();
  const known = SAMPLE_APP_SETTINGS[name] ?? {};
  const fallback = { settings: [plain('APPLICATIONINSIGHTS_CONNECTION_STRING'), plain('WEBSITE_RUN_FROM_PACKAGE')], connectionStrings: [] };
  const slots = [{ id: siteId, slot: null }, ...targets.filter((t) => t.slot).map((t) => ({ id: t.id, slot: t.slot }))];
  return {
    stickyKnown: true,
    slots: slots.map(({ id, slot }) => {
      if (mode === 'denied' && slot === 'dev') {
        return { id, slot, settings: null, connectionStrings: null, note: 'Your account can’t list these settings. Website Contributor on the app or its resource group is enough.' };
      }
      const found = known[slot ?? 'production'] ?? fallback;
      return { id, slot, settings: [...found.settings].sort(byName), connectionStrings: [...found.connectionStrings].sort(byName), note: null };
    }),
  };
}
