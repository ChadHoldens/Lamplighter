//! Runs a fixed script on a server over SSH: `ssh <alias> bash -s` with the script on stdin.
//! Nothing typed in the window is ever put into a script, and the alias is checked against
//! hosts.conf (and a strict pattern) before it reaches ssh's argument list.

use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

fn ssh(alias: &str, connect_timeout: u32) -> Command {
    let mut cmd = Command::new("/usr/bin/ssh");
    cmd.args([
        "-o", "BatchMode=yes",
        "-o", &format!("ConnectTimeout={connect_timeout}"),
        "-o", "ControlMaster=no",
        "-o", "ServerAliveInterval=5",
        "-o", "ServerAliveCountMax=2",
        "-T",
        alias,
        "bash -s",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    cmd
}

/// Runs `script` and collects its output.
pub async fn capture(alias: &str, script: &str, timeout: Duration) -> std::io::Result<Output> {
    let mut child = ssh(alias, 10).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(script.as_bytes()).await?;
    }
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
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
pub async fn stream(alias: &str, script: &str, timeout: Duration, mut on_line: impl FnMut(String)) -> std::io::Result<(Option<i32>, bool)> {
    let mut child = ssh(alias, 15).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(script.as_bytes()).await?;
    }
    let mut out = BufReader::new(child.stdout.take().expect("piped")).lines();
    let mut err = BufReader::new(child.stderr.take().expect("piped")).lines();

    let work = async {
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
        child.wait().await
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(status) => Ok((status?.code(), false)),
        Err(_) => Ok((None, true)),
    }
}
