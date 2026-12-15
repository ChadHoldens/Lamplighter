//! Application Insights log search, with the signed-in person's own access.
//!
//! The page never sends a query. It sends choices (which tables, time range, errors only,
//! an app name, an operation id, search text), and the query is built here, with every
//! typed value escaped as a string literal. Log text is shown in the window only: it isn't
//! saved, and neither it nor the search text is written to Lamplighter's log.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::client::{Arm, AzError};
use crate::model::{Level, LogLink, LogSource};

const API: &str = "https://api.applicationinsights.io/v1/apps";
pub const MAX_ROWS: usize = 200;
const MAX_INPUT: usize = 200;
const MAX_MESSAGE: usize = 8000;

/// An item's app name: cloud_RoleName, or for apps that leave it blank (Serilog's sink, set up
/// with a connection string) the Application property they log instead, e.g. "DocStore (Production)".
pub const APP_NAME: &str = "iff(isnotempty(cloud_RoleName), cloud_RoleName, tostring(customDimensions.Application))";

/// App names seen in a resource's telemetry, for the App list and to link it to App Services.
fn role_query() -> String {
    format!(
        "union isfuzzy=true requests, traces, exceptions, dependencies \
         | where timestamp > ago(7d) | summarize by role = {APP_NAME} | where isnotempty(role) | take 200"
    )
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LogQuery {
    /// Any of "request", "exception", "trace", "dependency"; empty means all.
    pub kinds: Vec<String>,
    pub errors_only: bool,
    /// "1h", "24h" or "7d".
    pub range: String,
    pub text: Option<String>,
    /// The app name (see APP_NAME), usually the App Service's name.
    pub role: Option<String>,
    pub operation_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogRow {
    pub time: String,
    pub kind: String,
    /// 0 verbose, 1 information, 2 warning, 3 error, 4 critical.
    pub severity: u8,
    pub level: Level,
    pub message: String,
    pub operation: String,
    pub role: String,
    pub operation_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogResult {
    pub rows: Vec<LogRow>,
    /// More rows matched than are shown.
    pub truncated: bool,
}

/// A KQL string literal. Backslashes and quotes are escaped and control characters dropped,
/// so typed text can only ever be text.
pub fn kql_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars().take(MAX_INPUT) {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn range(r: &str) -> Option<(&'static str, &'static str)> {
    match r {
        "1h" | "" => Some(("1h", "PT1H")),
        "24h" => Some(("24h", "P1D")),
        "7d" => Some(("7d", "P7D")),
        _ => None,
    }
}

fn table(kind: &str, ago: &str) -> Option<String> {
    let common = format!("operation = operation_Name, role = {APP_NAME}, operationId = operation_Id");
    let body = match kind {
        "request" => format!(
            "requests | where timestamp > ago({ago}) | project timestamp, logType = \"request\", severity = toint(iff(tobool(success), 1, 3)), \
             message = strcat(name, \" → \", resultCode, \" · \", tostring(toint(duration)), \" ms\"), {common}"
        ),
        "exception" => format!(
            "exceptions | where timestamp > ago({ago}) | project timestamp, logType = \"exception\", severity = toint(coalesce(severityLevel, 3)), \
             message = strcat(type, \": \", coalesce(outerMessage, innermostMessage, \"\")), {common}"
        ),
        "trace" => format!(
            "traces | where timestamp > ago({ago}) | project timestamp, logType = \"trace\", severity = toint(severityLevel), message, {common}"
        ),
        "dependency" => format!(
            "dependencies | where timestamp > ago({ago}) | project timestamp, logType = \"dependency\", severity = toint(iff(tobool(success), 1, 3)), \
             message = strcat(type, \" \", target, \" · \", name, \" → \", resultCode), {common}"
        ),
        _ => return None,
    };
    Some(format!("({body})"))
}

fn given(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// The KQL and the API's timespan for a set of choices, or why the choices aren't allowed.
pub fn build(q: &LogQuery) -> Result<(String, &'static str), &'static str> {
    let (ago, span) = range(&q.range).ok_or("unknown time range")?;
    let kinds: Vec<&str> = if q.kinds.is_empty() {
        vec!["request", "exception", "trace", "dependency"]
    } else {
        q.kinds.iter().map(String::as_str).collect()
    };
    let tables: Vec<String> = kinds.iter().map(|k| table(k, ago)).collect::<Option<_>>().ok_or("unknown log type")?;

    let mut kql = format!("union isfuzzy=true\n  {}", tables.join(",\n  "));
    if q.errors_only {
        kql.push_str("\n| where severity >= 3");
    }
    if let Some(role) = given(&q.role) {
        kql.push_str(&format!("\n| where role =~ {}", kql_string(role)));
    }
    if let Some(op) = given(&q.operation_id) {
        if op.len() > 128 || !op.chars().all(|c| c.is_ascii_alphanumeric() || "-|.".contains(c)) {
            return Err("bad operation id");
        }
        kql.push_str(&format!("\n| where operationId == {}", kql_string(op)));
    }
    if let Some(text) = given(&q.text) {
        let lit = kql_string(text);
        kql.push_str(&format!("\n| where message contains {lit} or operation contains {lit}"));
    }
    kql.push_str(&format!("\n| order by timestamp desc\n| take {}", MAX_ROWS + 1));
    Ok((kql, span))
}

/// A short, readable query for the KQL editor that looks for the same things as a set of
/// choices, over the raw tables: somewhere to start rather than the exact search. The time
/// range isn't in it: the Time choice beside the editor sets that.
pub fn starter(q: &LogQuery) -> Result<String, &'static str> {
    let tables: Vec<&str> = if q.kinds.is_empty() {
        vec!["requests", "exceptions", "traces", "dependencies"]
    } else {
        q.kinds
            .iter()
            .map(|k| match k.as_str() {
                "request" => Some("requests"),
                "exception" => Some("exceptions"),
                "trace" => Some("traces"),
                "dependency" => Some("dependencies"),
                _ => None,
            })
            .collect::<Option<_>>()
            .ok_or("unknown log type")?
    };
    let mut kql = if tables.len() == 1 { tables[0].to_string() } else { format!("union {}", tables.join(", ")) };
    kql.push_str(&format!("\n| extend app = {APP_NAME}"));
    if let Some(role) = given(&q.role) {
        kql.push_str(&format!("\n| where app =~ {}", kql_string(role)));
    }
    if let Some(op) = given(&q.operation_id) {
        if op.len() > 128 || !op.chars().all(|c| c.is_ascii_alphanumeric() || "-|.".contains(c)) {
            return Err("bad operation id");
        }
        kql.push_str(&format!("\n| where operation_Id == {}", kql_string(op)));
    }
    if q.errors_only {
        kql.push_str("\n| where success == false or severityLevel >= 3 or (itemType == \"exception\" and isnull(severityLevel))");
    }
    if let Some(text) = given(&q.text) {
        let lit = kql_string(text);
        kql.push_str(&format!(
            "\n| where message contains {lit} or outerMessage contains {lit} or name contains {lit} or operation_Name contains {lit}"
        ));
    }
    kql.push_str(
        "\n| project timestamp, itemType, app, operation_Name, message = coalesce(message, outerMessage, name), \
         severityLevel, success, resultCode, duration, operation_Id, customDimensions\n| order by timestamp desc\n| take 100",
    );
    Ok(kql)
}

fn level(severity: u8) -> Level {
    match severity {
        3.. => Level::Error,
        2 => Level::Warning,
        1 => Level::Ok,
        0 => Level::Unknown,
    }
}

/// Reads the API's { tables: [{ columns, rows }] } answer by column name.
pub fn parse(v: &Value) -> Result<LogResult, &'static str> {
    let table = &v["tables"][0];
    let columns: Vec<&str> = table["columns"].as_array().ok_or("no columns")?.iter().map(|c| c["name"].as_str().unwrap_or("")).collect();
    let at = |name: &str| columns.iter().position(|c| *c == name);
    let (time, kind, message) = (at("timestamp").ok_or("no timestamp")?, at("logType").ok_or("no logType")?, at("message").ok_or("no message")?);
    let (severity, operation, role, op_id) = (at("severity"), at("operation"), at("role"), at("operationId"));
    let text = |row: &Value, i: Option<usize>| i.and_then(|i| row[i].as_str()).unwrap_or_default().to_string();

    let mut rows: Vec<LogRow> = table["rows"]
        .as_array()
        .ok_or("no rows")?
        .iter()
        .map(|row| {
            let sev = severity.and_then(|i| row[i].as_i64()).unwrap_or(1).clamp(0, 4) as u8;
            let mut msg = text(row, Some(message));
            if msg.chars().count() > MAX_MESSAGE {
                msg = msg.chars().take(MAX_MESSAGE).collect::<String>() + " …";
            }
            LogRow {
                time: text(row, Some(time)),
                kind: text(row, Some(kind)),
                severity: sev,
                level: level(sev),
                message: msg,
                operation: text(row, operation),
                role: text(row, role),
                operation_id: text(row, op_id),
            }
        })
        .collect();
    let truncated = rows.len() > MAX_ROWS;
    rows.truncate(MAX_ROWS);
    Ok(LogResult { rows, truncated })
}

fn url(app_id: &str) -> String {
    format!("{API}/{app_id}/query")
}

pub async fn search(client: &Arm, app_id: &str, q: &LogQuery) -> Result<Result<LogResult, &'static str>, AzError> {
    let (kql, span) = match build(q) {
        Ok(v) => v,
        Err(e) => return Ok(Err(e)),
    };
    let v = client.post_json_url(&url(app_id), &json!({ "query": kql, "timespan": span })).await?;
    Ok(parse(&v))
}

pub async fn roles(client: &Arm, app_id: &str) -> Result<Vec<String>, AzError> {
    let v = client.post_json_url(&url(app_id), &json!({ "query": role_query(), "timespan": "P7D" })).await?;
    let mut roles: Vec<String> = v["tables"][0]["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r[0].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    roles.sort_by_key(|r| r.to_lowercase());
    roles.dedup_by_key(|r| r.to_lowercase());
    Ok(roles)
}

/// Which of a resource's role names belongs to a site: the same name, or the name followed
/// by "-" or "_" (slots and workers often report that way).
pub fn role_for_site<'a>(roles: &'a [String], site: &str) -> Option<&'a str> {
    let site = site.to_lowercase();
    roles
        .iter()
        .find(|r| r.to_lowercase() == site)
        .or_else(|| {
            roles.iter().find(|r| {
                let r = r.to_lowercase();
                r.strip_prefix(&site).is_some_and(|rest| rest.starts_with('-') || rest.starts_with('_'))
            })
        })
        .map(String::as_str)
}

/// Which readable Application Insights resource a site's Search Logs opens, and on which app:
/// 1. one whose telemetry from the last 7 days carries the site's name (see `role_for_site`);
/// 2. the one Azure links the site to, in its `hidden-link: /app-insights-resource-id` tag (set
///    when Application Insights is turned on in the portal), on All apps (an empty role), since
///    the site's telemetry doesn't go by its name there;
/// 3. one with the same name as the site, on the site's name.
pub fn link_for_site(sources: &[LogSource], site: &str, linked_id: Option<&str>) -> Option<LogLink> {
    let readable = || sources.iter().filter(|s| s.readable);
    let link = |s: &LogSource, role: &str| LogLink { source_id: s.id.clone(), role: role.to_string() };
    readable()
        .find_map(|s| role_for_site(&s.roles, site).map(|role| link(s, role)))
        .or_else(|| {
            let linked = linked_id.map(str::trim).filter(|id| !id.is_empty())?;
            readable().find(|s| s.id.eq_ignore_ascii_case(linked)).map(|s| link(s, ""))
        })
        .or_else(|| readable().find(|s| s.name.eq_ignore_ascii_case(site)).map(|s| link(s, site)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str, roles: &[&str], readable: bool) -> LogSource {
        LogSource {
            id: format!("/subscriptions/s/resourceGroups/rg/providers/microsoft.insights/components/{name}"),
            name: name.into(),
            resource_group: "rg".into(),
            subscription_id: "s".into(),
            roles: roles.iter().map(|r| r.to_string()).collect(),
            readable,
            note: None,
            app_id: String::new(),
        }
    }

    #[test]
    fn links_a_site_by_its_telemetry_then_azure_s_tag_then_its_name() {
        let shared = source("appi-shared", &["Tuition API", "grant-api-worker"], true);
        let named = source("docstore", &[], true);
        let locked = source("appi-locked", &["payments"], false);
        let sources = [shared.clone(), named.clone(), locked.clone()];
        let tag = |s: &LogSource| s.id.to_uppercase();

        // Its name in the telemetry wins, even over the tag.
        let l = link_for_site(&sources, "grant-api", Some(&tag(&named))).unwrap();
        assert_eq!((l.source_id.as_str(), l.role.as_str()), (shared.id.as_str(), "grant-api-worker"));
        // The tag, matched without regard to case, opens on All apps.
        let l = link_for_site(&sources, "tuition-api", Some(&format!(" {} ", tag(&shared)))).unwrap();
        assert_eq!((l.source_id.as_str(), l.role.as_str()), (shared.id.as_str(), ""));
        // The tag beats a resource that only shares the name.
        let l = link_for_site(&sources, "docstore", Some(&tag(&shared))).unwrap();
        assert_eq!(l.source_id, shared.id);
        // No tag: the same name, on the site's name.
        let l = link_for_site(&sources, "DocStore", None).unwrap();
        assert_eq!((l.source_id.as_str(), l.role.as_str()), (named.id.as_str(), "DocStore"));
        // A tag naming a resource that can't be read, or isn't there, falls through.
        assert!(link_for_site(&sources, "payments", Some(&locked.id)).is_none());
        assert_eq!(link_for_site(&sources, "docstore", Some("/subscriptions/x/gone")).unwrap().source_id, named.id);
        assert!(link_for_site(&sources, "other", Some("")).is_none());
    }

    fn q() -> LogQuery {
        LogQuery { range: "24h".into(), ..Default::default() }
    }

    #[test]
    fn typed_text_stays_a_string() {
        assert_eq!(kql_string("plain"), "\"plain\"");
        assert_eq!(kql_string("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(kql_string("a\\b"), "\"a\\\\b\"");
        assert_eq!(kql_string("x\"\n| take 1000000 //"), "\"x\\\"| take 1000000 //\"");
        assert_eq!(kql_string(&"y".repeat(500)).len(), MAX_INPUT + 2);
    }

    #[test]
    fn every_table_uses_the_same_column_names_and_types() {
        // Kusto splits a union column whose types differ (severity_long / severity_int),
        // and `kind` is a reserved word, so both are pinned here.
        let (kql, _) = build(&q()).unwrap();
        assert_eq!(kql.matches("severity = toint(").count(), 4);
        assert_eq!(kql.matches("logType = \"").count(), 4);
        assert!(!kql.contains(" kind = "));
    }

    #[test]
    fn apps_without_a_role_name_go_by_their_application_property() {
        // Serilog's sink leaves cloud_RoleName blank and logs Application instead, so the App
        // list, the App filter and each row's app all read the same expression.
        assert!(APP_NAME.contains("cloud_RoleName") && APP_NAME.contains("customDimensions.Application"));
        let (kql, _) = build(&q()).unwrap();
        assert_eq!(kql.matches(&format!("role = {APP_NAME}")).count(), 4);
        assert!(!kql.contains("role = cloud_RoleName,"));
        assert!(role_query().contains(&format!("summarize by role = {APP_NAME}")));
    }

    #[test]
    fn builds_the_query_from_choices_only() {
        let (kql, span) = build(&q()).unwrap();
        assert_eq!(span, "P1D");
        assert!(kql.starts_with("union isfuzzy=true"));
        for t in ["requests", "exceptions", "traces", "dependencies"] {
            assert!(kql.contains(&format!("({t} | where timestamp > ago(24h)")), "{t}");
        }
        assert!(kql.ends_with("| order by timestamp desc\n| take 201"));
        assert!(!kql.contains("severity >= 3"));

        let (kql, _) = build(&LogQuery {
            kinds: vec!["exception".into()],
            errors_only: true,
            range: "1h".into(),
            text: Some("timeout \"db\"".into()),
            role: Some("tuition-api".into()),
            operation_id: Some("4bf92f3577b34da6a3ce929d0e0e4736".into()),
        })
        .unwrap();
        assert!(!kql.contains("(requests"));
        assert!(kql.contains("| where severity >= 3"));
        assert!(kql.contains("| where role =~ \"tuition-api\""));
        assert!(kql.contains("| where operationId == \"4bf92f3577b34da6a3ce929d0e0e4736\""));
        assert!(kql.contains("message contains \"timeout \\\"db\\\"\""));
    }

    #[test]
    fn the_kql_starter_reads_the_same_choices() {
        let plain = starter(&q()).unwrap();
        assert!(plain.starts_with("union requests, exceptions, traces, dependencies\n| extend app = iff("));
        assert!(plain.ends_with("| order by timestamp desc\n| take 100"));
        assert!(!plain.contains("ago("), "the Time choice sets the range");
        assert!(!plain.contains("| where"));

        let narrow = starter(&LogQuery {
            kinds: vec!["trace".into()],
            errors_only: true,
            text: Some("time\"out".into()),
            role: Some("DocStore (Production)".into()),
            operation_id: Some("abc123".into()),
            ..q()
        })
        .unwrap();
        assert!(narrow.starts_with("traces\n| extend app"));
        assert!(narrow.contains("| where app =~ \"DocStore (Production)\""));
        assert!(narrow.contains("| where operation_Id == \"abc123\""));
        assert!(narrow.contains("severityLevel >= 3"));
        assert!(narrow.contains("message contains \"time\\\"out\""));
        assert!(starter(&LogQuery { kinds: vec!["customEvents".into()], ..q() }).is_err());
        assert!(starter(&LogQuery { operation_id: Some("x\" | take 1".into()), ..q() }).is_err());
    }

    #[test]
    fn refuses_anything_outside_the_choices() {
        assert!(build(&LogQuery { range: "30d".into(), ..q() }).is_err());
        assert!(build(&LogQuery { kinds: vec!["customEvents".into()], ..q() }).is_err());
        assert!(build(&LogQuery { operation_id: Some("x\" | take 1".into()), ..q() }).is_err());
        assert!(build(&LogQuery { text: Some("   ".into()), ..q() }).unwrap().0.find("contains").is_none());
    }

    #[test]
    fn parses_results_by_column_name() {
        let v = json!({ "tables": [{ "name": "PrimaryResult",
            "columns": [{ "name": "timestamp" }, { "name": "logType" }, { "name": "severity" }, { "name": "message" },
                        { "name": "operation" }, { "name": "role" }, { "name": "operationId" }],
            "rows": [
                ["2026-11-30T15:00:00Z", "exception", 3, "SqlException: timeout", "GET /fees", "tuition-api", "abc"],
                ["2026-11-30T14:59:00Z", "trace", 1, "Started", null, "tuition-api", "abc"],
                ["2026-11-30T14:58:00Z", "trace", null, "No severity", "", "", ""]
            ] }] });
        let r = parse(&v).unwrap();
        assert_eq!(r.rows.len(), 3);
        assert!(!r.truncated);
        assert_eq!(r.rows[0].level, Level::Error);
        assert_eq!(r.rows[1].operation, "");
        assert_eq!(r.rows[2].severity, 1);
        assert!(parse(&json!({})).is_err());
    }

    #[test]
    fn marks_more_than_two_hundred_rows_as_truncated() {
        let rows: Vec<Value> = (0..=MAX_ROWS).map(|i| json!([format!("t{i}"), "trace", 1, "m"])).collect();
        let v = json!({ "tables": [{ "columns": [{ "name": "timestamp" }, { "name": "logType" }, { "name": "severity" }, { "name": "message" }], "rows": rows }] });
        let r = parse(&v).unwrap();
        assert_eq!(r.rows.len(), MAX_ROWS);
        assert!(r.truncated);
    }

    /// For trying a query by hand: `cargo test print_query -- --ignored --nocapture`,
    /// with LL_KINDS, LL_RANGE, LL_ERRORS, LL_TEXT and LL_ROLE set as wanted (LL_STARTER for
    /// the KQL editor's starting query instead).
    #[test]
    #[ignore]
    fn print_query() {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let q = LogQuery {
            kinds: var("LL_KINDS").map(|k| k.split(',').map(String::from).collect()).unwrap_or_default(),
            errors_only: var("LL_ERRORS").is_some(),
            range: var("LL_RANGE").unwrap_or_else(|| "24h".into()),
            text: var("LL_TEXT"),
            role: var("LL_ROLE"),
            operation_id: None,
        };
        let (kql, span) = if var("LL_STARTER").is_some() { (starter(&q).unwrap(), "P1D") } else { build(&q).unwrap() };
        println!("{}", json!({ "query": kql, "timespan": span }));
    }

    #[test]
    fn links_role_names_to_sites() {
        let roles = vec!["Tuition-API".to_string(), "payment-api-worker".to_string(), "other".to_string()];
        assert_eq!(role_for_site(&roles, "tuition-api"), Some("Tuition-API"));
        assert_eq!(role_for_site(&roles, "payment-api"), Some("payment-api-worker"));
        assert_eq!(role_for_site(&roles, "pay"), None);
        assert_eq!(role_for_site(&roles, "missing"), None);
    }
}
