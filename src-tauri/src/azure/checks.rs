//! The health rules. Pure functions over values already read from Azure, so every
//! threshold is unit-tested without an Azure account.

use chrono::{DateTime, NaiveDate, Utc};

use crate::limits::{Band, DayBand, ErrorBand};
use crate::model::{Expiry, ExpiryState, Issue, IssueKind, Level};

pub fn issue(kind: IssueKind, level: Level, title: impl Into<String>, detail: impl Into<String>) -> Issue {
    Issue { kind, level, title: title.into(), detail: detail.into(), subject: None }
}

/// Worst level among the issues; Ok when there are none.
pub fn overall(issues: &[Issue]) -> Level {
    issues.iter().map(|i| i.level).max().unwrap_or(Level::Ok)
}

/// Most severe first, then in `IssueKind` priority order.
pub fn rank(issues: &mut [Issue]) {
    issues.sort_by(|a, b| b.level.cmp(&a.level).then(a.kind.cmp(&b.kind)));
}

/// The one-line status under a card's name.
pub fn status_text(issues: &[Issue], all_good: &str) -> String {
    match issues {
        [] => all_good.to_string(),
        [only] => only.title.clone(),
        [first, rest @ ..] => format!("{} · +{} more", first.title, rest.len()),
    }
}

/// Usage against a band: by default 80% needs attention and 90% is urgent (see `limits`).
pub fn usage_level(percent: f64, band: Band) -> Level {
    if percent >= band.urgent {
        Level::Error
    } else if percent >= band.warning {
        Level::Warning
    } else {
        Level::Ok
    }
}

pub fn usage(kind: IssueKind, title: impl Into<String>, percent: f64, detail: impl Into<String>, band: Band) -> Option<Issue> {
    let level = usage_level(percent, band);
    (level > Level::Ok).then(|| issue(kind, level, title, detail))
}

/// Azure Resource Health's verdict.
pub fn availability(state: &str, summary: &str) -> Option<Issue> {
    let summary = summary.trim();
    match state {
        "Unavailable" => Some(issue(
            IssueKind::Down,
            Level::Error,
            "Down",
            if summary.is_empty() { "Azure Resource Health reports this resource as unavailable." } else { summary },
        )),
        "Degraded" => Some(issue(
            IssueKind::Degraded,
            Level::Warning,
            "Degraded",
            if summary.is_empty() { "Azure Resource Health reports reduced performance." } else { summary },
        )),
        _ => None,
    }
}

fn day(d: impl chrono::Datelike) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year())
}

/// A TLS certificate on App Service: by default urgent inside a week, a warning inside 30 days.
pub fn certificate(subject: &str, domains: usize, expires: DateTime<Utc>, now: DateTime<Utc>, days_left: DayBand) -> Option<Issue> {
    let date = day(expires.date_naive());
    let subject = if subject.trim().is_empty() { "Certificate" } else { subject.trim() };
    let bound = match domains {
        0 => "not bound to any domain".to_string(),
        1 => "on 1 custom domain".to_string(),
        n => format!("on {n} custom domains"),
    };
    if expires <= now {
        return Some(issue(IssueKind::CertExpiring, Level::Error, "Certificate has expired", format!("{subject} {bound} expired {date}.")));
    }
    let days = (expires - now).num_days();
    let level = if days <= days_left.urgent {
        Level::Error
    } else if days <= days_left.warning {
        Level::Warning
    } else {
        return None;
    };
    let title = match days {
        0 => "Certificate expires today".to_string(),
        1 => "Certificate expires tomorrow".to_string(),
        d => format!("Certificate expires in {d} days"),
    };
    Some(issue(IssueKind::CertExpiring, level, title, format!("{subject} {bound}, expires {date}.")))
}

/// A runtime past, or within 90 days of, its end of support.
pub fn runtime(label: &str, end_of_life: Option<NaiveDate>, today: NaiveDate) -> Option<Issue> {
    let eol = end_of_life?;
    let date = day(eol);
    if eol <= today {
        Some(issue(
            IssueKind::UnsupportedRuntime,
            Level::Warning,
            format!("{label} support ended {date}"),
            "Microsoft no longer patches this runtime. Move the app to a supported version.",
        ))
    } else if (eol - today).num_days() <= 90 {
        Some(issue(
            IssueKind::UnsupportedRuntime,
            Level::Warning,
            format!("{label} support ends {date}"),
            "Plan the upgrade to a supported version before then.",
        ))
    } else {
        None
    }
}

