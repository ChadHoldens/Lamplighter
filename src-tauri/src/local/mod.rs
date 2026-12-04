//! The Local tab: your own SSH servers from ~/.ssh/hosts.conf, checked and maintained over SSH
//! with your own keys. Only compiled into builds made with `--features local`, so a colleague's
//! build has no SSH code at all.

mod actions;
mod activity;
pub mod hosts;
mod probe;
mod ssh;
mod upcheck;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex;

use crate::error::{AppError, ErrorKind};
use actions::Action;
use hosts::Server;
use probe::Health;

/// Servers with an action running, so two can't overlap on one server.
#[derive(Default)]
pub struct Running(Mutex<HashSet<String>>);

/// The latest WordPress release, fetched at most every six hours.
#[derive(Default)]
pub struct WordPressLatest(Mutex<Option<(String, Instant)>>);

/// The latest WP-CLI release: kept six hours, or half an hour when GitHub didn't answer.
#[derive(Default)]
pub struct WpCliLatest(Mutex<Option<(Option<String>, Instant)>>);

/// Only names listed in hosts.conf reach ssh, whatever the page sends.
fn known_server(alias: &str) -> Result<Server, AppError> {
    if !hosts::valid_alias(alias) {
        return Err(AppError::new(ErrorKind::InvalidRequest, "local: bad alias"));
    }
    hosts::load()
        .map_err(|e| AppError::new(ErrorKind::NoHostsFile, e))?
        .into_iter()
        .find(|s| s.alias == alias)
        .ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "local: alias isn't in hosts.conf"))
}

#[tauri::command]
pub async fn local_servers() -> Result<Vec<Server>, AppError> {
    hosts::load().map_err(|e| AppError::new(ErrorKind::NoHostsFile, e))
}

async fn wordpress_latest(cache: &WordPressLatest) -> Option<String> {
    let mut slot = cache.0.lock().await;
    if let Some((v, at)) = slot.as_ref() {
        if at.elapsed() < Duration::from_secs(6 * 3600) {
            return Some(v.clone());
        }
    }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).user_agent("Lamplighter/1.0").build().ok()?;
    let v: serde_json::Value = client.get("https://api.wordpress.org/core/version-check/1.7/").send().await.ok()?.json().await.ok()?;
    let latest = v["offers"][0]["current"].as_str().or(v["offers"][0]["version"].as_str())?.to_string();
    *slot = Some((latest.clone(), Instant::now()));
    Some(latest)
}

/// "2.12.0" from GitHub's public releases API, as Lamplighter for Mac reads it. Nothing about
/// your servers is sent.
async fn wpcli_latest(cache: &WpCliLatest) -> Option<String> {
    let mut slot = cache.0.lock().await;
    if let Some((v, at)) = slot.as_ref() {
        let keep = if v.is_some() { 6 * 3600 } else { 1800 };
        if at.elapsed() < Duration::from_secs(keep) {
            return v.clone();
        }
    }
    let fetch = async {
        let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).user_agent("Lamplighter/1.0").build().ok()?;
        let resp = client.get("https://api.github.com/repos/wp-cli/wp-cli/releases/latest").header("Accept", "application/vnd.github+json").send().await.ok()?;
        let v: serde_json::Value = resp.error_for_status().ok()?.json().await.ok()?;
        let tag = v["tag_name"].as_str()?;
        let version = tag.strip_prefix('v').unwrap_or(tag);
        let plain = !version.is_empty() && version.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
        plain.then(|| version.to_string())
    };
    let latest = fetch.await;
    *slot = Some((latest.clone(), Instant::now()));
    latest
}

