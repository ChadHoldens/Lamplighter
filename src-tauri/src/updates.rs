//! Updates: Lamplighter asks GitHub Releases whether there's a newer version, Settings → About
//! says so, and **Install and restart** puts it in place.
//!
//! An update is only installed if it carries a signature made with Lamplighter's signing key
//! (minisign, Ed25519), checked against the public key in tauri.conf.json, and if the version
//! inside that signature is the one announced. The download is over HTTPS with certificate
//! checks on (rustls).
//!
//! Only the published builds update themselves. The release workflow sets
//! `LAMPLIGHTER_PUBLISHED=1` when it compiles them, and nothing else does, so a build you make
//! yourself (with the Local tab or without) is never replaced by a published one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::error::{AppError, ErrorKind};

/// Whether this build takes updates: only when it was compiled with `LAMPLIGHTER_PUBLISHED=1`.
pub const ENABLED: bool = published(option_env!("LAMPLIGHTER_PUBLISHED"));

/// The release workflow's mark: exactly "1". Unset, empty or anything else is your own build.
const fn published(flag: Option<&str>) -> bool {
    match flag {
        Some(value) => matches!(value.as_bytes(), [b'1']),
        None => false,
    }
}

/// Sent to the page when the background check finds a version it hasn't announced yet.
const AVAILABLE_EVENT: &str = "update-available";
/// Sent to the page while an update downloads: how far it's got, 0 to 100.
const PROGRESS_EVENT: &str = "update-progress";

/// The first background check waits for start-up to settle; then one every few hours.
const FIRST_CHECK: Duration = Duration::from_secs(15);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// Longest release notes passed to the page, in characters.
const NOTES_MAX: usize = 2000;

/// Only one install at a time, however often the button is pressed.
static INSTALLING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    UpToDate,
    Available,
    /// This build doesn't update itself (it isn't a published build).
    Off,
}

/// What Settings → About shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub status: Status,
    /// The version running now.
    pub current: String,
    /// The newer version, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// When it was published (RFC 3339), if the release says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Its release notes, as plain text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl UpdateStatus {
    fn plain(status: Status, current: &str) -> Self {
        Self { status, current: current.to_string(), version: None, date: None, notes: None }
    }

    fn available(update: &Update) -> Self {
        Self {
            status: Status::Available,
            current: update.current_version.clone(),
            version: Some(update.version.clone()),
            date: update.raw_json.get("pub_date").and_then(|d| d.as_str()).and_then(rfc3339),
            notes: update.body.as_deref().and_then(plain_text),
        }
    }
}

fn current_version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

async fn find(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
    app.updater()?.check().await
}

/// Asks the release feed whether there's a newer version. Logs only the versions and outcome.
pub async fn check(app: &AppHandle) -> Result<UpdateStatus, AppError> {
    let current = current_version(app);
    if !ENABLED {
        return Ok(UpdateStatus::plain(Status::Off, &current));
    }
    match find(app).await {
        Ok(Some(update)) => {
            eprintln!("[lamplighter] update: {} available (running {current})", update.version);
            Ok(UpdateStatus::available(&update))
        }
        Ok(None) => {
            eprintln!("[lamplighter] update: none newer than {current}");
            Ok(UpdateStatus::plain(Status::UpToDate, &current))
        }
        Err(e) => Err(AppError::new(ErrorKind::UpdateCheck, e)),
    }
}

/// Checks again, then downloads, verifies and installs the newer version and restarts into it.
/// On Windows the installer closes Lamplighter itself and opens the new version when it's done.
/// Returns only when there was nothing to install (or an install is already under way).
pub async fn install(app: &AppHandle) -> Result<UpdateStatus, AppError> {
    let current = current_version(app);
    if !ENABLED {
        return Err(AppError::new(ErrorKind::InvalidRequest, "install_update: this build doesn't update itself"));
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Ok(UpdateStatus::plain(Status::Available, &current));
    }
    let result = install_inner(app, &current).await;
    INSTALLING.store(false, Ordering::SeqCst);
    result
}