/// The site settings Lamplighter checks. None means "couldn't read it", which is neither a pass nor a fail.
#[derive(Debug, Default, Clone)]
pub struct SiteSettings {
    pub https_only: Option<bool>,
    pub ftps_state: Option<String>,
    pub min_tls: Option<String>,
    pub remote_debugging: Option<bool>,
}

/// Issues for risky settings, plus the names of the checks that passed.
pub fn settings(s: &SiteSettings) -> (Vec<Issue>, Vec<String>) {
    let mut issues = Vec::new();
    let mut passed = Vec::new();

    match s.https_only {
        Some(false) => issues.push(issue(
            IssueKind::HttpsOff,
            Level::Warning,
            "HTTPS isn’t enforced",
            "Visitors can still reach the app over plain HTTP. Turn on HTTPS Only.",
        )),
        Some(true) => passed.push("HTTPS only".to_string()),
        None => {}
    }
    match s.ftps_state.as_deref() {
        Some("AllAllowed") => issues.push(issue(
            IssueKind::FtpOn,
            Level::Warning,
            "FTP is turned on",
            "FTPS state is “All allowed”. Turn it off unless a deploy still uses FTP.",
        )),
        Some("FtpsOnly") => passed.push("FTPS only".to_string()),
        Some("Disabled") => passed.push("FTP off".to_string()),
        _ => {}
    }
    match s.min_tls.as_deref() {
        Some(v @ ("1.0" | "1.1")) => issues.push(issue(
            IssueKind::OldTls,
            Level::Warning,
            format!("Minimum TLS is {v}"),
            "Clients can still connect with outdated TLS. Set the minimum to 1.2.",
        )),
        Some(_) => passed.push("TLS 1.2 or later".to_string()),
        None => {}
    }
    match s.remote_debugging {
        Some(true) => issues.push(issue(
            IssueKind::RemoteDebugging,
            Level::Warning,
            "Remote debugging is on",
            "Turn it off when you’re done; it opens extra ports on the app.",
        )),
        Some(false) => passed.push("Remote debugging off".to_string()),
        None => {}
    }
    (issues, passed)
}

/// HTTP 5xx responses in a day: by default 100 or more need attention, and none are urgent.
pub fn error_spike(total_5xx: f64, band: ErrorBand) -> Option<Issue> {
    let level = if band.urgent.is_some_and(|u| total_5xx >= u) { Level::Error } else { Level::Warning };
    (total_5xx >= band.warning).then(|| {
        issue(
            IssueKind::ErrorSpike,
            level,
            format!("{} server errors in 24 h", count(total_5xx)),
            "HTTP 5xx responses in the last 24 hours. The log stream usually shows why.",
        )
    })
}

/// A paid plan with no apps on it.
pub fn empty_plan(sku: &str, tier: &str, apps: Option<i64>) -> Option<Issue> {
    let free = ["free", "shared", "dynamic", "flexconsumption"].contains(&tier.to_ascii_lowercase().as_str());
    (apps == Some(0) && !free).then(|| {
        issue(
            IssueKind::EmptyPlan,
            Level::Warning,
            "No apps on this plan",
            format!("You’re still paying for its {sku} instances. Delete the plan if nothing will move onto it."),
        )
    })
}

/// A dated secret, certificate or key: its name and expiry, never its value.
#[derive(Debug, Clone)]
pub struct Credential {
    pub name: String,
    /// "Secret", "Certificate", "Key", "Client secret".
    pub what: &'static str,
    /// Credentials in the same family can replace each other (an app's client secrets, say).
    pub family: &'static str,
    pub expires: DateTime<Utc>,
}

#[derive(Debug, Default)]
pub struct ExpiryReport {
    pub issues: Vec<Issue>,
    /// Expired, expiring within 90 days, stale or replaced; soonest first.
    pub listed: Vec<Expiry>,
    /// Valid for more than 90 days, so not listed.
    pub later: usize,
    /// The soonest expiry still in the future.
    pub next: Option<DateTime<Utc>>,
}

