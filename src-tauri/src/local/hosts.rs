//! Reads ~/.ssh/hosts.conf (%USERPROFILE%\.ssh\hosts.conf on Windows), the same file
//! Lamplighter for Mac and the `s` picker use: "## Group" lines, one "Host" block per server,
//! "# desc:" descriptions. Read-only here; edit the file itself (or use Lamplighter for Mac).
//! ssh learns these names from an `Include hosts.conf` line in ~/.ssh/config.

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub alias: String,
    pub summary: String,
    pub group: String,
    pub host_name: String,
    pub user: String,
    pub port: String,
    pub address: String,
}

impl Server {
    fn new(alias: &str, group: &str) -> Self {
        Self { alias: alias.into(), summary: String::new(), group: group.into(), host_name: String::new(), user: String::new(), port: String::new(), address: String::new() }
    }

    fn finish(mut self) -> Self {
        let mut a = if self.user.is_empty() { self.host_name.clone() } else { format!("{}@{}", self.user, self.host_name) };
        if !self.port.is_empty() && self.port != "22" {
            a.push(':');
            a.push_str(&self.port);
        }
        self.address = a;
        self
    }
}

/// The same rule as Lamplighter for Mac: these names go into ssh's argument list.
pub fn valid_alias(s: &str) -> bool {
    let mut chars = s.chars();
    s.len() <= 100
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub fn parse(text: &str) -> Vec<Server> {
    let mut servers = Vec::new();
    let mut group = String::new();
    let mut current: Option<Server> = None;

    // Older Notepad starts UTF-8 files with a byte-order mark, which would hide the first line.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for line in text.lines() {
        let t = line.trim();
        if t == "##" || t.starts_with("## ") {
            servers.extend(current.take().map(Server::finish));
            group = t[2..].trim().to_string();
            continue;
        }
        let parts: Vec<&str> = t.split(|c| c == ' ' || c == '\t' || c == '=').filter(|p| !p.is_empty()).collect();
        let key = parts.first().map(|k| k.to_ascii_lowercase()).unwrap_or_default();
        if key == "host" || key == "match" {
            servers.extend(current.take().map(Server::finish));
            if key == "host" && parts.len() == 2 && valid_alias(parts[1]) {
                current = Some(Server::new(parts[1], &group));
            }
            continue;
        }
        let Some(s) = current.as_mut() else { continue };
        if t.to_ascii_lowercase().starts_with("# desc:") {
            s.summary = t[7..].trim().to_string();
        } else if parts.len() >= 2 {
            let mut value = parts[1..].join(" ");
            if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
                value = value[1..value.len() - 1].to_string();
            }
            match key.as_str() {
                "hostname" => s.host_name = value,
                "user" => s.user = value,
                "port" => s.port = value,
                _ => {}
            }
        }
    }
    servers.extend(current.take().map(Server::finish));
    servers
}

fn path_in(home: &Path) -> PathBuf {
    home.join(".ssh").join("hosts.conf")
}

pub fn path() -> Option<PathBuf> {
    super::platform::home().map(|h| path_in(&h))
}

/// Whether there's a hosts.conf at all. Without one, the Local tab stays hidden.
pub fn exists() -> bool {
    path().is_some_and(|p| p.exists())
}

/// The servers in hosts.conf (following the symlink to your dotfiles, if it is one).
pub fn load() -> std::io::Result<Vec<Server>> {
    let p = path().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no home folder"))?;
    Ok(parse(&std::fs::read_to_string(p)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Your SSH hosts\n\nHost loose\n    HostName 10.0.0.9\n\n## Clients\n\nHost shop-1\n    # desc: Shop web server\n    HostName 203.0.113.10\n    User root\n    Port 2222\n    IdentityFile \"~/.ssh/my key\"\n\nHost a b\n    HostName ignored\n\nHost *.internal\n    User admin\n\n## Personal\nHost blog\n    HostName=blog.example.ca\n    User deploy\n";

    #[test]
    fn reads_groups_hosts_and_descriptions() {
        let s = parse(SAMPLE);
        let aliases: Vec<_> = s.iter().map(|x| x.alias.as_str()).collect();
        assert_eq!(aliases, vec!["loose", "shop-1", "blog"]);
        assert_eq!(s[0].group, "");
        assert_eq!(s[1].group, "Clients");
        assert_eq!(s[1].summary, "Shop web server");
        assert_eq!(s[1].address, "root@203.0.113.10:2222");
        assert_eq!(s[2].group, "Personal");
        assert_eq!(s[2].address, "deploy@blog.example.ca");
    }

    #[test]
    fn notepad_files_read_the_same() {
        let windows = format!("\u{feff}{}", SAMPLE.replace('\n', "\r\n"));
        assert_eq!(parse(&windows), parse(SAMPLE));
        assert_eq!(parse("\u{feff}Host first\r\n  HostName 192.0.2.1\r\n")[0].address, "192.0.2.1");
    }

    #[test]
    fn hosts_conf_is_in_the_ssh_folder() {
        let p = path_in(Path::new("home"));
        let parts: Vec<_> = p.iter().map(|c| c.to_string_lossy().into_owned()).collect();
        assert_eq!(parts, ["home", ".ssh", "hosts.conf"]);
    }

    #[test]
    fn only_safe_names_are_servers() {
        assert!(valid_alias("shop-1.prod_2"));
        assert!(!valid_alias("-oProxyCommand=x"));
        assert!(!valid_alias("has space"));
        assert!(!valid_alias(""));
        assert!(!valid_alias("*.internal"));
    }
}