/// Checks one server: the read-only script over SSH, then its websites from this computer.
#[tauri::command]
pub async fn local_check(alias: String, wp: State<'_, WordPressLatest>, cli: State<'_, WpCliLatest>) -> Result<Health, AppError> {
    let server = known_server(&alias)?;
    let out = ssh::capture(&server.alias, probe::SCRIPT, Duration::from_secs(90))
        .await
        .map_err(|e| AppError::new(ErrorKind::Unexpected, format!("couldn't start ssh: {e}")))?;
    let mut health = probe::parse(&out.stdout, &out.stderr, out.timed_out, Utc::now());
    if health.error.is_none() {
        let domains = probe::domains(&health);
        let (checks, latest, cli_latest) = tokio::join!(upcheck::check_all(domains), wordpress_latest(&wp), wpcli_latest(&cli));
        probe::apply_extras(&mut health, checks, latest, cli_latest);
    }
    eprintln!("[lamplighter] checked {}: {:?}, {} issue(s)", server.alias, health.level, health.issues.len());
    // Debug builds only: how much the parser read (counts, no names or addresses).
    #[cfg(debug_assertions)]
    eprintln!(
        "[lamplighter]   read: os={} uptime={} updates={}/{} fs={} mem={} php={} web={} vhosts={} certs={} websites={} wp={} failed={} containers={} pm2={} reboot={}",
        !health.os.is_empty(),
        health.uptime_seconds.is_some(),
        health.updates,
        health.security_updates,
        health.filesystems.len(),
        health.memory.is_some(),
        health.php.len(),
        health.web.len(),
        health.vhosts.len(),
        health.certificates.len(),
        health.websites.len(),
        health.wordpress.len(),
        health.failed_units.len(),
        health.containers.len(),
        health.pm2.len(),
        health.reboot
    );
    Ok(health)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutputEvent<'a> {
    alias: &'a str,
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub ok: bool,
    /// "Finished" or "Restarted", or why it failed.
    pub summary: String,
    /// What it did, from its output: "System update completed (12 packages)".
    pub detail: Option<String>,
    /// After Update WordPress: paid plugins or themes whose updates need a licence.
    pub licence: Option<String>,
}

/// Runs a maintenance action, streaming its output to the window as `local-output` events, then
/// saves the output and the result to ~/Library/Logs/Lamplighter (shared with Lamplighter for Mac).
/// The window asks for confirmation first, with the same wording as Lamplighter for Mac.
#[tauri::command]
pub async fn local_action(app: AppHandle, alias: String, action: String, running: State<'_, Running>) -> Result<ActionResult, AppError> {
    let action = Action::parse(&action).ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "local_action: unknown action"))?;
    let server = known_server(&alias)?;
    if !running.0.lock().await.insert(server.alias.clone()) {
        return Err(AppError::new(ErrorKind::Busy, format!("{} already has an action running", server.alias)));
    }
    let log = std::sync::Mutex::new(String::new());
    let emit = |text: String| {
        if let Ok(mut l) = log.lock() {
            l.push_str(&text);
            l.push('\n');
        }
        let _ = app.emit("local-output", OutputEvent { alias: &server.alias, text });
    };
    eprintln!("[lamplighter] {} started on {}", action.name(), server.alias);
    let started = Instant::now();
    let started_at = Utc::now();
    let result = ssh::stream(&server.alias, &action.script(), action.timeout(), &emit).await;
    let rebooting = || log.lock().map(|l| l.contains("Rebooting")).unwrap_or(false);

    let (ok, reason) = match result {
        Err(e) => (false, format!("Couldn't start ssh: {e}")),
        Ok((_, true)) => (false, "Timed out".to_string()),
        // The connection often drops as the server goes down, so 255 counts once it said so.
        Ok((Some(0 | 255), false)) if action == Action::Reboot && rebooting() => wait_for_reboot(&server.alias, started, &emit).await,
        Ok((Some(0), false)) => (true, String::new()),
        Ok((code, false)) => (false, actions::failure_reason(action, code, &log.lock().map(|l| l.clone()).unwrap_or_default())),
    };
    let text = log.lock().map(|l| l.clone()).unwrap_or_default();
    let outcome = ActionResult {
        ok,
        summary: if !ok { reason.clone() } else if action == Action::Reboot { "Restarted".into() } else { "Finished".into() },
        detail: if ok { actions::summary_line(action, &text) } else { None },
        licence: if ok { actions::licence_note(action, &text) } else { None },
    };
    let status = activity::status_text(action, ok, &reason);
    let alias_for_log = server.alias.clone();
    let _ = tokio::task::spawn_blocking(move || activity::record(&alias_for_log, action, started_at, &text, &status)).await;
    running.0.lock().await.remove(&server.alias);
    eprintln!("[lamplighter] {} on {}: {}", action.name(), server.alias, outcome.summary);
    Ok(outcome)
}

