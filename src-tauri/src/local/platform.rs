//! Where things are on a Mac and on Windows: the home folder, ssh, the run logs, and what the
//! window calls the file manager. The pure functions take the OS as an argument, so the tests
//! that run on a Mac cover Windows too.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
}

impl Os {
    pub const CURRENT: Os = if cfg!(windows) { Os::Windows } else { Os::Mac };
}

/// The home folder ssh uses: on Windows the profile folder (C:\Users\<name>), never HOME, which
/// Windows doesn't normally set; on a Mac, HOME.
pub fn home() -> Option<PathBuf> {
    dirs::home_dir()
}

/// Where ssh is, by known location rather than PATH: Finder starts apps with a bare PATH, and on
/// Windows another ssh on PATH (Git's, Cygwin's) has its own agent and settings. Apple's ssh
/// understands the Mac-only `UseKeychain`; Windows' OpenSSH Client reads %USERPROFILE%\.ssh.
pub fn ssh_program(os: Os, system_root: Option<&str>) -> String {
    match os {
        Os::Mac => "/usr/bin/ssh".into(),
        Os::Windows => system32(system_root, r"OpenSSH\ssh.exe"),
    }
}

/// A program in Windows' System32 folder, from %SystemRoot% (C:\Windows when that's unset).
pub fn system32(system_root: Option<&str>, program: &str) -> String {
    let root = system_root.map(|r| r.trim_end_matches('\\')).filter(|r| !r.is_empty()).unwrap_or(r"C:\Windows");
    format!(r"{root}\System32\{program}")
}

pub fn system_root() -> Option<String> {
    std::env::var("SystemRoot").ok()
}

/// This computer's ssh.
pub fn ssh_path() -> PathBuf {
    PathBuf::from(ssh_program(Os::CURRENT, system_root().as_deref()))
}

/// hosts.conf as the window names it, without the person's user name.
pub fn hosts_display(os: Os) -> &'static str {
    match os {
        Os::Mac => "~/.ssh/hosts.conf",
        Os::Windows => r"%USERPROFILE%\.ssh\hosts.conf",
    }
}

pub fn file_manager(os: Os) -> &'static str {
    match os {
        Os::Mac => "Finder",
        Os::Windows => "File Explorer",
    }
}

/// The run logs. On a Mac, ~/Library/Logs/Lamplighter, shared with Lamplighter for Mac. On
/// Windows, Tauri's log folder, %LOCALAPPDATA%\ca.charlienco.lamplighter.desktop\logs: outside
/// the install folder, so updating or uninstalling Lamplighter keeps them.
pub fn log_dir(app: &AppHandle) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library").join("Logs").join("Lamplighter"))
    } else {
        app.path().app_log_dir().ok()
    }
}

/// Windows: runs a console program (ssh.exe, cmd.exe) without a console window flashing up.
pub fn hide_console(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let _ = cmd;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_is_in_the_known_place() {
        assert_eq!(ssh_program(Os::Mac, None), "/usr/bin/ssh");
        assert_eq!(ssh_program(Os::Windows, Some(r"C:\WINDOWS")), r"C:\WINDOWS\System32\OpenSSH\ssh.exe");
        assert_eq!(ssh_program(Os::Windows, Some(r"D:\Win\")), r"D:\Win\System32\OpenSSH\ssh.exe");
        assert_eq!(ssh_program(Os::Windows, None), r"C:\Windows\System32\OpenSSH\ssh.exe");
        assert_eq!(ssh_program(Os::Windows, Some("")), r"C:\Windows\System32\OpenSSH\ssh.exe");
        assert_eq!(system32(Some(r"C:\Windows"), "cmd.exe"), r"C:\Windows\System32\cmd.exe");
    }

    #[test]
    fn names_for_each_os() {
        assert_eq!(hosts_display(Os::Windows), r"%USERPROFILE%\.ssh\hosts.conf");
        assert_eq!(hosts_display(Os::Mac), "~/.ssh/hosts.conf");
        assert_eq!(file_manager(Os::Windows), "File Explorer");
        assert_eq!(file_manager(Os::Mac), "Finder");
    }

    #[test]
    fn home_is_found() {
        assert!(home().is_some_and(|h| h.is_absolute()));
    }

    /// The ssh that Windows' OpenSSH Client installs, run the way the checks run it. GitHub's
    /// Windows runners have it.
    #[cfg(windows)]
    #[tokio::test]
    async fn windows_ssh_runs_without_a_window() {
        let mut cmd = tokio::process::Command::new(ssh_path());
        cmd.arg("-V").stdin(std::process::Stdio::null());
        hide_console(&mut cmd);
        let out = cmd.output().await.expect("ssh.exe runs");
        let text = String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("OpenSSH"), "{text}");
    }
}
