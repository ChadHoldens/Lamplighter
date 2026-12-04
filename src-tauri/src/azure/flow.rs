//! Request flow: everything Application Insights recorded for one request, found from a
//! correlation ID, laid out like a Sentry issue (highlights, exception, breadcrumbs,
//! trace waterfall, context).
//!
//! Same rules as log search: the page sends an ID and a time range, the query is built
//! here with the ID escaped, AppIds come from the last check, and nothing found (or the ID
//! itself) is written to Lamplighter's log.

use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, Utc};
use futures::{stream, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};

use super::client::{Arm, AzError};
use super::logs::{kql_string, APP_NAME};
use crate::model::Level;

const API: &str = "https://api.applicationinsights.io/v1/apps";
/// Operations matched per resource: a correlation ID reused across retries shows them all.
const MAX_FLOWS: usize = 5;
pub const MAX_ITEMS: usize = 500;
const MAX_PROPS: usize = 50;
const MAX_VALUE: usize = 2000;
const MAX_TEXT: usize = 8000;
const MAX_FRAMES: usize = 200;
const PARALLEL: usize = 6;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub method: String,
    pub file: String,
    pub line: Option<i64>,
    pub assembly: String,
}

/// One exception in a chain (outer first).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExceptionPart {
    pub type_name: String,
    pub message: String,
    pub frames: Vec<Frame>,
    pub raw_stack: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prop {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowItem {
    pub time: String,
    /// Milliseconds after the flow's first item.
    pub offset_ms: f64,
    /// "request", "dependency", "trace", "exception" or "event".
    pub item_type: String,
    pub severity: u8,
    pub level: Level,
    pub name: String,
    /// URL for requests, command or URL for dependencies, exception type for exceptions.
    pub detail: String,
    pub result_code: String,
    pub success: Option<bool>,
    pub duration_ms: Option<f64>,
    pub id: String,
    pub parent_id: String,
    /// Nesting under its parent request or dependency, for the waterfall.
    pub depth: usize,
    pub role: String,
    pub instance: String,
    pub operation: String,
    pub dep_type: String,
    pub target: String,
    pub props: Vec<Prop>,
    pub exception: Vec<ExceptionPart>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    pub operation_id: String,
    /// The Application Insights resource it came from.
    pub source_name: String,
    pub started_at: String,
    pub duration_ms: f64,
    pub status: Level,
    pub title: String,
    /// Index of the request that started the flow, if one was recorded.
    pub root: Option<usize>,
    pub apps: Vec<String>,
    pub instances: Vec<String>,
    pub sdks: Vec<String>,
    pub app_versions: Vec<String>,
    pub items: Vec<FlowItem>,
    /// More than MAX_ITEMS items were recorded; the earliest are shown.
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowResult {
    /// Newest first.
    pub flows: Vec<Flow>,
    pub searched: usize,
    /// Resources that refused or failed during this search.
    pub failed: usize,
}

/// 1–128 characters of letters, digits and - _ . | : (operation ids, W3C trace ids,
/// GUIDs, "|abc.def." request ids, custom correlation ids).
pub fn valid_id(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.|:".contains(c))
}

fn range(r: &str) -> Option<(&'static str, &'static str)> {
    match r {
        "24h" => Some(("24h", "P1D")),
        "7d" | "" => Some(("7d", "P7D")),
        "30d" => Some(("30d", "P30D")),
        _ => None,
    }
}

/// Columns every table projects, with the same names and types, so the union never splits a
/// column (as it does when types differ) and nothing is named `kind` (a reserved word).
fn table(name: &str, ago: &str) -> String {
    let common = format!(
        "id = tostring(column_ifexists(\"id\", \"\")), parentId = operation_ParentId, operationId = operation_Id, \
         role = {APP_NAME}, instance = cloud_RoleInstance, operation = operation_Name, props = customDimensions, \
         sdk = sdkVersion, appVersion = application_Version"
    );
    let (item_type, specific) = match name {
        "requests" => (
            "request",
            "name, detail = url, resultCode = tostring(resultCode), success = tobool(success), duration = todouble(duration), \
             severity = toint(iff(tobool(success), 1, 3)), depType = \"\", target = \"\", stack = dynamic(null), method = \"\", assembly = \"\"",
        ),
        "dependencies" => (
            "dependency",
            "name, detail = data, resultCode = tostring(resultCode), success = tobool(success), duration = todouble(duration), \
             severity = toint(iff(tobool(success), 1, 3)), depType = type, target, stack = dynamic(null), method = \"\", assembly = \"\"",
        ),
        "traces" => (
            "trace",
            "name = message, detail = \"\", resultCode = \"\", success = bool(null), duration = real(null), \
             severity = toint(severityLevel), depType = \"\", target = \"\", stack = dynamic(null), method = \"\", assembly = \"\"",
        ),
        "exceptions" => (
            "exception",
            "name = coalesce(outerMessage, innermostMessage, type), detail = type, resultCode = \"\", success = bool(null), \
             duration = real(null), severity = toint(coalesce(severityLevel, 3)), depType = \"\", target = \"\", stack = details, \
             method = tostring(method), assembly = tostring(assembly)",
        ),
        _ => (
            "event",
            "name, detail = \"\", resultCode = \"\", success = bool(null), duration = real(null), severity = toint(1), \
             depType = \"\", target = \"\", stack = dynamic(null), method = \"\", assembly = \"\"",
        ),
    };
    // Items with no operation (background work outside a request) only join when they carry
    // the ID themselves; otherwise every one of them would land in a single bogus flow.
    format!(
        "({name} | where timestamp > ago({ago}) \
         | where operation_Id in (ops) or (isempty(operation_Id) and tostring(customDimensions) has needle) \
         | project timestamp, itemType = \"{item_type}\", {specific}, {common})"
    )
}

/// One query: find the operations the ID belongs to, then everything they recorded.
pub fn build(id: &str, range_choice: &str) -> Result<(String, &'static str), &'static str> {
    if !valid_id(id) {
        return Err("bad correlation id");
    }
    let (ago, span) = range(range_choice).ok_or("unknown time range")?;
    let needle = kql_string(id.trim());
    let tables = ["requests", "dependencies", "traces", "exceptions", "customEvents"];
    let parts: Vec<String> = tables.iter().map(|t| table(t, ago)).collect();
    let kql = format!(
        "let needle = {needle};\n\
         let ops = union isfuzzy=true requests, dependencies, traces, exceptions, customEvents\n\
         | where timestamp > ago({ago}) and isnotempty(operation_Id)\n\
         | where operation_Id == needle or tostring(column_ifexists(\"id\", \"\")) == needle or tostring(customDimensions) has needle\n\
         | summarize start = min(timestamp) by operation_Id\n\
         | top {MAX_FLOWS} by start desc\n\
         | project operation_Id;\n\
         union isfuzzy=true\n  {}\n\
         | order by timestamp asc\n\
         | take {}",
        parts.join(",\n  "),
        MAX_ITEMS + 1
    );
    Ok((kql, span))
}

fn cap(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        s.chars().take(max).collect::<String>() + " …"
    } else {
        s.to_string()
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn level(severity: u8) -> Level {
    match severity {
        3.. => Level::Error,
        2 => Level::Warning,
        1 => Level::Ok,
        0 => Level::Unknown,
    }
}

/// customDimensions arrives as an object, or as a JSON string of one.
fn props(v: &Value) -> Vec<Prop> {
    let parsed;
    let obj = match v {
        Value::Object(m) => Some(m),
        Value::String(s) => {
            parsed = serde_json::from_str::<Value>(s).ok();
            parsed.as_ref().and_then(Value::as_object)
        }
        _ => None,
    };
    let mut out: Vec<Prop> = obj
        .into_iter()
        .flatten()
        .map(|(k, v)| Prop { key: cap(k, 200), value: cap(&text(v), MAX_VALUE) })
        .collect();
    out.sort_by(|a, b| a.key.to_lowercase().cmp(&b.key.to_lowercase()));
    out.truncate(MAX_PROPS);
    out
}

/// Exception details: parsedStack frames where the SDK sent them, else a raw stack string,
/// else the exception's own method and assembly as a single frame.
fn exception_parts(stack: &Value, type_name: &str, message: &str, method: &str, assembly: &str) -> Vec<ExceptionPart> {
    let parsed;
    let list = match stack {
        Value::Array(a) => Some(a),
        Value::String(s) => {
            parsed = serde_json::from_str::<Value>(s).ok();
            parsed.as_ref().and_then(Value::as_array)
        }
        _ => None,
    };
    let mut parts: Vec<ExceptionPart> = list
        .into_iter()
        .flatten()
        .map(|d| {
            let frames: Vec<Frame> = d["parsedStack"]
                .as_array()
                .into_iter()
                .flatten()
                .take(MAX_FRAMES)
                .map(|f| Frame {
                    method: text(&f["method"]),
                    file: text(&f["fileName"]),
                    line: f["line"].as_i64().filter(|l| *l > 0),
                    assembly: text(&f["assembly"]),
                })
                .collect();
            let raw = ["rawStack", "stack"].iter().map(|k| text(&d[*k])).find(|s| !s.trim().is_empty());
            ExceptionPart {
                type_name: text(&d["type"]),
                message: cap(&text(&d["message"]), MAX_TEXT),
                frames,
                raw_stack: raw.map(|r| cap(&r, MAX_TEXT)),
            }
        })
        .collect();
    if parts.is_empty() {
        parts.push(ExceptionPart { type_name: type_name.to_string(), message: cap(message, MAX_TEXT), frames: Vec::new(), raw_stack: None });
    }
    if parts.iter().all(|p| p.frames.is_empty() && p.raw_stack.is_none()) && !method.is_empty() {
        parts[0].frames.push(Frame { method: method.to_string(), file: String::new(), line: None, assembly: assembly.to_string() });
    }
    parts
}

struct Row {
    time: DateTime<Utc>,
    item: FlowItem,
    operation_id: String,
    sdk: String,
    app_version: String,
}

/// Reads the API's answer into flows, newest first.
pub fn parse(v: &Value, source_name: &str) -> Result<Vec<Flow>, &'static str> {
    let table = &v["tables"][0];
    let columns: Vec<&str> = table["columns"].as_array().ok_or("no columns")?.iter().map(|c| c["name"].as_str().unwrap_or("")).collect();
    let at = |name: &str| columns.iter().position(|c| *c == name);
    let need = |name: &'static str| at(name).ok_or(name);
    let (t_time, t_type, t_op) = (need("timestamp")?, need("itemType")?, need("operationId")?);
    let get = |row: &Value, name: &str| at(name).map(|i| row[i].clone()).unwrap_or(Value::Null);
    let rows_json = table["rows"].as_array().ok_or("no rows")?;
    let truncated = rows_json.len() > MAX_ITEMS;

    let mut rows: Vec<Row> = Vec::new();
    for row in rows_json.iter().take(MAX_ITEMS) {
        let Some(time) = row[t_time].as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| d.with_timezone(&Utc)) else {
            continue;
        };
        let item_type = text(&row[t_type]);
        let severity = get(row, "severity").as_i64().unwrap_or(1).clamp(0, 4) as u8;
        let name = cap(&text(&get(row, "name")), MAX_TEXT);
        let detail = cap(&text(&get(row, "detail")), MAX_VALUE);
        let exception = if item_type == "exception" {
            exception_parts(&get(row, "stack"), &detail, &name, &text(&get(row, "method")), &text(&get(row, "assembly")))
        } else {
            Vec::new()
        };
        rows.push(Row {
            time,
            operation_id: text(&row[t_op]),
            sdk: text(&get(row, "sdk")),
            app_version: text(&get(row, "appVersion")),
            item: FlowItem {
                time: time.to_rfc3339(),
                offset_ms: 0.0,
                item_type,
                severity,
                level: level(severity),
                name,
                detail,
                result_code: text(&get(row, "resultCode")),
                success: get(row, "success").as_bool(),
                duration_ms: get(row, "duration").as_f64(),
                id: text(&get(row, "id")),
                parent_id: text(&get(row, "parentId")),
                depth: 0,
                role: text(&get(row, "role")),
                instance: text(&get(row, "instance")),
                operation: text(&get(row, "operation")),
                dep_type: text(&get(row, "depType")),
                target: cap(&text(&get(row, "target")), MAX_VALUE),
                props: props(&get(row, "props")),
                exception,
            },
        });
    }

    // Group by operation, keeping time order inside each.
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<Row>> = HashMap::new();
    for r in rows {
        if !groups.contains_key(&r.operation_id) {
            order.push(r.operation_id.clone());
        }
        groups.entry(r.operation_id.clone()).or_default().push(r);
    }
    let mut flows: Vec<Flow> = order.into_iter().filter_map(|op| groups.remove(&op).map(|rows| build_flow(op, rows, source_name, truncated))).collect();
    flows.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    Ok(flows)
}

fn build_flow(operation_id: String, rows: Vec<Row>, source_name: &str, truncated: bool) -> Flow {
    let start = rows.first().map(|r| r.time).unwrap_or_else(Utc::now);
    let mut apps = BTreeSet::new();
    let mut instances = BTreeSet::new();
    let mut sdks = BTreeSet::new();
    let mut versions = BTreeSet::new();
    let mut items: Vec<FlowItem> = rows
        .into_iter()
        .map(|r| {
            for (set, v) in [(&mut apps, &r.item.role), (&mut instances, &r.item.instance)] {
                if !v.is_empty() {
                    set.insert(v.clone());
                }
            }
            if !r.sdk.is_empty() {
                sdks.insert(r.sdk.clone());
            }
            if !r.app_version.is_empty() {
                versions.insert(r.app_version.clone());
            }
            let mut item = r.item;
            item.offset_ms = (r.time - start).num_microseconds().unwrap_or(0) as f64 / 1000.0;
            item
        })
        .collect();

    // Depth: follow parentId → id, with a guard against loops.
    let by_id: HashMap<String, usize> = items.iter().enumerate().filter(|(_, i)| !i.id.is_empty()).map(|(n, i)| (i.id.clone(), n)).collect();
    let depths: Vec<usize> = (0..items.len())
        .map(|n| {
            let mut depth = 0;
            let mut parent = items[n].parent_id.clone();
            while let Some(&p) = by_id.get(&parent) {
                if p == n || depth > 32 {
                    break;
                }
                depth += 1;
                parent = items[p].parent_id.clone();
            }
            depth
        })
        .collect();
    for (item, d) in items.iter_mut().zip(depths) {
        item.depth = d;
    }

    // The root: a request whose parent isn't in this flow (it came from outside, or from nowhere).
    let root = items.iter().position(|i| i.item_type == "request" && !by_id.contains_key(&i.parent_id));
    let status = items.iter().map(|i| i.level).max().unwrap_or(Level::Unknown);
    let duration_ms = root
        .and_then(|r| items[r].duration_ms)
        .unwrap_or_else(|| items.iter().map(|i| i.offset_ms + i.duration_ms.unwrap_or(0.0)).fold(0.0, f64::max));
    let title = items
        .iter()
        .find(|i| i.item_type == "exception")
        .map(|e| {
            let part = e.exception.first();
            let t = part.map(|p| p.type_name.as_str()).filter(|t| !t.is_empty()).unwrap_or(&e.detail);
            let m = part.map(|p| p.message.as_str()).filter(|m| !m.is_empty()).unwrap_or(&e.name);
            let first_line = m.lines().next().unwrap_or("");
            if t.is_empty() { first_line.to_string() } else { format!("{t}: {first_line}") }
        })
        .or_else(|| root.map(|r| items[r].name.clone()))
        .or_else(|| items.first().map(|i| i.name.lines().next().unwrap_or("").to_string()))
        .unwrap_or_default();

    Flow {
        operation_id,
        source_name: source_name.to_string(),
        started_at: start.to_rfc3339(),
        duration_ms,
        status,
        title: cap(&title, 300),
        root,
        apps: apps.into_iter().collect(),
        instances: instances.into_iter().collect(),
        sdks: sdks.into_iter().collect(),
        app_versions: versions.into_iter().collect(),
        items,
        truncated,
    }
}

async fn search_one(client: &Arm, name: String, app_id: String, kql: String, span: &'static str) -> Result<Vec<Flow>, AzError> {
    let v = client.post_json_url(&format!("{API}/{app_id}/query"), &json!({ "query": kql, "timespan": span })).await?;
    parse(&v, &name).map_err(|e| AzError::Parse(e.to_string()))
}

/// Searches each (name, AppId) source in parallel and merges the flows, newest first.
/// Fails only when every source failed.
pub async fn search(client: &Arm, sources: Vec<(String, String)>, id: &str, range_choice: &str) -> Result<Result<FlowResult, &'static str>, AzError> {
    let (kql, span) = match build(id, range_choice) {
        Ok(v) => v,
        Err(e) => return Ok(Err(e)),
    };
    let searched = sources.len();
    let jobs: Vec<_> = sources.into_iter().map(|(name, app_id)| search_one(client, name, app_id, kql.clone(), span)).collect();
    let results: Vec<Result<Vec<Flow>, AzError>> = stream::iter(jobs).buffer_unordered(PARALLEL).collect().await;
    let mut flows = Vec::new();
    let mut failed = 0;
    let mut first_error = None;
    for r in results {
        match r {
            Ok(f) => flows.extend(f),
            Err(e) => {
                failed += 1;
                first_error.get_or_insert(e);
            }
        }
    }
    if failed == searched {
        if let Some(e) = first_error {
            return Err(e);
        }
    }
    flows.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    flows.truncate(MAX_FLOWS);
    Ok(Ok(FlowResult { flows, searched, failed }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_shapes_correlation_ids_come_in() {
        for ok in [
            "4bf92f3577b34da6a3ce929d0e0e4736",
            "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0",
            "|4bf92f3577b34da6a3ce929d0e0e4736.00f067aa0ba902b7.",
            "0HN8:00000001",
            "req_abc.123",
        ] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in ["", "   ", "a b", "x\" | take 1", "a\nb", &"x".repeat(129), "drop;table"] {
            assert!(!valid_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn every_table_projects_the_same_columns() {
        let (kql, span) = build("abc-123", "7d").unwrap();
        assert_eq!(span, "P7D");
        assert!(kql.starts_with("let needle = \"abc-123\";"));
        assert!(kql.contains("tostring(customDimensions) has needle"));
        assert!(kql.contains("ago(7d) and isnotempty(operation_Id)"));
        assert_eq!(kql.matches("or (isempty(operation_Id) and tostring(customDimensions) has needle)").count(), 5);
        assert!(kql.contains("| top 5 by start desc"));
        assert!(kql.ends_with("| order by timestamp asc\n| take 501"));
        let tables: Vec<&str> = kql.split("\n  ").skip(1).collect();
        assert_eq!(tables.len(), 5);
        // Column names in a `project`, splitting only on commas outside brackets and quotes.
        let columns = |t: &str| -> Vec<String> {
            let projected = t.split("| project ").nth(1).unwrap();
            let (mut parts, mut current, mut depth, mut quoted) = (Vec::new(), String::new(), 0i32, false);
            for c in projected.chars() {
                match c {
                    '"' => quoted = !quoted,
                    '(' if !quoted => depth += 1,
                    ')' if !quoted => depth -= 1,
                    ',' if !quoted && depth == 0 => {
                        parts.push(std::mem::take(&mut current));
                        continue;
                    }
                    _ => {}
                }
                current.push(c);
            }
            parts.push(current);
            parts.iter().map(|c| c.split(" = ").next().unwrap().trim().trim_end_matches(')').to_string()).collect()
        };
        let first = columns(tables[0]);
        assert!(first.contains(&"itemType".to_string()) && first.contains(&"severity".to_string()));
        for t in &tables[1..] {
            assert_eq!(columns(t), first, "{t}");
        }
        assert_eq!(kql.matches("severity = toint(").count(), 5);
        assert_eq!(kql.matches(&format!("role = {APP_NAME}")).count(), 5);
        assert!(!kql.contains(" kind = "));
    }

    #[test]
    fn refuses_bad_ids_and_ranges() {
        assert!(build("x\" | take 1", "7d").is_err());
        assert!(build("abc", "90d").is_err());
        assert_eq!(build("abc", "").unwrap().1, "P7D");
    }

    fn sample() -> Value {
        json!({ "tables": [{ "columns": [
            { "name": "timestamp" }, { "name": "itemType" }, { "name": "name" }, { "name": "detail" }, { "name": "resultCode" },
            { "name": "success" }, { "name": "duration" }, { "name": "severity" }, { "name": "depType" }, { "name": "target" },
            { "name": "stack" }, { "name": "method" }, { "name": "assembly" }, { "name": "id" }, { "name": "parentId" },
            { "name": "operationId" }, { "name": "role" }, { "name": "instance" }, { "name": "operation" }, { "name": "props" },
            { "name": "sdk" }, { "name": "appVersion" }
        ], "rows": [
            ["2026-11-26T11:09:38.000Z", "request", "POST /api/payments", "https://x/api/payments", "503", false, 30012.0, 3, "", "", null, "", "",
             "span1", "op1", "op1", "payment-api", "inst-1", "POST /api/payments", {"CorrelationId": "c-1", "zeta": 2}, "dotnetc:2.23.0", "1.4.0"],
            ["2026-11-26T11:09:38.120Z", "dependency", "POST /charge", "POST https://gw/charge", "504", false, 29880.0, 3, "HTTP", "gw", null, "", "",
             "span2", "span1", "op1", "payment-api", "inst-1", "POST /api/payments", "{\"retry\":\"2\"}", "dotnetc:2.23.0", "1.4.0"],
            ["2026-11-26T11:10:08.010Z", "trace", "Gateway timed out", "", "", null, null, 2, "", "", null, "", "",
             "", "span1", "op1", "payment-api", "inst-1", "POST /api/payments", {}, "dotnetc:2.23.0", "1.4.0"],
            ["2026-11-26T11:10:08.012Z", "exception", "The gateway didn't answer", "System.TimeoutException", "", null, null, 3, "", "",
             [{ "type": "System.TimeoutException", "message": "The gateway didn't answer", "hint": "drop me",
                "parsedStack": [{ "level": 0, "method": "Gateway.ChargeAsync", "assembly": "Pay, Version=1", "fileName": "Gateway.cs", "line": 42 },
                                { "level": 1, "method": "PaymentsController.Post", "assembly": "Pay", "fileName": "", "line": 0 }] }],
             "Gateway.ChargeAsync", "Pay",
             "", "span1", "op1", "payment-api", "inst-1", "POST /api/payments", null, "dotnetc:2.23.0", "1.4.0"],
            ["2026-11-25T08:00:00.000Z", "request", "GET /health", "https://x/health", "200", true, 4.0, 1, "", "", null, "", "",
             "spanA", "op2", "op2", "student-hub", "inst-9", "GET /health", null, "node:3.0", ""]
        ]}]})
    }

    #[test]
    fn builds_flows_like_a_sentry_issue() {
        let flows = parse(&sample(), "appi-prod").unwrap();
        assert_eq!(flows.len(), 2);
        let f = &flows[0];
        assert_eq!(f.operation_id, "op1");
        assert_eq!(f.source_name, "appi-prod");
        assert_eq!(f.status, Level::Error);
        assert_eq!(f.title, "System.TimeoutException: The gateway didn't answer");
        assert_eq!(f.root, Some(0));
        assert_eq!(f.duration_ms, 30012.0);
        assert_eq!(f.apps, vec!["payment-api"]);
        assert_eq!(f.sdks, vec!["dotnetc:2.23.0"]);
        assert_eq!(f.app_versions, vec!["1.4.0"]);
        let depths: Vec<usize> = f.items.iter().map(|i| i.depth).collect();
        assert_eq!(depths, vec![0, 1, 1, 1]);
        assert_eq!(f.items[1].offset_ms, 120.0);
        assert_eq!(f.items[1].props[0].key, "retry");
        assert_eq!(f.items[0].props.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), vec!["CorrelationId", "zeta"]);
        assert_eq!(f.items[0].props[1].value, "2");
        let ex = &f.items[3].exception[0];
        assert_eq!(ex.frames.len(), 2);
        assert_eq!(ex.frames[0].line, Some(42));
        assert_eq!(ex.frames[1].line, None);
        assert_eq!(flows[1].title, "GET /health");
        assert_eq!(flows[1].status, Level::Ok);
    }

    #[test]
    fn falls_back_when_the_sdk_sent_no_stack() {
        let parts = exception_parts(&Value::Null, "System.Exception", "Boom", "Svc.Run", "Svc");
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].frames[0].method, "Svc.Run");
        let raw = exception_parts(&json!([{ "type": "Error", "message": "x", "stack": "Error: x\n    at f (a.js:1:2)" }]), "", "", "", "");
        assert!(raw[0].raw_stack.as_deref().unwrap().contains("a.js"));
        assert!(raw[0].frames.is_empty());
    }

    #[test]
    fn caps_long_values_and_property_counts() {
        let many: serde_json::Map<String, Value> = (0..80).map(|i| (format!("k{i:02}"), json!("v".repeat(3000)))).collect();
        let p = props(&Value::Object(many));
        assert_eq!(p.len(), MAX_PROPS);
        assert!(p[0].value.chars().count() <= MAX_VALUE + 2);
    }

    #[test]
    fn items_without_an_operation_form_their_own_group() {
        let mut v = sample();
        v["tables"][0]["rows"][4][15] = json!("");
        let flows = parse(&v, "x").unwrap();
        let loose = flows.iter().find(|f| f.operation_id.is_empty()).unwrap();
        assert_eq!(loose.items.len(), 1);
        assert_eq!(flows.iter().find(|f| f.operation_id == "op1").unwrap().items.len(), 4);
    }

    #[test]
    fn breaks_parent_loops() {
        let mut v = sample();
        v["tables"][0]["rows"][0][14] = json!("span2");
        let flows = parse(&v, "x").unwrap();
        assert!(flows[0].items.iter().all(|i| i.depth <= 33));
    }

    /// For trying the query by hand: `LL_ID=... cargo test print_flow_query -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_flow_query() {
        let id = std::env::var("LL_ID").unwrap_or_else(|_| "abc".into());
        let (kql, span) = build(&id, &std::env::var("LL_RANGE").unwrap_or_default()).unwrap();
        println!("{}", json!({ "query": kql, "timespan": span }));
    }
}