/// After a reboot, waits until the server answers with an uptime that started after the reboot.
async fn wait_for_reboot(alias: &str, started: Instant, emit: &impl Fn(String)) -> (bool, String) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    while started.elapsed() < Duration::from_secs(600) {
        let elapsed = started.elapsed().as_secs() as i64;
        if let Ok(out) = ssh::capture(alias, probe::SCRIPT, Duration::from_secs(60)).await {
            let h = probe::parse(&out.stdout, &out.stderr, out.timed_out, Utc::now());
            if h.error.is_none() && h.uptime_seconds.is_some_and(|up| up < elapsed + 30) {
                emit(format!("Back online after {elapsed} seconds."));
                return (true, String::new());
            }
        }
        emit(format!("Still waiting ({elapsed}s)…"));
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
    (false, "Didn't come back within 10 minutes".into())
}

/// A server's last few runs from ~/Library/Logs/Lamplighter, either app's, newest first.
#[tauri::command]
pub async fn local_activity(alias: String) -> Result<Vec<activity::Entry>, AppError> {
    let server = known_server(&alias)?;
    Ok(tokio::task::spawn_blocking(move || activity::recent(&server.alias, 6)).await.unwrap_or_default())
}

/// Opens one run's saved output in the Mac's default app for logs. Only file names this app
/// writes are accepted, and only inside the log folder.
#[tauri::command]
pub fn local_open_log(app: AppHandle, file: String) -> Result<(), AppError> {
    if !activity::valid_file(&file) {
        return Err(AppError::new(ErrorKind::InvalidRequest, "local_open_log: not a run log"));
    }
    let path = activity::dir().map(|d| d.join(&file)).filter(|p| p.is_file()).ok_or_else(|| AppError::new(ErrorKind::InvalidRequest, "local_open_log: no such log"))?;
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| AppError::new(ErrorKind::Unexpected, e))
}

/// Shows the log folder in Finder.
#[tauri::command]
pub fn local_show_logs(app: AppHandle) -> Result<(), AppError> {
    let dir = activity::dir().ok_or_else(|| AppError::new(ErrorKind::Unexpected, "no home folder"))?;
    std::fs::create_dir_all(&dir).map_err(|e| AppError::new(ErrorKind::Unexpected, e))?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| AppError::new(ErrorKind::Unexpected, e))
}

/// Opens a new Ghostty tab running `s <alias>` (Lamplighter for Mac's connect, auto-reconnect included).
#[tauri::command]
pub async fn local_connect(alias: String) -> Result<(), AppError> {
    let server = known_server(&alias)?;
    if !cfg!(target_os = "macos") {
        return Err(AppError::new(ErrorKind::InvalidRequest, "local_connect: Ghostty connect is Mac only"));
    }
    // The alias passed `valid_alias`, so it has no quotes, backslashes or spaces to escape.
    let script = format!(
        "tell application \"Ghostty\"\n  activate\n  set cfg to new surface configuration\n  set initial input of cfg to \"s {}\\n\"\n  if (count of windows) > 0 then\n    new tab in front window with configuration cfg\n  else\n    new window with configuration cfg\n  end if\nend tell",
        server.alias
    );
    let out = tokio::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .await
        .map_err(|e| AppError::new(ErrorKind::Unexpected, e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(AppError::new(ErrorKind::GhosttyBlocked, String::from_utf8_lossy(&out.stderr)))
    }
}