async fn install_inner(app: &AppHandle, current: &str) -> Result<UpdateStatus, AppError> {
    let update = match find(app).await {
        Ok(Some(update)) => update,
        Ok(None) => return Ok(UpdateStatus::plain(Status::UpToDate, current)),
        Err(e) => return Err(AppError::new(ErrorKind::UpdateInstall, e)),
    };
    eprintln!("[lamplighter] update: installing {} (running {current})", update.version);
    let mut received: u64 = 0;
    let mut shown: Option<u8> = None;
    let installed = update
        .download_and_install(
            |chunk, total| {
                received += chunk as u64;
                let percent = percent(received, total);
                if percent.is_some() && percent != shown {
                    shown = percent;
                    let _ = app.emit(PROGRESS_EVENT, percent);
                }
            },
            || {
                let _ = app.emit(PROGRESS_EVENT, 100u8);
            },
        )
        .await;
    match installed {
        Ok(()) => {
            eprintln!("[lamplighter] update: installed {}, restarting", update.version);
            app.restart()
        }
        Err(e) => Err(AppError::new(ErrorKind::UpdateInstall, e)),
    }
}

/// Checks about 15 seconds after start-up, then every 6 hours, and tells the page about each
/// newer version once. Only published builds check by themselves, and not in development.
pub fn start(app: &AppHandle) {
    if !ENABLED || cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        let mut announced: Option<String> = None;
        loop {
            // A failed check is already logged with its reference code; the next one tries again.
            if let Ok(found) = check(&app).await {
                if found.status == Status::Available && found.version != announced {
                    announced = found.version.clone();
                    let _ = app.emit(AVAILABLE_EVENT, &found);
                }
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

fn percent(received: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|t| *t > 0)?;
    Some((received.saturating_mul(100) / total).min(100) as u8)
}

/// A publish date the page can read, or nothing.
fn rfc3339(date: &str) -> Option<String> {
    chrono::DateTime::parse_from_rfc3339(date).ok().map(|d| d.to_rfc3339())
}

/// Release notes as plain text: no control characters but line breaks, at most `NOTES_MAX`
/// characters, cut at a line or word. Nothing when they're empty.
fn plain_text(notes: &str) -> Option<String> {
    let cleaned: String = notes
        .replace("\r\n", "\n")
        .chars()
        .map(|c| if c == '\n' || !c.is_control() { c } else { ' ' })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.chars().count() <= NOTES_MAX {
        return Some(cleaned.to_string());
    }
    let cut: String = cleaned.chars().take(NOTES_MAX).collect();
    let end = cut.rfind(['\n', ' ']).unwrap_or(cut.len());
    Some(format!("{}…", cut[..end].trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_has_the_fields_the_page_reads() {
        let up = serde_json::to_value(UpdateStatus::plain(Status::UpToDate, "0.1.9")).unwrap();
        assert_eq!(up, serde_json::json!({ "status": "upToDate", "current": "0.1.9" }));
        let off = serde_json::to_value(UpdateStatus::plain(Status::Off, "0.1.9")).unwrap();
        assert_eq!(off["status"], "off");
        let found = UpdateStatus {
            status: Status::Available,
            current: "0.1.9".into(),
            version: Some("0.2.0".into()),
            date: Some("2026-12-04T15:00:00+00:00".into()),
            notes: Some("Updates.".into()),
        };
        let v = serde_json::to_value(found).unwrap();
        assert_eq!((v["status"].as_str(), v["version"].as_str(), v["notes"].as_str()), (Some("available"), Some("0.2.0"), Some("Updates.")));
    }

    #[test]
    fn only_the_release_mark_turns_updates_on() {
        assert!(published(Some("1")));
        for own in [None, Some(""), Some("0"), Some("true"), Some("11"), Some(" 1")] {
            assert!(!published(own), "{own:?}");
        }
    }

    #[test]
    fn progress_is_a_whole_percent() {
        assert_eq!(percent(0, Some(200)), Some(0));
        assert_eq!(percent(101, Some(200)), Some(50));
        assert_eq!(percent(250, Some(200)), Some(100));
        assert_eq!(percent(10, None), None);
        assert_eq!(percent(10, Some(0)), None);
    }

    #[test]
    fn dates_must_be_rfc3339() {
        assert_eq!(rfc3339("2026-12-04T15:00:00Z").as_deref(), Some("2026-12-04T15:00:00+00:00"));
        assert_eq!(rfc3339("next Tuesday"), None);
    }

    #[test]
    fn notes_are_plain_and_short() {
        assert_eq!(plain_text("  \r\n "), None);
        assert_eq!(plain_text("Line one\r\nLine\ttwo\u{7}").as_deref(), Some("Line one\nLine two"));
        let long = "word ".repeat(1000);
        let cut = plain_text(&long).unwrap();
        assert!(cut.chars().count() <= NOTES_MAX + 1);
        assert!(cut.ends_with("word…"));
    }
}
