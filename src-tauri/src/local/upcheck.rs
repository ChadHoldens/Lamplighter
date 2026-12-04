//! Loads each website's front page from this computer, the way a visitor would.
//! TLS certificates are verified normally, so an invalid certificate counts as a problem.

use std::time::{Duration, Instant};

use futures::{stream, StreamExt};

use super::probe::SiteCheck;

fn client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(12))
        .user_agent("Lamplighter/1.0 (site check)")
        .build()
        .ok()
}

pub async fn check_all(domains: Vec<(String, bool)>) -> Vec<SiteCheck> {
    let Some(client) = client() else { return Vec::new() };
    let jobs: Vec<_> = domains.into_iter().map(|(d, ssl)| check_one(client.clone(), d, ssl)).collect();
    stream::iter(jobs).buffered(6).collect().await
}

/// What a status code means for a visitor. APIs often have nothing at "/", so a 404 there still means "up".
pub fn outcome(domain: &str, code: u16) -> (&'static str, Option<String>) {
    match code {
        500.. => ("down", Some(format!("HTTP {code}"))),
        404 | 410 if domain.starts_with("api.") => ("up", None),
        404 | 410 => ("warning", Some(format!("Returns {code}"))),
        _ => ("up", None),
    }
}

async fn check_one(client: reqwest::Client, domain: String, ssl: bool) -> SiteCheck {
    let url = format!("{}://{domain}/", if ssl { "https" } else { "http" });
    let mut check = SiteCheck { domain: domain.clone(), url: url.clone(), outcome: "skipped".into(), status: None, milliseconds: None, summary: String::new(), final_host: None };

    let resolves = tokio::net::lookup_host((domain.as_str(), if ssl { 443 } else { 80 }))
        .await
        .map(|mut a| a.next().is_some())
        .unwrap_or(false);
    if !resolves {
        check.outcome = "noDns".into();
        check.summary = "No DNS record".into();
        return check;
    }

    let started = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let ms = started.elapsed().as_millis() as u64;
            check.final_host = resp.url().host_str().map(|h| h.to_lowercase());
            let (o, err) = outcome(&domain, code);
            check.outcome = o.into();
            check.status = Some(code);
            check.milliseconds = Some(ms);
            check.summary = err.unwrap_or_else(|| format!("{code} · {ms} ms"));
        }
        Err(e) => {
            check.outcome = "down".into();
            let text = e.to_string().to_lowercase();
            check.summary = if e.is_timeout() {
                "Timed out".into()
            } else if text.contains("certificate") || text.contains("tls") || text.contains("ssl") {
                "Certificate problem".into()
            } else if e.is_connect() {
                "Can't connect".into()
            } else {
                "Didn't load".into()
            };
        }
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_status_codes_like_a_visitor() {
        assert_eq!(outcome("example.ca", 200).0, "up");
        assert_eq!(outcome("example.ca", 301).0, "up");
        assert_eq!(outcome("example.ca", 404), ("warning", Some("Returns 404".to_string())));
        assert_eq!(outcome("api.example.ca", 404).0, "up");
        assert_eq!(outcome("example.ca", 503), ("down", Some("HTTP 503".to_string())));
    }
}
