//! A small Azure Resource Manager client: plain GET/POST, Resource Graph queries with
//! paging, and Azure Monitor metrics. TLS verification is always on (reqwest + rustls).

use std::time::Duration;

use chrono::Utc;
use serde_json::{json, Value};

pub const ARM: &str = "https://management.azure.com";
const GRAPH_API: &str = "2022-10-01";
const METRICS_API: &str = "2018-01-01";
/// Stop paging Resource Graph after this many rows.
const GRAPH_ROW_LIMIT: usize = 20_000;

#[derive(Debug)]
pub enum AzError {
    Status { status: u16, code: String },
    Network(String),
    Parse(String),
}

impl std::fmt::Display for AzError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status { status, code } => write!(f, "Azure returned HTTP {status} {code}"),
            Self::Network(e) => write!(f, "network error: {e}"),
            Self::Parse(e) => write!(f, "unexpected response: {e}"),
        }
    }
}

pub struct Arm {
    http: reqwest::Client,
    token: String,
}

/// One metric's values over time, oldest first.
#[derive(Debug, Clone, Default)]
pub struct Series {
    pub name: String,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Point {
    pub total: Option<f64>,
    pub average: Option<f64>,
}

impl Series {
    pub fn sum_total(&self) -> Option<f64> {
        let v: Vec<f64> = self.points.iter().filter_map(|p| p.total).collect();
        (!v.is_empty()).then(|| v.iter().sum())
    }

    pub fn mean_average(&self) -> Option<f64> {
        let v: Vec<f64> = self.points.iter().filter_map(|p| p.average).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    }

    pub fn last_average(&self) -> Option<f64> {
        self.points.iter().rev().find_map(|p| p.average)
    }
}

pub fn find<'a>(series: &'a [Series], name: &str) -> Option<&'a Series> {
    series.iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

impl Arm {
    pub fn new(token: String) -> Result<Self, AzError> {
        Self::with_timeout(token, Duration::from_secs(30))
    }