fn relative(expires: DateTime<Utc>, now: DateTime<Utc>) -> String {
    if expires <= now {
        match (now - expires).num_days() {
            0 => "expired today".to_string(),
            1 => "expired yesterday".to_string(),
            d => format!("expired {d} days ago"),
        }
    } else {
        match (expires - now).num_days() {
            0 => "expires today".to_string(),
            1 => "expires tomorrow".to_string(),
            d => format!("expires in {d} days"),
        }
    }
}

/// Expiry rules shared by Key Vault and app registrations, with the default `days` (30 and 7):
/// - expired in the last 30 days, or expiring within 7: urgent
/// - expiring within 30 days: needs attention
/// - expired more than 30 days ago: listed as stale, not an issue (whatever used it has moved on or broken already)
/// - with `replacements`, an expiring credential is fine if another in its family lasts past the
///   warning (30 days): that's a rotation in progress, not a problem
///
/// `advice` starts each issue's detail, e.g. "In kv-prod."
pub fn expiries(items: &[Credential], now: DateTime<Utc>, replacements: bool, advice: &str, days: DayBand) -> ExpiryReport {
    let mut report = ExpiryReport::default();
    let safe_until = now + chrono::Duration::days(days.warning);
    let mut sorted: Vec<&Credential> = items.iter().collect();
    sorted.sort_by_key(|c| c.expires);

    for c in sorted {
        let replaced = replacements
            && items.iter().any(|o| o.family == c.family && o.expires > safe_until && o.expires > c.expires);
        let date = day(c.expires.date_naive());
        let rel = relative(c.expires, now);
        let listed = |level, state| Expiry { name: c.name.clone(), what: c.what, date: date.clone(), relative: rel.clone(), level, state };

        let (level, state) = if c.expires <= now {
            if (now - c.expires).num_days() > 30 {
                (Level::Unknown, ExpiryState::Stale)
            } else {
                (Level::Error, ExpiryState::Expired)
            }
        } else {
            report.next = Some(report.next.map_or(c.expires, |n| n.min(c.expires)));
            match (c.expires - now).num_days() {
                d if d <= days.urgent => (Level::Error, ExpiryState::Soon),
                d if d <= days.warning => (Level::Warning, ExpiryState::Soon),
                ..=90 => (Level::Ok, ExpiryState::Later),
                _ => {
                    report.later += 1;
                    continue;
                }
            }
        };

        if replaced && matches!(state, ExpiryState::Expired | ExpiryState::Soon) {
            report.listed.push(listed(Level::Ok, ExpiryState::Replaced));
            continue;
        }
        if matches!(state, ExpiryState::Expired | ExpiryState::Soon) {
            let title = format!("{} “{}” {}", c.what, c.name, rel);
            let found = issue(IssueKind::SecretExpiring, level, title, format!("{advice} Expiry date: {date}."));
            report.issues.push(found.about(format!("{} {}", c.what, c.name)));
        }
        report.listed.push(listed(level, state));
    }
    report
}

