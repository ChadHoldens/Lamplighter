//! What ran on each server and how it went, kept in the log folder (`platform::log_dir`). On a
//! Mac that's ~/Library/Logs/Lamplighter: the same folder and format as Lamplighter for Mac, so
//! either app's runs show up in both. Each run's full output goes in its own file, and actions.log
//! gets one tab-separated line per run:
//! `2026-12-01T03:22:18Z <tab> alias <tab> Install Updates <tab> Install Updates finished`.
//!
//! Only on this computer. Nothing here is sent anywhere.

use std::io::Write;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::actions::{Action, ALL};
use super::hosts;

/// At most this much of one run's output is kept (the end of it).
const MAX_LOG: usize = 300_000;

fn stamp(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// "2026-12-01T03-22-18Z-mdxone-update.log" (colons can't go in Finder or Windows file names).
fn file_name(stamp: &str, alias: &str, action: Action) -> String {
    format!("{}-{alias}-{}.log", stamp.replace(':', "-"), action.mac_name())
}

/// Only names this module writes: a timestamp, a server name and an action, nothing else.
pub fn valid_file(name: &str) -> bool {
    let Some(rest) = name.strip_suffix(".log") else { return false };
    let Some((stamp, rest)) = rest.split_at_checked(20) else { return false };
    let stamp_ok = stamp.len() == 20
        && stamp.char_indices().all(|(i, c)| match i {
            4 | 7 | 13 | 16 => c == '-',
            10 => c == 'T',
            19 => c == 'Z',
            _ => c.is_ascii_digit(),
        });
    let Some(rest) = rest.strip_prefix('-') else { return false };
    let Some((alias, action)) = rest.rsplit_once('-') else { return false };
    stamp_ok && hosts::valid_alias(alias) && ALL.iter().any(|a| a.mac_name() == action)
}

/// "Install Updates finished", "Restarted", or "Install Updates failed: timed out".
pub fn status_text(action: Action, ok: bool, reason: &str) -> String {
    match (ok, action) {
        (true, Action::Reboot) => "Restarted".into(),
        (true, _) => format!("{} finished", action.title()),
        (false, _) => {
            let mut why = reason.chars();
            let why = why.next().map(|c| c.to_lowercase().collect::<String>() + why.as_str()).unwrap_or_default();
            format!("{} failed: {why}", action.title())
        }
    }
}

/// Saves one finished run. Failing to write a log never fails the run itself.
pub fn record(dir: &Path, alias: &str, action: Action, started: DateTime<Utc>, log: &str, status: &str) {
    if !hosts::valid_alias(alias) || std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let stamp = stamp(started);
    let mut cut = log.len().saturating_sub(MAX_LOG);
    while !log.is_char_boundary(cut) {
        cut += 1;
    }
    let tail = &log[cut..];
    let _ = std::fs::write(dir.join(file_name(&stamp, alias, action)), tail);
    // Tabs and newlines would break the line format; the status is our own text, but be sure.
    let status = status.replace(['\t', '\n', '\r'], " ");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("actions.log")) {
        let _ = writeln!(f, "{stamp}\t{alias}\t{}\t{status}", action.title());
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub at: String,
    pub title: String,
    pub status: String,
    pub ok: bool,
    /// The run's own log file, when it's there to open.
    pub file: Option<String>,
}

/// One server's latest runs, newest first, from actions.log's text.
pub fn parse_recent(text: &str, alias: &str, limit: usize, exists: impl Fn(&str) -> bool) -> Vec<Entry> {
    text.lines()
        .rev()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 4 || f[1] != alias || DateTime::parse_from_rfc3339(f[0]).is_err() {
                return None;
            }
            let file = Action::from_title(f[2]).map(|a| file_name(f[0], alias, a)).filter(|n| valid_file(n) && exists(n));
            Some(Entry { at: f[0].to_string(), title: f[2].to_string(), status: f[3].to_string(), ok: !f[3].contains("failed"), file })
        })
        .take(limit)
        .collect()
}

pub fn recent(dir: &Path, alias: &str, limit: usize) -> Vec<Entry> {
    let Ok(text) = std::fs::read_to_string(dir.join("actions.log")) else { return Vec::new() };
    parse_recent(&text, alias, limit, |name| dir.join(name).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn file_names_match_the_mac_app() {
        let at = Utc.with_ymd_and_hms(2026, 12, 1, 3, 22, 18).unwrap();
        let name = file_name(&stamp(at), "mdxone", Action::UpdateWpCli);
        assert_eq!(name, "2026-12-01T03-22-18Z-mdxone-updateWPCLI.log");
        assert!(valid_file(&name));
        assert!(valid_file("2026-12-01T03-22-18Z-web-01.example-restartPHP.log"));
        for bad in ["../etc/passwd", "2026-12-01T03-22-18Z-mdxone-rm.log", "2026-12-01T03-22-18Z-a b-update.log", "2026-12-01T03:22:18Z-mdxone-update.log", "actions.log", "2026-12-01T03-22-18Z-mdxone-update.txt"] {
            assert!(!valid_file(bad), "{bad}");
        }
    }

    #[test]
    fn status_reads_like_the_mac_app() {
        assert_eq!(status_text(Action::Update, true, ""), "Install Updates finished");
        assert_eq!(status_text(Action::Reboot, true, ""), "Restarted");
        assert_eq!(status_text(Action::RestartPhp, false, "Timed out"), "Restart PHP-FPM failed: timed out");
    }

    #[test]
    fn a_saved_run_shows_in_recent_activity() {
        let dir = std::env::temp_dir().join(format!("lamplighter-test-{}", uuid::Uuid::new_v4().simple()));
        let at = Utc.with_ymd_and_hms(2026, 12, 3, 14, 5, 0).unwrap();
        record(&dir, "web-01", Action::RestartPhp, at, "Restarting php8.3-fpm.service…\n", "Restart PHP-FPM finished");
        record(&dir, "web-01", Action::Update, at, "x\ty", "Install Updates failed:\tbad\nline");
        record(&dir, "-oProxyCommand=x", Action::Update, at, "", "Install Updates finished");
        let entries = recent(&dir, "web-01", 6);
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(entries.len(), 2, "{entries:?}");
        assert_eq!(entries[0].status, "Install Updates failed: bad line");
        assert!(!entries[0].ok);
        assert_eq!(entries[1].file.as_deref(), Some("2026-12-03T14-05-00Z-web-01-restartPHP.log"));
        assert!(entries[1].ok);
        assert_eq!(names.len(), 3, "two runs and actions.log, nothing for a bad name: {names:?}");
    }

    #[test]
    fn recent_runs_for_one_server_newest_first() {
        let log = "2026-11-30T10:00:00Z\tmdxone\tInstall Updates\tInstall Updates finished\n\
                   2026-11-30T11:00:00Z\tother\tRestart Server\tRestarted\n\
                   not a line\n\
                   2026-12-01T09:00:00Z\tmdxone\tRestart PHP-FPM\tRestart PHP-FPM failed: timed out\n";
        let entries = parse_recent(log, "mdxone", 6, |n| n.contains("update"));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].title, "Restart PHP-FPM");
        assert!(!entries[0].ok);
        assert_eq!(entries[0].file, None);
        assert_eq!(entries[1].file.as_deref(), Some("2026-11-30T10-00-00Z-mdxone-update.log"));
        assert!(entries[1].ok);
        assert_eq!(parse_recent(log, "mdxone", 1, |_| true).len(), 1);
    }
}
