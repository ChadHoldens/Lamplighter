//! Runs a fixed script on a server over SSH: `ssh <alias> bash -s` with the script on stdin.
//! Nothing typed in the window is ever put into a script, and the alias is checked against
//! hosts.conf (and a strict pattern) before it reaches ssh's argument list. No shell runs ssh,
//! on either OS, so nothing here is quoted for one.

use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};

use super::platform::{self, Os};

pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// ssh's arguments for `alias`. BatchMode means a login that would need typing (a passphrase,
/// a new fingerprint) fails at once instead of waiting. Windows' OpenSSH can't share connections,
/// so there it doesn't look for one either.
pub fn args(os: Os, alias: &str, connect_timeout: u32) -> Vec<String> {
    let mut a: Vec<String> = ["-o", "BatchMode=yes", "-o"].map(String::from).to_vec();
    a.push(format!("ConnectTimeout={connect_timeout}"));
    a.extend(["-o", "ControlMaster=no"].map(String::from));
    if os == Os::Windows {
        a.extend(["-o", "ControlPath=none"].map(String::from));
    }
    a.extend(["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=2", "-T", alias, "bash -s"].map(String::from));
    a
}

/// The script as the server's bash needs it: a Windows checkout can give the embedded scripts
/// CRLF line endings, and bash fails on the `\r`.
pub fn unix_text(script: &str) -> String {
    script.replace('\r', "")
}

fn ssh(alias: &str, connect_timeout: u32) -> Command {
    let mut cmd = Command::new(platform::ssh_path());
    cmd.args(args(Os::CURRENT, alias, connect_timeout));
    piped(&mut cmd);
    platform::hide_console(&mut cmd);
    cmd
}

fn piped(cmd: &mut Command) {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
}

/// Sends the script, then closes stdin so bash knows it has all of it. This runs alongside
/// reading the output and inside the timeout: Windows' pipes hold only 4 KB, so the write can
/// wait on the server, and a server that stalls mid-login mustn't hold a check forever. A
/// connection that fails before reading it all just ends the write; stderr says why.
async fn feed(stdin: Option<ChildStdin>, script: String) {
    if let Some(mut stdin) = stdin {
        let _ = stdin.write_all(script.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
}

/// Runs `script` and collects its output.
pub async fn capture(alias: &str, script: &str, timeout: Duration) -> std::io::Result<Output> {
    run_capture(ssh(alias, 10), script, timeout).await
}

async fn run_capture(mut cmd: Command, script: &str, timeout: Duration) -> std::io::Result<Output> {
    let mut child = cmd.spawn()?;
    let stdin = child.stdin.take();
    let work = async {
        let (_, out) = tokio::join!(feed(stdin, unix_text(script)), child.wait_with_output());
        out
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(out) => {
            let out = out?;
            Ok(Output {
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                timed_out: false,
            })
        }
        Err(_) => Ok(Output { stdout: String::new(), stderr: String::new(), timed_out: true }),
    }
}

/// Runs `script`, handing each line of output (stdout and stderr together) to `on_line` as it arrives.
/// Returns the exit code (None if it was killed or timed out) and whether it timed out.
pub async fn stream(alias: &str, script: &str, timeout: Duration, on_line: impl FnMut(String)) -> std::io::Result<(Option<i32>, bool)> {
    run_stream(ssh(alias, 15), script, timeout, on_line).await
}

async fn run_stream(mut cmd: Command, script: &str, timeout: Duration, mut on_line: impl FnMut(String)) -> std::io::Result<(Option<i32>, bool)> {
    let mut child = cmd.spawn()?;
    let stdin = child.stdin.take();
    let mut out = BufReader::new(child.stdout.take().expect("piped")).lines();
    let mut err = BufReader::new(child.stderr.take().expect("piped")).lines();

    let work = async {
        let read = async {
            let (mut out_done, mut err_done) = (false, false);
            while !(out_done && err_done) {
                tokio::select! {
                    line = out.next_line(), if !out_done => match line {
                        Ok(Some(l)) => on_line(l),
                        _ => out_done = true,
                    },
                    line = err.next_line(), if !err_done => match line {
                        Ok(Some(l)) => on_line(l),
                        _ => err_done = true,
                    },
                }
            }
        };
        tokio::join!(feed(stdin, unix_text(script)), read);
        child.wait().await
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(status) => Ok((status?.code(), false)),
        Err(_) => Ok((None, true)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_options_on_both_systems_except_connection_sharing() {
        let mac = args(Os::Mac, "shop-1", 10);
        assert_eq!(
            mac,
            ["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ControlMaster=no", "-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=2", "-T", "shop-1", "bash -s"]
        );
        let win = args(Os::Windows, "shop-1", 15);
        assert_eq!(
            win,
            ["-o", "BatchMode=yes", "-o", "ConnectTimeout=15", "-o", "ControlMaster=no", "-o", "ControlPath=none", "-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=2", "-T", "shop-1", "bash -s"]
        );
        // The alias is its own argument, after every option, and the remote command is one argument.
        assert_eq!(win[win.len() - 2], "shop-1");
    }

    #[test]
    fn scripts_reach_bash_with_unix_line_endings() {
        assert_eq!(unix_text("set -o pipefail\r\necho hi\r\n"), "set -o pipefail\necho hi\n");
        assert_eq!(unix_text("echo …\n"), "echo …\n");
    }

    /// `cat` stands in for ssh: it echoes everything back, so the output fills its pipe before
    /// the script is all written. Writing first and reading after would never finish.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_long_script_and_long_output_dont_block_each_other() {
        let script = "echo line\r\n".repeat(200_000); // 2 MB, far more than any pipe holds
        let mut cmd = Command::new("cat");
        piped(&mut cmd);
        let out = run_capture(cmd, &script, Duration::from_secs(20)).await.unwrap();
        assert!(!out.timed_out);
        assert_eq!(out.stdout.len(), "echo line\n".len() * 200_000);

        let mut cmd = Command::new("cat");
        piped(&mut cmd);
        let mut lines = 0;
        let (code, timed_out) = run_stream(cmd, &script, Duration::from_secs(20), |l| {
            assert_eq!(l, "echo line");
            lines += 1;
        })
        .await
        .unwrap();
        assert_eq!((code, timed_out, lines), (Some(0), false, 200_000));
    }

    /// A program that never reads its input and never exits still times out.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_stuck_connection_times_out() {
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        piped(&mut cmd);
        let script = "x".repeat(1_000_000);
        let out = run_capture(cmd, &script, Duration::from_millis(300)).await.unwrap();
        assert!(out.timed_out);
    }
}