    /// For slower calls than the usual 30 seconds: KQL queries people write.
    pub fn with_timeout(token: String, timeout: Duration) -> Result<Self, AzError> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            // Private-endpoint vaults just don't answer from outside; give up quickly.
            .connect_timeout(Duration::from_secs(8))
            .user_agent(concat!("Lamplighter/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AzError::Network(e.to_string()))?;
        Ok(Self { http, token })
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Value, AzError> {
        let (status, body) = self.send_raw(req).await?;
        Self::check(status, body)
    }

    async fn send_raw(&self, req: reqwest::RequestBuilder) -> Result<(reqwest::StatusCode, Value), AzError> {
        let resp = req
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| AzError::Network(e.without_url().to_string()))?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        Ok((status, body))
    }

    fn check(status: reqwest::StatusCode, body: Value) -> Result<Value, AzError> {
        if !status.is_success() {
            // e.g. "Forbidden/ForbiddenByFirewall" from Key Vault.
            let code = [&body["error"]["code"], &body["error"]["innererror"]["code"]]
                .iter()
                .filter_map(|c| c.as_str())
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join("/");
            return Err(AzError::Status { status: status.as_u16(), code });
        }
        Ok(body)
    }

    /// GET a path under management.azure.com, e.g. "/subscriptions/…?api-version=…".
    pub async fn get(&self, path: &str) -> Result<Value, AzError> {
        self.send(self.http.get(format!("{ARM}{path}"))).await
    }

    /// POST with an empty body to a path under management.azure.com (restart, stop, start, and
    /// listing an app's settings).
    pub async fn post_empty(&self, path: &str) -> Result<Value, AzError> {
        self.send(self.empty_post(path)).await
    }

    /// Over HTTP/1.1 an empty body goes out with no Content-Length at all, and Azure refuses a
    /// POST without one (HTTP 411 Length Required), so it's set by hand.
    fn empty_post(&self, path: &str) -> reqwest::RequestBuilder {
        self.http.post(format!("{ARM}{path}")).header(reqwest::header::CONTENT_LENGTH, 0)
    }

    /// POST JSON to an absolute URL. Same rule as `get_url`: callers fix the host.
    pub async fn post_json_url(&self, url: &str, body: &Value) -> Result<Value, AzError> {
        self.send(self.http.post(url).json(body)).await
    }

    /// Like `post_json_url`, but a 400's body comes back as `Err(body)` rather than an error:
    /// for queries people write, whose mistakes (and where they are) they need to see.
    pub async fn post_query(&self, url: &str, body: &Value) -> Result<Result<Value, Value>, AzError> {
        let (status, body) = self.send_raw(self.http.post(url).json(body)).await?;
        if status == reqwest::StatusCode::BAD_REQUEST {
            return Ok(Err(body));
        }
        Self::check(status, body).map(Ok)
    }

    /// GET an absolute URL with this client's token. Callers check the host first
    /// (a vault address, graph.microsoft.com), so the token only goes where it belongs.
    pub async fn get_url(&self, url: &str) -> Result<Value, AzError> {
        self.send(self.http.get(url)).await
    }

    /// Runs a Resource Graph (KQL) query across `subscriptions`, following page tokens.
    pub async fn graph(&self, subscriptions: &[String], query: &str) -> Result<Vec<Value>, AzError> {
        let url = format!("{ARM}/providers/Microsoft.ResourceGraph/resources?api-version={GRAPH_API}");
        let mut rows = Vec::new();
        let mut skip_token: Option<String> = None;
        loop {
            let mut options = json!({ "$top": 1000, "resultFormat": "objectArray" });
            if let Some(t) = &skip_token {
                options["$skipToken"] = json!(t);
            }
            let body = json!({ "subscriptions": subscriptions, "query": query, "options": options });
            let page = self.send(self.http.post(&url).json(&body)).await?;
            let data = page["data"].as_array().ok_or_else(|| AzError::Parse("Resource Graph data".into()))?;
            rows.extend(data.iter().cloned());
            match page["$skipToken"].as_str() {
                Some(t) if rows.len() < GRAPH_ROW_LIMIT => skip_token = Some(t.to_string()),
                _ => break,
            }
        }
        Ok(rows)
    }

    /// Azure Monitor metrics for one resource over the last `hours`.
    pub async fn metrics(
        &self,
        resource_id: &str,
        names: &[&str],
        aggregation: &str,
        interval: &str,
        hours: i64,
    ) -> Result<Vec<Series>, AzError> {
        let end = Utc::now();
        let start = end - chrono::Duration::hours(hours);
        let timespan = format!("{}/{}", start.format("%Y-%m-%dT%H:%M:%SZ"), end.format("%Y-%m-%dT%H:%M:%SZ"));
        let names = names.join(",");
        let req = self
            .http
            .get(format!("{ARM}{resource_id}/providers/Microsoft.Insights/metrics"))
            .query(&[
                ("api-version", METRICS_API),
                ("metricnames", names.as_str()),
                ("aggregation", aggregation),
                ("interval", interval),
                ("timespan", timespan.as_str()),
            ]);
        Ok(parse_metrics(&self.send(req).await?))
    }
}

pub fn parse_metrics(v: &Value) -> Vec<Series> {
    let Some(metrics) = v["value"].as_array() else { return Vec::new() };
    metrics
        .iter()
        .map(|m| Series {
            name: m["name"]["value"].as_str().unwrap_or_default().to_string(),
            points: m["timeseries"]
                .get(0)
                .and_then(|t| t["data"].as_array())
                .map(|data| {
                    data.iter()
                        .map(|p| Point { total: p["total"].as_f64(), average: p["average"].as_f64() })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_post_says_its_length() {
        let arm = Arm::new("not-a-token".into()).unwrap();
        let req = arm.empty_post("/subscriptions/s/x/list?api-version=1").build().unwrap();
        assert_eq!(req.headers()[reqwest::header::CONTENT_LENGTH], "0");
    }

    #[test]
    fn parses_metric_series_and_summarises_them() {
        let v = json!({ "value": [
            { "name": { "value": "Http5xx" }, "timeseries": [{ "data": [
                { "timeStamp": "t1", "total": 3.0 }, { "timeStamp": "t2" }, { "timeStamp": "t3", "total": 9.0 } ] }] },
            { "name": { "value": "HttpResponseTime" }, "timeseries": [{ "data": [
                { "timeStamp": "t1", "average": 0.2 }, { "timeStamp": "t2", "average": 0.4 } ] }] },
            { "name": { "value": "Requests" }, "timeseries": [] }
        ]});
        let s = parse_metrics(&v);
        assert_eq!(s.len(), 3);
        assert_eq!(find(&s, "http5xx").unwrap().sum_total(), Some(12.0));
        assert!((find(&s, "HttpResponseTime").unwrap().mean_average().unwrap() - 0.3).abs() < 1e-9);
        assert_eq!(find(&s, "HttpResponseTime").unwrap().last_average(), Some(0.4));
        assert_eq!(find(&s, "Requests").unwrap().sum_total(), None);
    }

    #[test]
    fn tolerates_an_empty_or_odd_response() {
        assert!(parse_metrics(&json!({})).is_empty());
        assert!(parse_metrics(&Value::Null).is_empty());
    }
}