/// 1284 → "1,284".
pub fn count(n: f64) -> String {
    let digits = format!("{:.0}", n.max(0.0));
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limits;
    use chrono::TimeZone;

    fn days() -> DayBand {
        Limits::default().expiry
    }

    fn at(y: i32, m: u32, d: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, 12, 0, 0).unwrap()
    }

    #[test]
    fn certificate_thresholds() {
        let now = at(2026, 11, 30);
        assert!(certificate("*.example.ca", 2, at(2027, 1, 15), now, days()).is_none());
        let warn = certificate("*.example.ca", 2, at(2026, 12, 9), now, days()).unwrap();
        assert_eq!(warn.level, Level::Warning);
        assert_eq!(warn.title, "Certificate expires in 9 days");
        assert_eq!(warn.detail, "*.example.ca on 2 custom domains, expires 9 Dec 2026.");
        assert_eq!(certificate("x", 1, at(2026, 12, 5), now, days()).unwrap().level, Level::Error);
        assert_eq!(certificate("x", 1, at(2026, 12, 1), now, days()).unwrap().title, "Certificate expires tomorrow");
        let expired = certificate("x", 0, at(2026, 11, 1), now, days()).unwrap();
        assert_eq!(expired.title, "Certificate has expired");
        assert!(expired.detail.contains("not bound to any domain"));
    }

    #[test]
    fn runtime_end_of_life() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let ended = runtime(".NET 8", NaiveDate::from_ymd_opt(2026, 11, 10), today).unwrap();
        assert_eq!(ended.title, ".NET 8 support ended 10 Nov 2026");
        let soon = runtime("Node 20 LTS", NaiveDate::from_ymd_opt(2027, 2, 1), today).unwrap();
        assert_eq!(soon.title, "Node 20 LTS support ends 1 Feb 2027");
        assert!(runtime(".NET 10", NaiveDate::from_ymd_opt(2028, 11, 14), today).is_none());
        assert!(runtime("PHP 8.4", None, today).is_none());
    }

    #[test]
    fn site_settings_report_issues_and_passes() {
        let (issues, passed) = settings(&SiteSettings {
            https_only: Some(true),
            ftps_state: Some("AllAllowed".into()),
            min_tls: Some("1.0".into()),
            remote_debugging: Some(false),
        });
        let kinds: Vec<_> = issues.iter().map(|i| i.kind).collect();
        assert_eq!(kinds, vec![IssueKind::FtpOn, IssueKind::OldTls]);
        assert_eq!(issues[1].title, "Minimum TLS is 1.0");
        assert_eq!(passed, vec!["HTTPS only", "Remote debugging off"]);

        let (issues, passed) = settings(&SiteSettings {
            https_only: Some(false),
            ftps_state: Some("FtpsOnly".into()),
            min_tls: Some("1.2".into()),
            remote_debugging: Some(true),
        });
        assert_eq!(issues.len(), 2);
        assert_eq!(passed, vec!["FTPS only", "TLS 1.2 or later"]);

        let (issues, passed) = settings(&SiteSettings::default());
        assert!(issues.is_empty() && passed.is_empty());
    }

    #[test]
    fn usage_and_errors() {
        let d = Limits::default();
        assert_eq!(usage_level(79.9, d.cpu), Level::Ok);
        assert_eq!(usage_level(80.0, d.cpu), Level::Warning);
        assert_eq!(usage_level(93.0, d.cpu), Level::Error);
        assert!(usage(IssueKind::Memory, "Memory 50%", 50.0, "", d.memory).is_none());
        assert!(error_spike(99.0, d.errors).is_none());
        let spike = error_spike(1284.0, d.errors).unwrap();
        assert_eq!(spike.title, "1,284 server errors in 24 h");
        assert_eq!(spike.level, Level::Warning);
        assert_eq!(count(0.0), "0");
        assert_eq!(count(999.0), "999");
        assert_eq!(count(1_000_000.0), "1,000,000");
    }

    #[test]
    fn availability_and_plans() {
        assert_eq!(availability("Unavailable", "").unwrap().level, Level::Error);
        assert_eq!(availability("Degraded", "Slow responses").unwrap().detail, "Slow responses");
        assert!(availability("Available", "").is_none());
        assert!(empty_plan("P1v3", "PremiumV3", Some(0)).is_some());
        assert!(empty_plan("Y1", "Dynamic", Some(0)).is_none());
        assert!(empty_plan("P1v3", "PremiumV3", Some(3)).is_none());
        assert!(empty_plan("P1v3", "PremiumV3", None).is_none());
    }

    fn cred(name: &str, family: &'static str, expires: DateTime<Utc>) -> Credential {
        Credential { name: name.into(), what: "Secret", family, expires }
    }

    #[test]
    fn expiry_thresholds() {
        let now = at(2026, 11, 30);
        let r = expiries(
            &[
                cred("soon", "s", at(2026, 12, 4)),     // 4 days: urgent
                cred("month", "s", at(2026, 12, 20)),   // 20 days: attention
                cred("quarter", "s", at(2027, 2, 1)),   // 63 days: listed, fine
                cred("year", "s", at(2027, 11, 30)),    // not listed
                cred("recent", "s", at(2026, 11, 20)),  // expired 10 days ago: urgent
                cred("old", "s", at(2026, 6, 1)),       // expired months ago: stale
            ],
            now,
            false,
            "In kv-test.",
            days(),
        );
        let titles: Vec<_> = r.issues.iter().map(|i| (i.title.as_str(), i.level)).collect();
        assert_eq!(
            titles,
            vec![
                ("Secret “recent” expired 10 days ago", Level::Error),
                ("Secret “soon” expires in 4 days", Level::Error),
                ("Secret “month” expires in 20 days", Level::Warning),
            ]
        );
        assert_eq!(r.issues[0].detail, "In kv-test. Expiry date: 20 Nov 2026.");
        let states: Vec<_> = r.listed.iter().map(|e| (e.name.as_str(), e.state)).collect();
        assert_eq!(
            states,
            vec![
                ("old", ExpiryState::Stale),
                ("recent", ExpiryState::Expired),
                ("soon", ExpiryState::Soon),
                ("month", ExpiryState::Soon),
                ("quarter", ExpiryState::Later),
            ]
        );
        assert_eq!(r.later, 1);
        assert_eq!(r.next, Some(at(2026, 12, 4)));
    }

    #[test]
    fn a_newer_credential_means_rotation_not_a_problem() {
        let now = at(2026, 11, 30);
        let items = [cred("old", "password", at(2026, 12, 5)), cred("new", "password", at(2028, 1, 1)), cred("cert", "key", at(2026, 12, 10))];
        let r = expiries(&items, now, true, "", days());
        // The expiring secret has a replacement; the certificate (another family) doesn't.
        assert_eq!(r.issues.len(), 1);
        assert!(r.issues[0].title.contains("“cert”"));
        assert_eq!(r.listed.iter().find(|e| e.name == "old").unwrap().state, ExpiryState::Replaced);
        // Without replacement awareness (Key Vault), both expiring items count.
        assert_eq!(expiries(&items, now, false, "", days()).issues.len(), 2);
    }

    #[test]
    fn your_own_limits_change_what_counts() {
        let half = Band { warning: 50.0, urgent: 70.0 };
        assert_eq!(usage_level(55.0, half), Level::Warning);
        assert_eq!(usage_level(70.0, half), Level::Error);
        assert_eq!(usage(IssueKind::Cpu, "CPU 60%", 60.0, "", half).unwrap().level, Level::Warning);
        let strict = ErrorBand { warning: 10.0, urgent: Some(50.0) };
        assert!(error_spike(9.0, strict).is_none());
        assert_eq!(error_spike(12.0, strict).unwrap().level, Level::Warning);
        assert_eq!(error_spike(50.0, strict).unwrap().level, Level::Error);
        let now = at(2026, 11, 30);
        let early = DayBand { warning: 60, urgent: 14 };
        assert_eq!(certificate("x", 1, at(2027, 1, 20), now, early).unwrap().level, Level::Warning);
        assert_eq!(certificate("x", 1, at(2026, 12, 10), now, early).unwrap().level, Level::Error);
        let r = expiries(&[cred("in45", "s", at(2027, 1, 14))], now, false, "", early);
        assert_eq!(r.issues.len(), 1);
        assert_eq!(r.issues[0].level, Level::Warning);
        assert!(expiries(&[cred("in45", "s", at(2027, 1, 14))], now, false, "", days()).issues.is_empty());
    }

    #[test]
    fn ranking_and_status_line() {
        let mut v = vec![
            issue(IssueKind::FtpOn, Level::Warning, "FTP", ""),
            issue(IssueKind::Down, Level::Error, "Down", ""),
            issue(IssueKind::CertExpiring, Level::Warning, "Cert", ""),
        ];
        rank(&mut v);
        let titles: Vec<_> = v.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["Down", "Cert", "FTP"]);
        assert_eq!(overall(&v), Level::Error);
        assert_eq!(status_text(&v, "All good"), "Down · +2 more");
        assert_eq!(status_text(&[], "All good"), "All good");
        assert_eq!(overall(&[]), Level::Ok);
    }
}
