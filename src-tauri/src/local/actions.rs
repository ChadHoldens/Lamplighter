//! Maintenance commands for a server, unchanged from Lamplighter for Mac. The scripts are fixed
//! text sent over SSH; nothing the user types is ever inserted into them.

use std::time::Duration;

const PRELUDE: &str = include_str!("scripts/prelude.sh");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Refresh,
    Update,
    UpdateWordPress,
    UpdateWpCli,
    RestartPhp,
    Reboot,
}

impl Action {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "refresh" => Self::Refresh,
            "update" => Self::Update,
            "updateWordPress" => Self::UpdateWordPress,
            "updateWpCli" => Self::UpdateWpCli,
            "restartPhp" => Self::RestartPhp,
            "reboot" => Self::Reboot,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Refresh => "refresh",
            Self::Update => "update",
            Self::UpdateWordPress => "updateWordPress",
            Self::UpdateWpCli => "updateWpCli",
            Self::RestartPhp => "restartPhp",
            Self::Reboot => "reboot",
        }
    }

    fn body(self) -> &'static str {
        match self {
            Self::Refresh => include_str!("scripts/refresh.sh"),
            Self::Update => include_str!("scripts/update.sh"),
            Self::UpdateWordPress => include_str!("scripts/update_wordpress.sh"),
            Self::UpdateWpCli => include_str!("scripts/update_wpcli.sh"),
            Self::RestartPhp => include_str!("scripts/restart_php.sh"),
            Self::Reboot => include_str!("scripts/reboot.sh"),
        }
    }

    pub fn script(self) -> String {
        format!("{PRELUDE}\n{}\n", self.body())
    }

    /// Lamplighter for Mac's name for it, used in log file names so both apps' logs match.
    pub fn mac_name(self) -> &'static str {
        match self {
            Self::Refresh => "refresh",
            Self::Update => "update",
            Self::UpdateWordPress => "updateWordPress",
            Self::UpdateWpCli => "updateWPCLI",
            Self::RestartPhp => "restartPHP",
            Self::Reboot => "reboot",
        }
    }

    /// The title both apps use ("Install Updates"), also in actions.log.
    pub fn title(self) -> &'static str {
        match self {
            Self::Refresh => "Refresh Package Lists",
            Self::Update => "Install Updates",
            Self::UpdateWordPress => "Update WordPress",
            Self::UpdateWpCli => "Update WP-CLI",
            Self::RestartPhp => "Restart PHP-FPM",
            Self::Reboot => "Restart Server",
        }
    }

    pub fn from_title(title: &str) -> Option<Self> {
        ALL.into_iter().find(|a| a.title() == title)
    }

    pub fn timeout(self) -> Duration {
        Duration::from_secs(60 * match self {
            Self::Update => 45,
            Self::UpdateWordPress => 60,
            Self::UpdateWpCli | Self::Refresh => 5,
            Self::RestartPhp | Self::Reboot => 3,
        })
    }
}

pub const ALL: [Action; 6] = [Action::Refresh, Action::Update, Action::UpdateWordPress, Action::UpdateWpCli, Action::RestartPhp, Action::Reboot];

/// One line saying what a finished run did, from the script's own output, as Lamplighter for Mac
/// words it: "System update completed (12 packages)", "WordPress: 3 sites updated".
pub fn summary_line(action: Action, log: &str) -> Option<String> {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    match action {
        Action::Update => {
            let line = lines.iter().find(|l| l.contains("upgraded,") && l.contains("newly installed"))?;
            let n: u32 = line.split_whitespace().next()?.parse().ok()?;
            Some(match n {
                0 => "Updates checked, nothing to install".to_string(),
                1 => "System update completed (1 package)".to_string(),
                n => format!("System update completed ({n} packages)"),
            })
        }
        Action::UpdateWpCli => lines.iter().rev().find(|l| l.starts_with("WP-CLI")).map(|l| l.to_string()),
        Action::UpdateWordPress => lines.iter().rev().find(|l| l.starts_with("WordPress:") || l.starts_with("No WordPress")).map(|l| l.to_string()),
        Action::Refresh => lines.iter().rev().find(|l| l.contains("updates available")).map(|l| l.to_string()),
        Action::Reboot => lines.iter().rev().find(|l| l.starts_with("Back online")).map(|l| l.to_string()),
        Action::RestartPhp => Some("Every running PHP pool came back up.".to_string()),
    }
}

