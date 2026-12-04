//! The SSH button: opens `ssh <alias>` in the terminal chosen in Settings. On a Mac that's
//! Ghostty, iTerm2 or Terminal, through AppleScript; on Windows, a Windows Terminal tab or a
//! console window of its own. The alias has passed `valid_alias` (letters, digits, dots, dashes
//! and underscores), so nothing in it means anything to AppleScript, wt.exe or cmd.exe.

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use tokio::process::Command;

use super::hosts;
use super::platform::{self, Os};
use crate::error::{AppError, ErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)] // the apps' own names: Terminal, Windows Terminal
pub enum Terminal {
    Ghostty,
    ITerm,
    MacTerminal,
    WindowsTerminal,
    Console,
}

/// In order of preference: the first one installed is the default.
const ALL: [Terminal; 5] = [Terminal::Ghostty, Terminal::ITerm, Terminal::MacTerminal, Terminal::WindowsTerminal, Terminal::Console];

impl Terminal {
    pub fn id(self) -> &'static str {
        match self {
            Self::Ghostty => "ghostty",
            Self::ITerm => "iterm",
            Self::MacTerminal => "terminal",
            Self::WindowsTerminal => "windowsTerminal",
            Self::Console => "console",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Ghostty => "Ghostty",
            Self::ITerm => "iTerm2",
            Self::MacTerminal => "Terminal",
            Self::WindowsTerminal => "Windows Terminal",
            Self::Console => "Console window",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        ALL.into_iter().find(|t| t.id() == id)
    }

    fn os(self) -> Os {
        match self {
            Self::Ghostty | Self::ITerm | Self::MacTerminal => Os::Mac,
            Self::WindowsTerminal | Self::Console => Os::Windows,
        }
    }
}

/// One choice for Settings.
#[derive(Debug, Serialize, PartialEq)]
pub struct Choice {
    pub id: &'static str,
    pub name: &'static str,
}

/// The terminals on this computer, the default first. Terminal (Mac) and a console window
/// (Windows) are always there.
pub fn installed() -> Vec<Terminal> {
    ALL.into_iter().filter(|t| t.os() == Os::CURRENT && is_installed(*t)).collect()
}

pub fn choices() -> Vec<Choice> {
    installed().into_iter().map(|t| Choice { id: t.id(), name: t.name() }).collect()
}

fn is_installed(t: Terminal) -> bool {
    match t {
        Terminal::MacTerminal | Terminal::Console => true,
        Terminal::Ghostty => mac_app("Ghostty.app"),
        Terminal::ITerm => mac_app("iTerm.app"),
        Terminal::WindowsTerminal => windows_terminal().is_some(),
    }
}

fn mac_app(bundle: &str) -> bool {
    let mut places = vec![PathBuf::from("/Applications")];
    places.extend(platform::home().map(|h| h.join("Applications")));
    places.iter().any(|d| d.join(bundle).is_dir())
}

/// wt.exe, the alias Windows Terminal puts in %LOCALAPPDATA%\Microsoft\WindowsApps. It's a link
/// that Windows resolves when it starts it, so this looks at the link itself.
fn windows_terminal() -> Option<PathBuf> {
    let p = dirs::data_local_dir()?.join("Microsoft").join("WindowsApps").join("wt.exe");
    std::fs::symlink_metadata(&p).is_ok().then_some(p)
}

/// The terminal to use: the one chosen in Settings while it's installed, otherwise the default.
pub fn pick(wanted: Option<Terminal>) -> Option<Terminal> {
    let list = installed();
    wanted.filter(|w| list.contains(w)).or_else(|| list.first().copied())
}

/// What a Mac terminal is told: a new tab or window, typing `ssh <alias>` into your shell, so
/// your own PATH and shell settings apply and you're back at a prompt when ssh ends.
pub fn applescript(t: Terminal, alias: &str) -> Option<String> {
    let command = format!("ssh {alias}");
    Some(match t {
        Terminal::Ghostty => format!(
            "tell application \"Ghostty\"\n  activate\n  set cfg to new surface configuration\n  set initial input of cfg to \"{command}\\n\"\n  if (count of windows) > 0 then\n    new tab in front window with configuration cfg\n  else\n    new window with configuration cfg\n  end if\nend tell"
        ),
        Terminal::ITerm => format!(
            "tell application \"iTerm\"\n  activate\n  if (count of windows) > 0 then\n    tell current window to create tab with default profile\n  else\n    create window with default profile\n  end if\n  tell current session of current window to write text \"{command}\"\nend tell"
        ),
        // Started from cold, Terminal opens a window of its own: use that one instead of a second.
        Terminal::MacTerminal => format!(
            "set wasRunning to application \"Terminal\" is running\ntell application \"Terminal\"\n  if wasRunning then\n    do script \"{command}\"\n  else\n    try\n      do script \"{command}\" in window 1\n    on error\n      do script \"{command}\"\n    end try\n  end if\n  activate\nend tell"
        ),
        Terminal::WindowsTerminal | Terminal::Console => return None,
    })
}

/// wt.exe's arguments: a new tab in the Windows Terminal window you used last (or a new window),
/// titled with the server's name, running ssh itself.
pub fn windows_terminal_args(ssh: &str, alias: &str) -> Vec<String> {
    ["-w", "0", "new-tab", "--title", alias, ssh, alias].map(String::from).to_vec()
}

/// cmd.exe's command line for ssh in a console window of its own (which Windows 11 shows in its
/// default terminal app). cmd doesn't parse arguments the way other programs do, so this is
/// built by hand, and only when ssh's path has nothing cmd treats specially.
pub fn console_command_line(ssh: &str, alias: &str) -> Option<String> {
    let plain = !ssh.is_empty() && ssh.chars().all(|c| c.is_ascii_alphanumeric() || " :\\._-".contains(c));
    (plain && hosts::valid_alias(alias)).then(|| format!("/d /c start \"{alias}\" \"{ssh}\" {alias}"))
}

