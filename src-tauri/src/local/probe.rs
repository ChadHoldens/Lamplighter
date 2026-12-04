//! Parses the health check's `key=value` output and works out what needs attention.
//! A port of Health.swift in Lamplighter for Mac: same keys, same thresholds, same wording.

use chrono::{DateTime, TimeZone, Utc};
use serde::Serialize;

use crate::model::Level;

/// The read-only check, unchanged from Lamplighter for Mac. Runs as `bash -s` over one SSH connection.
pub const SCRIPT: &str = include_str!("scripts/health.sh");

/// Declared in priority order: what visitors notice first comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    SiteDown,
    CertExpiring,
    Container,
    Pm2,
    Disk,
    Memory,
    FailedService,
    CertRenewal,
    LogrotateConfig,
    SecurityUpdates,
    PhpRestart,
    WordpressCore,
    WpcliOutdated,
    Reboot,
    UnsupportedPhp,
    UnsupportedOs,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub kind: Kind,
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// What it's about, when a server can have several issues of one kind (see model::Issue).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

fn issue(kind: Kind, title: impl Into<String>, detail: impl Into<String>) -> Issue {
    Issue { kind, level: Level::Warning, title: title.into(), detail: detail.into(), subject: None }
}

impl Issue {
    fn about(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub name: String,
    pub new_version: String,
    pub old_version: String,
    pub security: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Filesystem {
    pub mount: String,
    pub fs_type: String,
    pub size_kb: i64,
    pub used_kb: i64,
    pub available_kb: i64,
    pub percent: u8,
    pub inode_percent: Option<u8>,
}

impl Filesystem {
    fn is_boot(&self) -> bool {
        self.mount == "/boot" || self.mount.starts_with("/boot/")
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub total_kb: i64,
    pub available_kb: i64,
    pub swap_total_kb: i64,
    pub swap_free_kb: i64,
    pub percent: u8,
    pub swap_percent: u8,
}

impl Memory {
    fn parse(v: &str) -> Option<Self> {
        let f: Vec<i64> = v.split('|').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        if f.len() != 4 {
            return None;
        }
        let (total, available, swap_total, swap_free) = (f[0], f[1], f[2], f[3]);
        if total <= 0 {
            return None;
        }
        let used = (total - available).max(0);
        let swap_used = (swap_total - swap_free).max(0);
        Some(Self {
            total_kb: total,
            available_kb: available,
            swap_total_kb: swap_total,
            swap_free_kb: swap_free,
            percent: ((used as f64 / total as f64) * 100.0).round() as u8,
            swap_percent: if swap_total > 0 { ((swap_used as f64 / swap_total as f64) * 100.0).round() as u8 } else { 0 },
        })
    }
    fn has_swap(&self) -> bool {
        self.swap_total_kb > 0
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Php {
    pub version: String,
    pub branch: String,
    pub runner: String,
    pub package: String,
    pub needs_restart: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vhost {
    pub server: String,
    pub names: Vec<String>,
    pub root: String,
    pub ssl: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Certificate {
    pub path: String,
    pub expires: String,
    pub days_left: i64,
    pub in_use: bool,
    pub names: Vec<String>,
    pub label: String,
}

impl Certificate {
    fn covers(&self, domain: &str) -> bool {
        self.names.iter().any(|n| {
            n == domain || (n.starts_with("*.") && domain.ends_with(&n[1..]) && domain.split('.').count() == n.split('.').count())
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub name: String,
    pub state: String,
    pub exit_code: i64,
    pub health: String,
    pub restart_policy: String,
    pub image: String,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pm2App {
    pub name: String,
    pub status: String,
    pub restarts: i64,
    pub user: String,
    pub node_version: String,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    pub name: String,
    pub version: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WpUpdate {
    pub name: String,
    pub current: String,
    pub available: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordPress {
    pub name: String,
    pub path: String,
    pub version: String,
    /// 0 = WP-CLI not installed, 1 = read OK, 2 = WP-CLI couldn't read this site.
    pub cli_state: u8,
    pub plugins: Vec<WpUpdate>,
    pub themes: Vec<WpUpdate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WpCli {
    pub version: String,
    pub path: String,
    pub from_package: bool,
}

/// One website as seen from this computer: loaded like a visitor would.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCheck {
    pub domain: String,
    pub url: String,
    /// "up", "warning", "down", "noDns" or "skipped".
    pub outcome: String,
    pub status: Option<u16>,
    pub milliseconds: Option<u64>,
    pub summary: String,
    pub final_host: Option<String>,
}

impl SiteCheck {
    pub fn is_problem(&self) -> bool {
        self.outcome == "down" || self.outcome == "warning"
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Website {
    pub domain: String,
    pub ssl: bool,
    pub check: Option<SiteCheck>,
    pub certificate: Option<String>,
    pub cert_days_left: Option<i64>,
    pub wordpress: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub level: Level,
    pub error: Option<String>,
    pub checked_at: String,
    pub status_text: String,
    pub issues: Vec<Issue>,
    pub os: String,
    pub os_version: String,
    pub kernel: String,
    pub uptime_seconds: Option<i64>,
    pub load: String,
    pub reboot: bool,
    pub updates: i64,
    pub security_updates: i64,
    pub pending: Vec<Pending>,
    pub disk_percent: Option<u8>,
    pub filesystems: Vec<Filesystem>,
    /// Disks worth a ring: the root disk first, then data disks, and /boot only when it's filling up.
    pub shown_filesystems: Vec<Filesystem>,
    pub memory: Option<Memory>,
    pub oom_kills: i64,
    pub oom_victims: Vec<String>,
    pub php: Vec<Php>,
    pub web: Vec<String>,
    pub vhosts: Vec<Vhost>,
    pub certificates: Vec<Certificate>,
    pub certbot_renewal: Option<bool>,
    pub failed_units: Vec<String>,
    pub logrotate_errors: Vec<String>,
    pub logrotate_obsolete: Vec<String>,
    pub containers: Vec<Container>,
    pub pm2: Vec<Pm2App>,
    pub runtimes: Vec<Runtime>,
    pub wpcli: Option<WpCli>,
    pub wordpress: Vec<WordPress>,
    pub websites: Vec<Website>,
    /// The page reads "canUpdateWordPress"; serde's camelCase alone would send "canUpdateWordpress".
    #[serde(rename = "canUpdateWordPress")]
    pub can_update_wordpress: bool,
    pub wordpress_latest: Option<String>,
    /// The latest WP-CLI release, and whether this server's (non-package) copy is older.
    pub wpcli_latest: Option<String>,
    pub wpcli_outdated: bool,
}

/// Upstream PHP security support end dates (php.net's supported-versions policy).
fn php_end(branch: &str) -> Option<&'static str> {
    Some(match branch {
        "7.4" => "28 Nov 2022",
        "8.0" => "26 Nov 2023",
        "8.1" => "31 Dec 2025",
        "8.2" => "31 Dec 2026",
        "8.3" => "31 Dec 2027",
        "8.4" => "31 Dec 2028",
        "8.5" => "31 Dec 2029",
        _ => return None,
    })
}

/// "38.0 GB" from kB, in the 1024-based units df and free use.
pub fn kb(kb: i64) -> String {
    let gb = kb as f64 / 1_048_576.0;
    if gb >= 100.0 {
        format!("{gb:.0} GB")
    } else if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", kb as f64 / 1024.0)
    }
}

/// Numeric dotted compare, ignoring suffixes like "-RC1" (which sort before the release).
pub fn is_older(a: &str, b: &str) -> bool {
    let parts = |s: &str| -> (Vec<i64>, bool) {
        let pre = s.contains('-');
        let core = s.split('-').next().unwrap_or(s);
        (core.split('.').map(|p| p.parse().unwrap_or(0)).collect(), pre)
    };
    let ((pa, pre_a), (pb, pre_b)) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i).copied().unwrap_or(0), pb.get(i).copied().unwrap_or(0));
        if x != y {
            return x < y;
        }
    }
    pre_a && !pre_b
}

fn wp_updates(field: &str) -> Vec<WpUpdate> {
    field
        .split(';')
        .filter_map(|row| {
            let c: Vec<&str> = row.split(',').collect();
            (c.len() >= 3 && !c[0].is_empty()).then(|| WpUpdate { name: c[0].into(), current: c[1].into(), available: c[2].into() })
        })
        .collect()
}

fn site_name(path: &str) -> String {
    let mut parts = path.trim_end_matches('/').rsplit('/');
    let last = parts.next().unwrap_or(path);
    if last == "public" { parts.next().unwrap_or(last).to_string() } else { last.to_string() }
}

fn friendly_error(stderr: &str) -> String {
    let s = stderr;
    if s.contains("Host key verification failed") || s.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        return "Fingerprint not trusted yet".into();
    }
    // A setting another ssh has and this one doesn't, such as the Mac's UseKeychain on Windows.
    if s.contains("Bad configuration option") || s.contains("bad configuration options") {
        return "SSH config has an option this ssh doesn't know".into();
    }
    if s.contains("Bad owner or permissions") {
        return "SSH config file is open to other users".into();
    }
    // Windows' OpenSSH says "Bad permissions" as well as the warning both systems print.
    if s.contains("UNPROTECTED PRIVATE KEY FILE") || s.contains("Bad permissions") {
        return "Key file is open to other users".into();
    }
    if s.contains("Permission denied") {
        return "Login refused (key not accepted)".into();
    }
    if s.contains("timed out") {
        return "Unreachable (timed out)".into();
    }
    if s.contains("Connection refused") {
        return "SSH port closed".into();
    }
    if s.contains("Could not resolve hostname") {
        return "Unknown address".into();
    }
    if s.contains("No route to host") {
        return "Unreachable (no route)".into();
    }
    let last = s.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("").trim();
    if last.is_empty() { "Check failed".into() } else { last.chars().take(120).collect() }
}

fn offline(error: String) -> Health {
    Health { level: Level::Error, status_text: error.clone(), error: Some(error), checked_at: Utc::now().to_rfc3339(), ..Default::default() }
}

/// What a check says when ssh doesn't know a server's name from hosts.conf.
pub const NOT_IN_SSH_CONFIG: &str = "SSH config doesn't include hosts.conf";

/// ssh looked the alias itself up as an address, though hosts.conf gives it a HostName of its
/// own: ssh's settings don't include hosts.conf, so ~/.ssh/config needs `Include hosts.conf`.
/// (ssh lower-cases the name before saying so.)
pub fn not_in_ssh_config(stderr: &str, alias: &str, host_name: &str) -> bool {
    !host_name.is_empty()
        && !host_name.eq_ignore_ascii_case(alias)
        && stderr.to_ascii_lowercase().contains(&format!("could not resolve hostname {}:", alias.to_ascii_lowercase()))
}

/// `parse`, plus what only the server's own entry can tell: whether ssh knows its name at all.
pub fn parse_for(alias: &str, host_name: &str, stdout: &str, stderr: &str, timed_out: bool, now: DateTime<Utc>) -> Health {
    let h = parse(stdout, stderr, timed_out, now);
    if h.error.is_some() && !timed_out && not_in_ssh_config(stderr, alias, host_name) {
        return offline(NOT_IN_SSH_CONFIG.into());
    }
    h
}

/// The SSH result → health. `timed_out` and `stderr` explain a failure; otherwise stdout is parsed.
pub fn parse(stdout: &str, stderr: &str, timed_out: bool, now: DateTime<Utc>) -> Health {
    if timed_out {
        return offline("Unreachable (timed out)".into());
    }
    if !stdout.contains("done=1") {
        return offline(friendly_error(stderr));
    }
    let mut h = Health { checked_at: now.to_rfc3339(), ..Default::default() };
    let num = |v: &str| v.trim().parse::<i64>().ok();
    for line in stdout.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let f: Vec<&str> = value.split('|').collect();
        match key {
            "os" => h.os = value.into(),
            "osver" => h.os_version = value.into(),
            "kernel" => h.kernel = value.into(),
            "uptime" => h.uptime_seconds = num(value),
            "load" => h.load = value.into(),
            "reboot" => h.reboot = value == "yes",
            "updates" => h.updates = num(value).unwrap_or(0),
            "security" => h.security_updates = num(value).unwrap_or(0),
            "disk" => h.disk_percent = num(value).map(|v| v.clamp(0, 100) as u8),
            "fs" if f.len() >= 5 => {
                if let (Some(size), Some(used), Some(avail)) = (num(f[2]), num(f[3]), num(f[4])) {
                    if size > 0 {
                        let usable = used + avail;
                        let percent = if usable > 0 { ((used as f64 / usable as f64) * 100.0).ceil().min(100.0) as u8 } else { 0 };
                        h.filesystems.push(Filesystem { mount: f[0].into(), fs_type: f[1].into(), size_kb: size, used_kb: used, available_kb: avail, percent, inode_percent: None });
                    }
                }
            }
            "inodes" if f.len() >= 2 => {
                if let Some(fs) = h.filesystems.iter_mut().find(|fs| fs.mount == f[0]) {
                    fs.inode_percent = num(f[1]).map(|v| v.clamp(0, 100) as u8);
                }
            }
            "mem" => h.memory = Memory::parse(value),
            "oom" if f.len() >= 2 => {
                h.oom_kills = num(f[0]).unwrap_or(0);
                h.oom_victims = f[1].split(',').filter(|s| !s.is_empty()).map(String::from).collect();
            }
            "web" => h.web.push(value.into()),
            "pkg" if f.len() >= 4 => h.pending.push(Pending { name: f[0].into(), new_version: f[1].into(), old_version: f[2].into(), security: f[3] == "1" }),
            "php" if f.len() >= 4 && !f[0].is_empty() => h.php.push(Php {
                version: f[0].into(),
                branch: f[0].split('.').take(2).collect::<Vec<_>>().join("."),
                runner: f[1].into(),
                package: f[2].into(),
                needs_restart: f[3] == "stale",
            }),
            "vhost" if f.len() >= 4 => {
                let names: Vec<String> = f[1].split(' ').filter(|n| !n.is_empty() && *n != "_").map(String::from).collect();
                if let Some(v) = h.vhosts.iter_mut().find(|v| v.names == names && v.server == f[0]) {
                    v.ssl |= f[3] == "1"; // :80 and :443 blocks merge
                    if v.root.is_empty() {
                        v.root = f[2].into();
                    }
                } else if !names.is_empty() {
                    h.vhosts.push(Vhost { server: f[0].into(), names, root: f[2].into(), ssl: f[3] == "1" });
                }
            }
            "cert" if f.len() >= 4 => {
                if let Some(expires) = num(f[1]).and_then(|t| Utc.timestamp_opt(t, 0).single()) {
                    let names: Vec<String> = f[3].split(',').filter(|s| !s.is_empty()).map(String::from).collect();
                    let label = names.first().cloned().unwrap_or_else(|| f[0].rsplit('/').next().unwrap_or(f[0]).to_string());
                    h.certificates.push(Certificate {
                        path: f[0].into(),
                        expires: expires.to_rfc3339(),
                        days_left: ((expires - now).num_seconds() as f64 / 86_400.0).floor() as i64,
                        in_use: f[2] == "1",
                        names,
                        label,
                    });
                }
            }
            "certbot" => h.certbot_renewal = Some(value == "on"),
            "failed" => h.failed_units.push(value.into()),
            "logrotate" if !value.is_empty() => h.logrotate_errors.push(value.into()),
            "lrobsolete" if !value.is_empty() => h.logrotate_obsolete.push(value.into()),
            "ctr" if f.len() >= 6 => {
                let (state, exit_code, health) = (f[1].to_string(), num(f[2]).unwrap_or(0), f[3].to_string());
                let problem = match state.as_str() {
                    "restarting" => Some("restarting repeatedly".to_string()),
                    "dead" => Some("dead".into()),
                    "exited" if exit_code != 0 => Some(format!("exited with code {exit_code}")),
                    "running" if health == "unhealthy" => Some("unhealthy".into()),
                    _ => None,
                };
                h.containers.push(Container { name: f[0].into(), state, exit_code, health, restart_policy: f[4].into(), image: f[5].into(), problem });
            }
            "pm2" if f.len() >= 5 => {
                let (status, restarts) = (f[1].to_string(), num(f[2]).unwrap_or(0));
                let problem = match status.as_str() {
                    "errored" => Some("crashed".to_string()),
                    "online" | "stopped" | "launching" if restarts >= 25 => Some(format!("restarted {restarts} times")),
                    _ => None,
                };
                h.pm2.push(Pm2App { name: f[0].into(), status, restarts, user: f[3].into(), node_version: f[4].into(), problem });
            }
            "rt" if f.len() >= 3 && !f[1].is_empty() => h.runtimes.push(Runtime { name: f[0].into(), version: f[1].into(), path: f[2].into() }),
            "wpcli" if f.len() >= 3 && !f[0].is_empty() => h.wpcli = Some(WpCli { version: f[0].into(), path: f[1].into(), from_package: f[2] == "pkg" }),
            "wp" if f.len() >= 5 => h.wordpress.push(WordPress {
                name: site_name(f[0]),
                path: f[0].into(),
                version: f[1].into(),
                cli_state: num(f[2]).unwrap_or(0).clamp(0, 2) as u8,
                plugins: wp_updates(f[3]),
                themes: wp_updates(f[4]),
            }),
            _ => {}
        }
    }
    h.pending.sort_by(|a, b| (!a.security, &a.name).cmp(&(!b.security, &b.name)));
    h.can_update_wordpress = h.wordpress.iter().any(|w| w.cli_state == 1);
    let mut shown: Vec<Filesystem> = h
        .filesystems
        .iter()
        .filter(|fs| !fs.is_boot() || fs.percent >= 80 || fs.inode_percent.unwrap_or(0) >= 80)
        .cloned()
        .collect();
    shown.sort_by(|a, b| (a.mount != "/", &a.mount).cmp(&(b.mount != "/", &b.mount)));
    shown.truncate(3);
    h.shown_filesystems = shown;
    h.issues = issues(&h);
    finish(&mut h);
    h
}

/// Public names this server answers for: no wildcards, IPs or placeholders, at most 30.
pub fn domains(h: &Health) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for v in &h.vhosts {
        for n in &v.names {
            let d = n.to_lowercase();
            if !d.contains('.') || d.starts_with('*') || d.starts_with('~') || d == "localhost" || !d.chars().any(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            match out.iter_mut().find(|(x, _)| *x == d) {
                Some(e) => e.1 |= v.ssl,
                None => out.push((d, v.ssl)),
            }
        }
    }
    out.truncate(30);
    out
}

/// Adds the website list, front-page results and the latest WordPress and WP-CLI, then re-ranks.
pub fn apply_extras(h: &mut Health, checks: Vec<SiteCheck>, wordpress_latest: Option<String>, wpcli_latest: Option<String>) {
    let roots_for = |domain: &str| -> Vec<String> {
        h.vhosts
            .iter()
            .filter(|v| v.names.iter().any(|n| n.eq_ignore_ascii_case(domain)))
            .map(|v| v.root.trim_matches('/').to_string())
            .filter(|r| !r.is_empty())
            .collect()
    };
    let websites: Vec<Website> = domains(h)
        .into_iter()
        .map(|(domain, ssl)| {
            let cert = h.certificates.iter().filter(|c| c.in_use && c.covers(&domain)).max_by_key(|c| c.days_left);
            let roots = roots_for(&domain);
            let wordpress = h.wordpress.iter().find(|w| roots.iter().any(|r| *r == w.path.trim_matches('/'))).map(|w| w.version.clone());
            Website {
                check: checks.iter().find(|c| c.domain == domain).cloned(),
                certificate: cert.map(|c| c.label.clone()),
                cert_days_left: cert.map(|c| c.days_left),
                wordpress,
                domain,
                ssl,
            }
        })
        .collect();
    h.websites = websites;

    let down: Vec<&SiteCheck> = checks.iter().filter(|c| c.is_problem()).collect();
    if !down.is_empty() {
        let title = if down.len() == 1 { format!("{}: {}", down[0].domain, down[0].summary) } else { format!("{} websites not responding properly", down.len()) };
        let detail = down.iter().take(3).map(|c| format!("{} ({})", c.domain, c.summary)).collect::<Vec<_>>().join(", ");
        h.issues.push(issue(Kind::SiteDown, title, detail));
    }
    if let Some(latest) = &wordpress_latest {
        let behind: Vec<&WordPress> = h.wordpress.iter().filter(|w| is_older(&w.version, latest)).collect();
        if !behind.is_empty() {
            let title = if behind.len() == 1 { format!("WordPress update for {}", behind[0].name) } else { format!("WordPress updates for {} sites", behind.len()) };
            let mut detail = behind.iter().take(3).map(|w| format!("{} {} → {latest}", w.name, w.version)).collect::<Vec<_>>().join(", ");
            if behind.len() > 3 {
                detail.push_str(" and more");
            }
            h.issues.push(issue(Kind::WordpressCore, title, detail));
        }
    }
    h.wordpress_latest = wordpress_latest;
    // A copy from a system package is updated by apt, so only a downloaded one is flagged.
    if let (Some(latest), Some(cli)) = (&wpcli_latest, &h.wpcli) {
        if !cli.from_package && is_older(&cli.version, latest) {
            h.wpcli_outdated = true;
            let title = format!("WP-CLI {} is out of date", cli.version);
            h.issues.push(issue(Kind::WpcliOutdated, title, format!("Latest is {latest}. Old versions can crash when updating WordPress.")));
        }
    }
    h.wpcli_latest = wpcli_latest;
    finish(h);
}

fn finish(h: &mut Health) {
    h.issues.sort_by_key(|i| i.kind);
    if h.error.is_none() {
        h.level = if h.issues.is_empty() { Level::Ok } else { Level::Warning };
        h.status_text = if h.issues.is_empty() {
            let mut facts = Vec::new();
            if let Some(p) = h.php.first() {
                facts.push(format!("PHP {}", p.branch));
            }
            if let Some(up) = uptime(h.uptime_seconds) {
                facts.push(format!("up {up}"));
            }
            if facts.is_empty() { "All good".into() } else { facts.join(" · ") }
        } else {
            h.issues.iter().map(|i| i.title.as_str()).collect::<Vec<_>>().join(" · ")
        };
    }
}

pub fn uptime(seconds: Option<i64>) -> Option<String> {
    let s = seconds?;
    let (d, hr, m) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    Some(if d > 0 { format!("{d}d {hr}h") } else if hr > 0 { format!("{hr}h {m}m") } else { format!("{m}m") })
}

fn issues(h: &Health) -> Vec<Issue> {
    let mut v = Vec::new();
    for c in h.certificates.iter().filter(|c| c.in_use && c.days_left <= 14) {
        let title = if c.days_left < 0 {
            format!("Certificate expired: {}", c.label)
        } else {
            format!("Certificate expires in {} day{}: {}", c.days_left.max(0), if c.days_left == 1 { "" } else { "s" }, c.label)
        };
        let names = c.names.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        v.push(issue(Kind::CertExpiring, title, format!("Covers {names}. Check that certbot can still renew it.")).about(c.label.clone()));
    }
    if h.certbot_renewal == Some(false) && h.certificates.iter().any(|c| c.in_use && c.path.contains("letsencrypt")) {
        v.push(issue(Kind::CertRenewal, "Certificate auto-renewal is off", "No certbot timer or cron job found, so Let's Encrypt certificates won't renew"));
    }
    if !h.failed_units.is_empty() {
        let names: Vec<String> = h.failed_units.iter().map(|u| u.replace(".service", "")).collect();
        let mut hint = String::new();
        if h.failed_units.iter().any(|u| u == "certbot.service") {
            hint.push_str(" certbot usually fails because of an old certificate for a domain that moved; 'certbot certificates' lists them.");
        }
        if h.failed_units.iter().any(|u| u == "logrotate.service") && !h.logrotate_errors.is_empty() {
            hint.push_str(" logrotate is failing because of the log rotation problem listed separately.");
        }
        let title = if names.len() == 1 { format!("Service failed: {}", names[0]) } else { format!("{} services failed", names.len()) };
        v.push(issue(Kind::FailedService, title, format!("{}.{hint}", names.join(", "))));
    }
    if let Some(i) = logrotate_issue(h) {
        v.push(i);
    }
    let bad: Vec<&Container> = h.containers.iter().filter(|c| c.problem.is_some()).collect();
    if !bad.is_empty() {
        let title = if bad.len() == 1 { format!("Container {}: {}", bad[0].problem.as_deref().unwrap_or(""), bad[0].name) } else { format!("{} containers down", bad.len()) };
        let detail = bad.iter().map(|c| format!("{} ({})", c.name, c.problem.as_deref().unwrap_or(""))).collect::<Vec<_>>().join(", ");
        v.push(issue(Kind::Container, title, detail));
    }
    let apps: Vec<&Pm2App> = h.pm2.iter().filter(|a| a.problem.is_some()).collect();
    if !apps.is_empty() {
        let title = if apps.len() == 1 { format!("Node app {}: {}", apps[0].problem.as_deref().unwrap_or(""), apps[0].name) } else { format!("{} Node apps need attention", apps.len()) };
        let detail = apps.iter().map(|a| format!("{} ({}, PM2 as {})", a.name, a.problem.as_deref().unwrap_or(""), a.user)).collect::<Vec<_>>().join(", ");
        v.push(issue(Kind::Pm2, title, detail));
    }
    if h.security_updates > 0 {
        let names = h.pending.iter().filter(|p| p.security).take(3).map(|p| p.name.clone()).collect::<Vec<_>>().join(", ");
        let detail = if names.is_empty() { "Waiting to be installed".to_string() } else { format!("{names}{}", if h.security_updates > 3 { " and more" } else { "" }) };
        v.push(issue(Kind::SecurityUpdates, format!("{} security update{}", h.security_updates, if h.security_updates == 1 { "" } else { "s" }), detail));
    }
    for p in h.php.iter().filter(|p| p.needs_restart) {
        v.push(
            issue(Kind::PhpRestart, format!("PHP {} needs restart", p.branch), format!("{} is still running the old code from before its last update", p.runner.replace(".service", "")))
                .about(p.branch.clone()),
        );
    }
    for p in &h.php {
        let parts: Vec<i64> = p.version.split('.').filter_map(|x| x.parse().ok()).collect();
        if parts.len() >= 2 && (parts[0], parts[1]) < (8, 1) {
            v.push(issue(
                Kind::UnsupportedPhp,
                format!("PHP {} unsupported", p.branch),
                format!("Upstream security fixes ended {}. Plan a move to PHP 8.3 or newer.", php_end(&p.branch).unwrap_or("years ago")),
            )
            .about(p.branch.clone()));
        }
    }
    if let Some(major) = h.os_version.split('.').next().and_then(|m| m.parse::<i64>().ok()) {
        if h.os.starts_with("Ubuntu") && major <= 20 {
            v.push(issue(Kind::UnsupportedOs, format!("Ubuntu {} past standard support", h.os_version), "No more free security updates. Plan an upgrade to a current LTS release."));
        }
    }
    if h.reboot {
        v.push(issue(Kind::Reboot, "Reboot needed", "Earlier updates (often the kernel) only take effect after a restart"));
    }
    if let Some(i) = disk_issue(h) {
        v.push(i);
    }
    if let Some(i) = memory_issue(h) {
        v.push(i);
    }
    v
}

fn disk_issue(h: &Health) -> Option<Issue> {
    let full: Vec<&Filesystem> = h.filesystems.iter().filter(|f| f.percent >= 90).collect();
    let no_inodes: Vec<&Filesystem> = h.filesystems.iter().filter(|f| f.inode_percent.unwrap_or(0) >= 90).collect();
    if full.is_empty() && no_inodes.is_empty() {
        let d = h.disk_percent.filter(|d| h.filesystems.is_empty() && *d >= 90)?;
        return Some(issue(Kind::Disk, format!("Disk {d}% full"), "Free up space soon. Full disks stop databases and uploads"));
    }
    if full.len() == 1 && no_inodes.is_empty() {
        let fs = full[0];
        let title = if fs.mount == "/" { format!("Disk {}% full", fs.percent) } else { format!("{} {}% full", fs.mount, fs.percent) };
        let mut detail = format!("{} free of {}. Full disks stop databases and uploads", kb(fs.available_kb), kb(fs.size_kb));
        if fs.is_boot() {
            detail.push_str(". Old kernels usually fill /boot: 'apt autoremove' clears them");
        }
        return Some(issue(Kind::Disk, title, detail));
    }
    if full.is_empty() {
        let fs = no_inodes[0];
        let which = if fs.mount == "/" { "Disk".to_string() } else { fs.mount.clone() };
        return Some(issue(
            Kind::Disk,
            format!("{which} is running out of inodes ({}%)", fs.inode_percent.unwrap_or(0)),
            "There's space left, but too many small files (often cache or PHP sessions) to create more",
        ));
    }
    let mut names: Vec<String> = full.iter().chain(no_inodes.iter()).map(|f| f.mount.clone()).collect();
    names.sort();
    names.dedup();
    Some(issue(Kind::Disk, format!("{} disks nearly full", names.len()), format!("{}. Full disks stop databases and uploads", names.join(", "))))
}

fn memory_issue(h: &Health) -> Option<Issue> {
    let m = h.memory;
    if h.oom_kills > 0 {
        let who = if h.oom_victims.is_empty() { String::new() } else { format!("Killed: {}. ", h.oom_victims.join(", ")) };
        let fix = if m.is_some_and(|m| !m.has_swap()) {
            "There's no swap. Adding some, or more memory, gives it room"
        } else {
            "Lower PHP-FPM's pm.max_children or give the server more memory"
        };
        let title = if h.oom_kills == 1 { "Out of memory: a process was killed today".to_string() } else { format!("Out of memory: {} processes killed today", h.oom_kills) };
        return Some(issue(Kind::Memory, title, format!("{who}{fix}")));
    }
    let m = m?;
    if m.percent >= 90 && (!m.has_swap() || m.swap_percent >= 50) {
        let swap = if m.has_swap() { format!(", swap {}% used", m.swap_percent) } else { ", no swap".into() };
        return Some(issue(
            Kind::Memory,
            format!("Memory {}% used", m.percent),
            format!("{} available of {}{swap}. The kernel will start killing processes if it runs out", kb(m.available_kb), kb(m.total_kb)),
        ));
    }
    None
}

fn duplicate_log_entry(error: &str) -> Option<(String, String)> {
    let (place, log) = error.split_once(" duplicate log entry for ")?;
    let file = place.split(':').next().unwrap_or(place).to_string();
    let log = log.trim().to_string();
    (!file.is_empty() && !log.is_empty()).then_some((file, log))
}

fn logrotate_issue(h: &Health) -> Option<Issue> {
    let first_error = h.logrotate_errors.first()?;
    let dupes: Vec<(String, String)> = h.logrotate_errors.iter().filter_map(|e| duplicate_log_entry(e)).collect();
    if let Some((file, log)) = dupes.first() {
        let mut detail = format!("{file} and another config both rotate {log}.");
        if dupes.len() > 1 {
            detail.push_str(&format!(" {} more like this.", dupes.len() - 1));
        }
        if !h.logrotate_obsolete.is_empty() {
            detail.push_str(&format!(" Likely leftover from an old package: {}.", h.logrotate_obsolete.join(", ")));
        }
        let title = if dupes.len() == 1 { "Duplicate log rotation entry".to_string() } else { format!("{} duplicate log rotation entries", dupes.len()) };
        return Some(issue(Kind::LogrotateConfig, title, format!("{detail} The nightly logrotate run fails until one is removed.")));
    }
    let sep = if first_error.ends_with('.') { " " } else { ". " };
    Some(issue(Kind::LogrotateConfig, "Log rotation config has errors", format!("{first_error}{sep}The nightly logrotate run fails until this is fixed.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap()
    }

    const OUTPUT: &str = "os=Ubuntu 24.04.3 LTS\nosver=24.04\nkernel=6.8.0-88-generic\nuptime=200000\nload=0.12 0.10 0.09\nreboot=yes\nupdates=3\nsecurity=2\n\
pkg=openssl|3.0.13-0ubuntu3.6|3.0.13-0ubuntu3.5|1\npkg=curl|8.5.0-2ubuntu10.7|8.5.0-2ubuntu10.6|1\npkg=vim|2:9.1|2:9.0|0\n\
disk=91\nfs=/|ext4|51474912|44000000|4850000\ninodes=/|12\nfs=/boot|ext4|1000000|200000|700000\nmem=2000000|150000|0|0\n\
php=8.3.6|php8.3-fpm.service|8.3.6-0ubuntu0.24.04.5|stale\nphp=7.4.33|php7.4-fpm.service|7.4.33-1|ok\nweb=nginx\n\
vhost=nginx|example.ca www.example.ca|/var/www/example/public|1\nvhost=nginx|example.ca www.example.ca||0\nvhost=nginx|_ localhost||0\n\
cert=/etc/letsencrypt/live/example.ca/fullchain.pem|1796731200|1|example.ca,www.example.ca\ncertbot=on\n\
failed=certbot.service\nctr=web|exited|137||always|nginx:1\nctr=job|exited|0||no|busybox\npm2=api|online|30|deploy|20.11.0\n\
wp=/var/www/example/public|6.8.1|1|akismet,5.3,5.4;|\ndone=1\n";

    #[test]
    fn parses_the_check_output() {
        let h = parse(OUTPUT, "", false, now());
        assert_eq!(h.os, "Ubuntu 24.04.3 LTS");
        assert_eq!(h.uptime_seconds, Some(200_000));
        assert_eq!(h.pending.len(), 3);
        assert!(h.pending[0].security && h.pending[1].security && !h.pending[2].security);
        assert_eq!(h.filesystems[0].percent, 91);
        assert_eq!(h.shown_filesystems.len(), 1, "a quiet /boot isn't shown");
        assert_eq!(h.memory.unwrap().percent, 93);
        assert_eq!(h.vhosts.len(), 2, "the :80 and :443 blocks merge; '_' is dropped from names");
        assert_eq!(domains(&h).len(), 2, "localhost isn't a website");
        assert!(h.vhosts[0].ssl);
        assert_eq!(h.vhosts[0].root, "/var/www/example/public");
        assert_eq!(h.wordpress[0].name, "example");
        assert_eq!(h.wordpress[0].plugins.len(), 1);
        assert!(h.can_update_wordpress);
        assert_eq!(h.containers.iter().filter(|c| c.problem.is_some()).count(), 1, "a clean exit isn't a problem");
        assert_eq!(h.pm2[0].problem.as_deref(), Some("restarted 30 times"));
    }

    #[test]
    fn raises_the_same_issues_as_the_mac_app() {
        let h = parse(OUTPUT, "", false, now());
        let titles: Vec<&str> = h.issues.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "Certificate expires in 8 days: example.ca",
                "Container exited with code 137: web",
                "Node app restarted 30 times: api",
                "Disk 91% full",
                "Memory 93% used",
                "Service failed: certbot",
                "2 security updates",
                "PHP 8.3 needs restart",
                "Reboot needed",
                "PHP 7.4 unsupported",
            ]
        );
        assert!(h.issues[5].detail.contains("'certbot certificates' lists them"));
        assert_eq!(h.level, Level::Warning);
        assert!(h.status_text.starts_with(titles[0]));
    }

    #[test]
    fn explains_connection_failures() {
        let h = parse("", "ssh: connect to host 203.0.113.10 port 22: Connection refused\n", false, now());
        assert_eq!(h.level, Level::Error);
        assert_eq!(h.error.as_deref(), Some("SSH port closed"));
        assert_eq!(parse("", "", true, now()).error.as_deref(), Some("Unreachable (timed out)"));
        assert_eq!(parse("", "Permission denied (publickey).", false, now()).error.as_deref(), Some("Login refused (key not accepted)"));
        // Windows' OpenSSH words these the same way.
        assert_eq!(parse("", "ssh: Could not resolve hostname web-9.example.ca: No such host is known. \r\n", false, now()).error.as_deref(), Some("Unknown address"));
        assert_eq!(parse("", "ssh: connect to host 203.0.113.10 port 22: Connection timed out\r\n", false, now()).error.as_deref(), Some("Unreachable (timed out)"));
    }

    #[test]
    fn explains_settings_that_stop_ssh() {
        let err = |stderr: &str| parse("", stderr, false, now()).error.unwrap();
        assert_eq!(
            err("C:\\Users\\sam/.ssh/hosts.conf line 3: Bad configuration option: usekeychain\r\nC:\\Users\\sam/.ssh/hosts.conf: terminating, 1 bad configuration options\r\n"),
            "SSH config has an option this ssh doesn't know"
        );
        assert_eq!(err("Bad owner or permissions on C:\\Users\\sam/.ssh/config\r\n"), "SSH config file is open to other users");
        assert_eq!(
            err("Bad permissions. Try removing permissions for user: BUILTIN\\Users (S-1-5-32-545) on file C:/Users/sam/.ssh/id_ed25519.\r\n@@@ WARNING: UNPROTECTED PRIVATE KEY FILE! @@@\r\nsam@203.0.113.10: Permission denied (publickey).\r\n"),
            "Key file is open to other users"
        );
    }

    #[test]
    fn says_when_ssh_doesnt_know_the_name() {
        let mac = "ssh: Could not resolve hostname shop-1: nodename nor servname provided, or not known\n";
        let windows = "ssh: Could not resolve hostname shop-1: No such host is known. \r\n";
        for stderr in [mac, windows] {
            assert!(not_in_ssh_config(stderr, "shop-1", "203.0.113.10"));
            assert_eq!(parse_for("shop-1", "203.0.113.10", "", stderr, false, now()).error.as_deref(), Some(NOT_IN_SSH_CONFIG));
        }
        // ssh lower-cases the name it prints.
        assert!(not_in_ssh_config("ssh: Could not resolve hostname web-a: No such host is known.", "Web-A", "192.0.2.4"));
        // The alias is the address itself, or the HostName is what didn't resolve: a real DNS problem.
        assert!(!not_in_ssh_config(mac, "shop-1", ""));
        assert!(!not_in_ssh_config(mac, "shop-1", "shop-1"));
        assert!(!not_in_ssh_config("ssh: Could not resolve hostname shop.example.ca: No such host is known.", "shop-1", "shop.example.ca"));
        assert!(!not_in_ssh_config("ssh: Could not resolve hostname shop-10: x", "shop-1", "203.0.113.10"));
        assert_eq!(parse_for("shop-1", "shop.example.ca", "", "ssh: Could not resolve hostname shop.example.ca: x", false, now()).error.as_deref(), Some("Unknown address"));
    }

    #[test]
    fn websites_and_wordpress_updates() {
        let mut h = parse(OUTPUT, "", false, now());
        let checks = vec![SiteCheck {
            domain: "www.example.ca".into(),
            url: "https://www.example.ca/".into(),
            outcome: "down".into(),
            status: Some(502),
            milliseconds: Some(120),
            summary: "HTTP 502".into(),
            final_host: None,
        }];
        apply_extras(&mut h, checks, Some("6.9".into()), None);
        assert_eq!(h.websites.len(), 2);
        assert_eq!(h.websites[0].wordpress.as_deref(), Some("6.8.1"));
        assert_eq!(h.issues[0].title, "www.example.ca: HTTP 502");
        assert!(h.issues.iter().any(|i| i.title == "WordPress update for example"));
    }

    #[test]
    fn sends_the_names_the_page_reads() {
        let json = serde_json::to_value(Health { can_update_wordpress: true, ..Default::default() }).unwrap();
        for key in ["canUpdateWordPress", "wordpressLatest", "wpcliLatest", "wpcliOutdated", "shownFilesystems", "securityUpdates", "uptimeSeconds"] {
            assert!(json.get(key).is_some(), "{key}");
        }
        assert_eq!(json["canUpdateWordPress"], true);
    }

    #[test]
    fn wpcli_out_of_date_unless_from_a_package() {
        let mut h = Health { wpcli: Some(WpCli { version: "2.10.0".into(), path: "/usr/local/bin/wp".into(), from_package: false }), ..Default::default() };
        apply_extras(&mut h, vec![], None, Some("2.12.0".into()));
        assert!(h.wpcli_outdated);
        assert_eq!(h.wpcli_latest.as_deref(), Some("2.12.0"));
        assert!(h.issues.iter().any(|i| i.kind == Kind::WpcliOutdated && i.title == "WP-CLI 2.10.0 is out of date"));

        let mut packaged = Health { wpcli: Some(WpCli { version: "2.10.0".into(), path: "/usr/bin/wp".into(), from_package: true }), ..Default::default() };
        apply_extras(&mut packaged, vec![], None, Some("2.12.0".into()));
        assert!(!packaged.wpcli_outdated && packaged.issues.is_empty());
    }

    #[test]
    fn helpers() {
        assert!(is_older("6.8.1", "6.9"));
        assert!(!is_older("6.9", "6.9"));
        assert!(is_older("6.9-RC1", "6.9"));
        assert_eq!(kb(51_474_912), "49.1 GB");
        assert_eq!(kb(512_000), "500 MB");
        assert_eq!(uptime(Some(200_000)).as_deref(), Some("2d 7h"));
        assert_eq!(site_name("/var/www/example/public"), "example");
    }
}