/// Paid plugins or themes whose updates need a licence, e.g. "breakdance (site-a, site-b)".
pub fn licence_note(action: Action, log: &str) -> Option<String> {
    if action != Action::UpdateWordPress {
        return None;
    }
    let prefix = "Needs a licence:";
    log.lines().rev().find_map(|l| l.trim().strip_prefix(prefix)).map(|rest| rest.trim().to_string()).filter(|n| !n.is_empty())
}

/// Why a run failed, in plain words (Lamplighter for Mac's reasons, plus the exit codes the scripts use).
pub fn failure_reason(action: Action, code: Option<i32>, log: &str) -> String {
    if log.contains("a password is required") || log.contains("a terminal is required") {
        return "This user needs passwordless sudo".into();
    }
    if log.contains("Could not get lock") {
        return "Another update was already running; try again shortly".into();
    }
    match (action, code) {
        (_, Some(255)) => "Couldn't connect".into(),
        (Action::UpdateWpCli, Some(3)) => log.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Not available on this server").to_string(),
        (Action::UpdateWordPress, Some(3)) => "WP-CLI isn't installed on this server".into(),
        (Action::UpdateWordPress, Some(4)) => "A site stopped loading after the update; backups are in ~/wp-backups".into(),
        (Action::UpdateWordPress, _) if log.lines().any(|l| l.trim_start().starts_with("WordPress:")) => {
            log.lines().rev().map(str::trim).find(|l| l.starts_with("WordPress:")).unwrap_or_default().to_string()
        }
        (_, Some(3)) => "This server doesn't use apt".into(),
        (_, code) => format!("Stopped with an error (exit {})", code.map_or("?".into(), |c| c.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_its_script() {
        for a in [Action::Refresh, Action::Update, Action::UpdateWordPress, Action::UpdateWpCli, Action::RestartPhp, Action::Reboot] {
            assert_eq!(Action::parse(a.name()), Some(a));
            let s = a.script();
            assert!(s.starts_with("set -o pipefail"), "{a:?}");
            assert!(s.contains("APT="), "{a:?} gets the prelude");
        }
        assert!(Action::Update.script().contains("--force-confold"));
        for a in ALL {
            assert_eq!(Action::from_title(a.title()), Some(a));
        }
        assert_eq!(Action::UpdateWpCli.mac_name(), "updateWPCLI");
        assert!(Action::Reboot.script().contains("systemctl reboot"));
        assert_eq!(Action::parse("rm -rf"), None);
    }

    #[test]
    fn summaries_come_from_the_output() {
        let apt = "Reading package lists...\n12 upgraded, 0 newly installed, 0 to remove and 0 not upgraded.\nDone.";
        assert_eq!(summary_line(Action::Update, apt).as_deref(), Some("System update completed (12 packages)"));
        assert_eq!(summary_line(Action::Update, "0 upgraded, 0 newly installed, 0 to remove").as_deref(), Some("Updates checked, nothing to install"));
        assert_eq!(summary_line(Action::Update, "nothing useful"), None);
        let wp = "Backing up shop…\nWordPress: 2 sites updated, 1 skipped\nNeeds a licence: breakdance (shop, blog)\n";
        assert_eq!(summary_line(Action::UpdateWordPress, wp).as_deref(), Some("WordPress: 2 sites updated, 1 skipped"));
        assert_eq!(licence_note(Action::UpdateWordPress, wp).as_deref(), Some("breakdance (shop, blog)"));
        assert_eq!(licence_note(Action::Update, wp), None);
        assert_eq!(summary_line(Action::Reboot, "Rebooting now.\nBack online after 48 seconds.").as_deref(), Some("Back online after 48 seconds."));
    }

    #[test]
    fn failures_say_why() {
        assert_eq!(failure_reason(Action::Update, Some(1), "sudo: a password is required"), "This user needs passwordless sudo");
        assert_eq!(failure_reason(Action::Update, Some(100), "E: Could not get lock /var/lib/dpkg/lock-frontend"), "Another update was already running; try again shortly");
        assert_eq!(failure_reason(Action::Refresh, Some(255), ""), "Couldn't connect");
        assert_eq!(failure_reason(Action::UpdateWordPress, Some(3), ""), "WP-CLI isn't installed on this server");
        assert_eq!(failure_reason(Action::UpdateWpCli, Some(3), "Checking…\nWP-CLI here is from a system package; update it with apt\n"), "WP-CLI here is from a system package; update it with apt");
        assert_eq!(failure_reason(Action::RestartPhp, Some(1), ""), "Stopped with an error (exit 1)");
    }
}