fn blocked(t: Terminal, detail: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorKind::TerminalBlocked, format!("{}: {detail}", t.name()))
}

/// Opens `ssh <alias>` in `t`. The alias must have passed `valid_alias`.
pub async fn open(t: Terminal, alias: &str) -> Result<(), AppError> {
    if !hosts::valid_alias(alias) {
        return Err(AppError::new(ErrorKind::InvalidRequest, "terminal: bad alias"));
    }
    let mut cmd = match t {
        Terminal::Ghostty | Terminal::ITerm | Terminal::MacTerminal => {
            let script = applescript(t, alias).ok_or_else(|| blocked(t, "no script"))?;
            let out = Command::new("/usr/bin/osascript").args(["-e", &script]).output().await.map_err(|e| blocked(t, e))?;
            // Not allowed to control it (Automation, in System Settings), or it isn't scriptable.
            return if out.status.success() { Ok(()) } else { Err(blocked(t, String::from_utf8_lossy(&out.stderr).trim())) };
        }
        Terminal::WindowsTerminal => {
            let wt = windows_terminal().ok_or_else(|| blocked(t, "wt.exe isn't installed"))?;
            let mut cmd = Command::new(wt);
            cmd.args(windows_terminal_args(&platform::ssh_path().to_string_lossy(), alias));
            cmd
        }
        Terminal::Console => {
            let line = console_command_line(&platform::ssh_path().to_string_lossy(), alias).ok_or_else(|| blocked(t, "ssh's path has characters cmd treats specially"))?;
            #[allow(unused_mut)] // raw_arg is Windows only
            let mut cmd = Command::new(platform::system32(platform::system_root().as_deref(), "cmd.exe"));
            #[cfg(windows)]
            cmd.raw_arg(line);
            #[cfg(not(windows))]
            let _ = line;
            cmd
        }
    };
    // Both hand ssh to a window of its own and exit at once; only they would flash a console.
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    platform::hide_console(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| blocked(t, e))?;
    match tokio::time::timeout(Duration::from_secs(15), child.wait()).await {
        Ok(Ok(status)) if !status.success() => Err(blocked(t, status)),
        Ok(Err(e)) => Err(blocked(t, e)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        for t in ALL {
            assert_eq!(Terminal::parse(t.id()), Some(t));
        }
        assert_eq!(Terminal::parse("bash -c x"), None);
    }

    #[test]
    fn this_computer_offers_its_own_terminals() {
        let list = installed();
        assert!(!list.is_empty());
        assert!(list.iter().all(|t| t.os() == Os::CURRENT));
        let always = if Os::CURRENT == Os::Mac { Terminal::MacTerminal } else { Terminal::Console };
        assert!(list.contains(&always));
        // A choice from the other OS, or none, falls back to the default.
        let other = if Os::CURRENT == Os::Mac { Terminal::Console } else { Terminal::MacTerminal };
        assert_eq!(pick(Some(other)), list.first().copied());
        assert_eq!(pick(None), list.first().copied());
        assert_eq!(pick(Some(always)), Some(always));
    }

    #[test]
    fn mac_terminals_type_ssh_and_the_name() {
        let ghostty = applescript(Terminal::Ghostty, "shop-1").unwrap();
        assert!(ghostty.contains("tell application \"Ghostty\""));
        assert!(ghostty.contains("set initial input of cfg to \"ssh shop-1\\n\""));
        assert!(applescript(Terminal::ITerm, "shop-1").unwrap().contains("write text \"ssh shop-1\""));
        let terminal = applescript(Terminal::MacTerminal, "shop-1").unwrap();
        assert_eq!(terminal.matches("do script \"ssh shop-1\"").count(), 3);
        assert_eq!(applescript(Terminal::Console, "shop-1"), None);
    }

    /// The scripts compile: osacompile checks them against each app's dictionary, without
    /// running them. Only for the apps this Mac has.
    #[cfg(target_os = "macos")]
    #[test]
    fn mac_scripts_compile() {
        let out_dir = std::env::temp_dir();
        for t in installed() {
            let script = applescript(t, "shop-1").unwrap();
            let out = out_dir.join(format!("lamplighter-{}-{}.scpt", t.id(), uuid::Uuid::new_v4().simple()));
            let status = std::process::Command::new("/usr/bin/osacompile").args(["-e", &script, "-o"]).arg(&out).output().unwrap();
            let _ = std::fs::remove_file(&out);
            assert!(status.status.success(), "{}: {}", t.name(), String::from_utf8_lossy(&status.stderr));
        }
    }

    #[test]
    fn windows_terminal_opens_a_tab_running_ssh() {
        let ssh = r"C:\WINDOWS\System32\OpenSSH\ssh.exe";
        assert_eq!(windows_terminal_args(ssh, "shop-1"), ["-w", "0", "new-tab", "--title", "shop-1", ssh, "shop-1"]);
    }

    #[test]
    fn console_window_command_line() {
        let ssh = r"C:\WINDOWS\System32\OpenSSH\ssh.exe";
        assert_eq!(console_command_line(ssh, "web-01.prod").as_deref(), Some(r#"/d /c start "web-01.prod" "C:\WINDOWS\System32\OpenSSH\ssh.exe" web-01.prod"#));
        assert_eq!(console_command_line(r"C:\Win&calc\ssh.exe", "shop-1"), None);
        assert_eq!(console_command_line(r#"C:\"x"\ssh.exe"#, "shop-1"), None);
        assert_eq!(console_command_line(ssh, "a&b"), None);
        assert_eq!(console_command_line("", "shop-1"), None);
    }
}
