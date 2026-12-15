//! What the window draws. Everything here is serialised to the page as camelCase JSON;
//! `ui/sample-data.js` holds the same shapes for the browser preview.

use serde::Serialize;

/// Same scale as Lamplighter for Mac: grey, green, orange, red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    #[default]
    Unknown,
    Ok,
    Warning,
    Error,
}

/// Declared in priority order: what users of the app notice first comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IssueKind {
    Down,
    CertExpiring,
    SecretExpiring,
    Degraded,
    Stopped,
    ErrorSpike,
    Storage,
    Memory,
    Cpu,
    UnsupportedRuntime,
    HttpsOff,
    FtpOn,
    OldTls,
    RemoteDebugging,
    EmptyPlan,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub kind: IssueKind,
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// What it's about, when a resource can have several issues of one kind (each expiring
    /// secret, say). With `kind`, it names the issue from one check to the next, however the
    /// title's wording changes ("expires in 5 days", then "in 4 days").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

impl Issue {
    pub fn about(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceKind {
    AppService,
    FunctionApp,
    AppServicePlan,
    SqlManagedInstance,
    LogicApp,
    DataFactory,
    KeyVault,
    Certificate,
    AppRegistration,
    /// Anything else, added from your watch list: Resource Health only.
    Other,
}

impl ResourceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::AppService => "App Service",
            Self::FunctionApp => "Function App",
            Self::AppServicePlan => "App Service Plan",
            Self::SqlManagedInstance => "SQL Managed Instance",
            Self::LogicApp => "Logic App",
            Self::DataFactory => "Data Factory",
            Self::KeyVault => "Key Vault",
            Self::Certificate => "Certificate",
            Self::AppRegistration => "App Registration",
            Self::Other => "Other resource",
        }
    }
}

/// A number on a card: "5xx · 24 h  12".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    pub label: String,
    pub value: String,
    pub level: Level,
}

/// A usage ring: disk-style percentage with a caption such as "7.0 of 8 GB".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ring {
    pub label: String,
    pub percent: u8,
    pub level: Level,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub label: String,
    pub value: String,
}

/// One hour of traffic for the requests chart.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourPoint {
    pub requests: f64,
    pub errors: f64,
}

/// A button on a card or in the detail panel. Each one opens something; nothing here changes Azure yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Link {
    Site,
    LogStream,
    Metrics,
    Portal,
    /// A Key Vault's Secrets page in the portal.
    Secrets,
    /// An app registration's "Certificates & secrets" page.
    Credentials,
    /// The portal's "Diagnose and solve problems" for the resource.
    Diagnose,
}

/// A site or deployment slot that can be restarted, listed inside another card's detail:
/// an app's slots, or every app and slot on a plan.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: String,
    /// The site's Azure name; the page swaps in your own name for it if you've set one.
    pub site_id: String,
    pub site_name: String,
    /// None for the production site.
    pub slot: Option<String>,
    pub level: Level,
    pub status_text: String,
    pub address: Option<String>,
    pub actions: Vec<Action>,
}

/// Something Lamplighter can change in Azure. Only sites and slots have actions so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Restart,
    Stop,
    Start,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExpiryState {
    /// Expired in the last 30 days.
    Expired,
    /// Expires within 30 days.
    Soon,
    /// Expires in 31–90 days.
    Later,
    /// Expired more than 30 days ago: whatever used it has already moved on or broken.
    Stale,
    /// Expiring, but a newer one on the same app registration lasts past 30 days.
    Replaced,
}

/// One dated secret, certificate or key, by name only. Values are never read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Expiry {
    pub name: String,
    pub what: &'static str,
    pub date: String,
    pub relative: String,
    pub level: Level,
    pub state: ExpiryState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub kind: ResourceKind,
    /// "App Service", or for a resource from your watch list, its type in words ("Storage account").
    pub type_label: String,
    pub subtitle: String,
    /// Public host name, for App Services and Function Apps.
    pub address: Option<String>,
    pub subscription_id: String,
    pub resource_group: String,
    pub location: String,
    pub level: Level,
    pub status_text: String,
    pub issues: Vec<Issue>,
    pub passed: Vec<String>,
    pub stats: Vec<Stat>,
    pub rings: Vec<Ring>,
    pub facts: Vec<Fact>,
    pub hourly: Vec<HourPoint>,
    pub links: Vec<Link>,
    /// Changes the buttons can make (restart, stop, start).
    pub actions: Vec<Action>,
    /// Deployment slots (for an app), or apps and their slots (for a plan).
    pub targets: Vec<Target>,
    /// Dated items worth showing (expired, or expiring within 90 days), soonest first.
    pub expiries: Vec<Expiry>,
    /// What isn't listed, e.g. "12 more expire after 90 days · 5 have no expiry date".
    pub expiry_summary: Option<String>,
    /// Something Lamplighter couldn't read for this resource, in plain words.
    pub note: Option<String>,
    /// Where this app's logs are: the Application Insights resource its name shows up in, or the
    /// one Azure's tag links it to (see azure::logs::link_for_site).
    pub logs: Option<LogLink>,
    /// A Key Vault's secrets, keys and certificates (names and dates only), when the vault could be listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vault_items: Option<Vec<VaultItem>>,
}

/// One item in a Key Vault, from the *list* endpoints: never a value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItem {
    pub name: String,
    /// "secret", "key" or "certificate".
    pub kind: &'static str,
    /// Its address without a version, e.g. https://kv.vault.azure.net/secrets/api-key.
    pub uri: String,
    pub enabled: bool,
    /// "13 Dec 2026", when it has an expiry date.
    pub expires: Option<String>,
    /// Expired (error), within 30 days (warning), later (ok); none without a date.
    pub expiry_level: Option<Level>,
    pub updated: Option<String>,
    /// A secret's content type, e.g. "application/x-pkcs12" (metadata, not the value).
    pub content_type: Option<String>,
    /// "owner: platform-team", at most 20.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLink {
    pub source_id: String,
    /// The app's name as its telemetry reports it (see azure::logs::APP_NAME).
    pub role: String,
}

/// An Application Insights resource the person can see.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogSource {
    pub id: String,
    pub name: String,
    pub resource_group: String,
    pub subscription_id: String,
    /// App names in its telemetry over the last 7 days.
    pub roles: Vec<String>,
    /// False when Azure refused this account (or it couldn't be reached) on the role lookup.
    pub readable: bool,
    /// Why it isn't readable, in a few words: "no access", "private network only", "couldn’t be reached".
    pub note: Option<String>,
    /// Kept on the Rust side: searches look it up by `id`, so the page never supplies it.
    #[serde(skip)]
    pub app_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub tenant_id: String,
    pub checked_at: String,
    pub subscription_count: usize,
    pub resources: Vec<Resource>,
    pub log_sources: Vec<LogSource>,
    /// Parts of the check that couldn't run (a metric the account can't read, say).
    pub notes: Vec<String>,
}
