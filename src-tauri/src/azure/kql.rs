//! Log Search's KQL mode: a query the person writes, run on one Application Insights resource
//! with their own access. The query API only reads (it won't run control commands), so a
//! query can't change anything. As with the filtered search, neither the query nor what it
//! finds is written to Lamplighter's log, and results are only shown in the window.

use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use super::client::{Arm, AzError};

const API: &str = "https://api.applicationinsights.io/v1/apps";
pub const MAX_QUERY: usize = 20_000;
pub const MAX_ROWS: usize = 500;
const MAX_COLUMNS: usize = 100;
const MAX_CELL: usize = 8_000;
const MAX_PROBLEM: usize = 600;
/// How long a query may run before Lamplighter stops waiting for it.
pub const WAIT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Column {
    pub name: String,
    /// Kusto's type: string, datetime, long, int, real, bool, dynamic, guid, timespan, decimal.
    #[serde(rename = "type")]
    pub kind: String,
}

/// Where a query went wrong, in Azure's words. 1-based; absent when Azure doesn't say.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Problem {
    pub message: String,
    pub line: Option<u64>,
    pub column: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct KqlResult {
    pub columns: Vec<Column>,
    /// Each cell as text (numbers, true/false, JSON for dynamic values), or null.
    pub rows: Vec<Vec<Option<String>>>,
    /// Rows the query returned, of which at most MAX_ROWS are here.
    pub total: usize,
    pub truncated: bool,
    /// Why the query didn't run, or (with rows) why it only partly did.
    pub problem: Option<Problem>,
}

impl KqlResult {
    fn problem(message: impl Into<String>) -> Self {
        Self { problem: Some(Problem { message: message.into(), line: None, column: None }), ..Default::default() }
    }
}

/// The API's timespan for a Time choice. The query's own `ago()` filters can only narrow it.
pub fn timespan(range: &str) -> Option<&'static str> {
    match range {
        "1h" => Some("PT1H"),
        "24h" | "" => Some("P1D"),
        "7d" => Some("P7D"),
        "30d" => Some("P30D"),
        _ => None,
    }
}

/// Why a query can't be sent as it is, before asking Azure.
pub fn refuse(query: &str) -> Option<&'static str> {
    let first = query.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("//"));
    match first {
        None => Some("Write a query first."),
        _ if query.chars().count() > MAX_QUERY => Some("That query is too long: 20,000 characters at most."),
        Some(l) if l.starts_with('.') => Some("Control commands (the ones starting with a dot) can’t run here: queries only."),
        _ => None,
    }
}

fn clean(s: &str, max: usize) -> String {
    let mut out: String = s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(max).collect();
    if s.chars().count() > max {
        out.push_str(" …");
    }
    out
}

fn cell(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(clean(s, MAX_CELL)),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        other => Some(clean(&other.to_string(), MAX_CELL)),
    }
}

/// Reads the API's { tables: [{ columns: [{ name, type }], rows }] } answer: the first table,
/// which is the query's result. A 200 can still carry an error (a partial result).
pub fn parse(v: &Value) -> KqlResult {
    let table = &v["tables"][0];
    let columns: Vec<Column> = table["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_COLUMNS)
        .map(|c| Column {
            name: clean(c["name"].as_str().unwrap_or(""), 200),
            kind: clean(c["type"].as_str().unwrap_or("string"), 20),
        })
        .collect();
    let all = table["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
    let rows = all
        .iter()
        .take(MAX_ROWS)
        .map(|r| (0..columns.len()).map(|i| cell(&r[i])).collect())
        .collect();
    let problem = v.get("error").filter(|e| e.is_object()).map(problem_in);
    KqlResult { columns, rows, total: all.len(), truncated: all.len() > MAX_ROWS, problem }
}

/// The most specific message in Azure's nested { error: { innererror: { innererror } } },
/// with the line and column where it says (both 1-based; syntax errors have them, name
/// errors don't).
pub fn problem_in(error: &Value) -> Problem {
    let mut message = None;
    let (mut line, mut column) = (None, None);
    let mut at = Some(error);
    while let Some(e) = at {
        if let Some(m) = e["message"].as_str().filter(|m| !m.trim().is_empty()) {
            message = Some(m);
        }
        line = e["line"].as_u64().or(line);
        column = e["pos"].as_u64().or(column);
        at = e.get("innererror").filter(|i| i.is_object());
    }
    Problem {
        message: clean(message.unwrap_or("Application Insights couldn’t run that query."), MAX_PROBLEM),
        line,
        column,
    }
}

pub async fn run(client: &Arm, app_id: &str, query: &str, timespan: &str) -> Result<KqlResult, AzError> {
    if let Some(why) = refuse(query) {
        return Ok(KqlResult::problem(why));
    }
    let url = format!("{API}/{app_id}/query");
    let body = json!({ "query": query, "timespan": timespan });
    match tokio::time::timeout(WAIT, client.post_query(&url, &body)).await {
        Err(_) => Ok(KqlResult::problem(
            "The query was still running after 2 minutes, so Lamplighter stopped waiting. Try a shorter time range, or filter earlier in the query.",
        )),
        Ok(Ok(Ok(v))) => Ok(parse(&v)),
        Ok(Ok(Err(bad))) => Ok(KqlResult { problem: Some(problem_in(&bad["error"])), ..Default::default() }),
        Ok(Err(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_empty_long_and_control_commands() {
        assert!(refuse("").is_some());
        assert!(refuse("  \n// just a note\n").is_some());
        assert!(refuse(".show tables").is_some());
        assert!(refuse("// note\n  .drop table requests").is_some());
        assert!(refuse(&"x".repeat(MAX_QUERY + 1)).is_some());
        assert_eq!(refuse("requests | take 10"), None);
        assert_eq!(refuse("let x = 1;\nrequests | where duration > x"), None);
        assert_eq!(refuse("traces | where message has \".show\""), None);
    }

    #[test]
    fn time_choices() {
        assert_eq!(timespan("1h"), Some("PT1H"));
        assert_eq!(timespan("30d"), Some("P30D"));
        assert_eq!(timespan("90d"), None);
    }

    #[test]
    fn reads_any_columns_as_text() {
        let v = json!({ "tables": [{ "name": "PrimaryResult",
            "columns": [{ "name": "timestamp", "type": "datetime" }, { "name": "n", "type": "long" },
                        { "name": "ok", "type": "bool" }, { "name": "props", "type": "dynamic" }, { "name": "note", "type": "string" }],
            "rows": [
                ["2026-12-01T16:58:28.861Z", 42, true, { "Application": "DocStore (Production)" }, "two\nlines\u{7}"],
                [null, 1.5, false, "[1,2]", null]
            ] }] });
        let r = parse(&v);
        assert_eq!(r.columns.len(), 5);
        assert_eq!(r.columns[0], Column { name: "timestamp".into(), kind: "datetime".into() });
        assert_eq!(r.rows[0][1].as_deref(), Some("42"));
        assert_eq!(r.rows[0][2].as_deref(), Some("true"));
        assert_eq!(r.rows[0][3].as_deref(), Some("{\"Application\":\"DocStore (Production)\"}"));
        assert_eq!(r.rows[0][4].as_deref(), Some("two\nlines"));
        assert_eq!(r.rows[1][0], None);
        assert_eq!(r.rows[1][1].as_deref(), Some("1.5"));
        assert_eq!((r.total, r.truncated, r.problem), (2, false, None));
    }

    #[test]
    fn keeps_the_first_five_hundred_rows() {
        let rows: Vec<Value> = (0..=MAX_ROWS).map(|i| json!([i])).collect();
        let r = parse(&json!({ "tables": [{ "columns": [{ "name": "i", "type": "int" }], "rows": rows }] }));
        assert_eq!(r.rows.len(), MAX_ROWS);
        assert_eq!(r.total, MAX_ROWS + 1);
        assert!(r.truncated);
        let long = "y".repeat(MAX_CELL + 10);
        let r = parse(&json!({ "tables": [{ "columns": [{ "name": "s", "type": "string" }], "rows": [[long]] }] }));
        assert!(r.rows[0][0].as_deref().unwrap().ends_with(" …"));
    }

    #[test]
    fn says_where_a_query_went_wrong() {
        // Azure's answer to a query that used `last` as a column name.
        let bad = json!({ "message": "The request had some invalid properties", "code": "BadArgumentError",
            "innererror": { "code": "SyntaxError", "message": "A recognition error occurred in the query.",
                "innererror": { "code": "SYN0002", "message": "Query could not be parsed at 'last' on line [1,137]",
                    "line": 1, "pos": 137, "token": "last" } } });
        let p = problem_in(&bad);
        assert_eq!(p.message, "Query could not be parsed at 'last' on line [1,137]");
        assert_eq!((p.line, p.column), (Some(1), Some(137)));
        let p = problem_in(&json!({ "code": "X" }));
        assert_eq!(p.message, "Application Insights couldn’t run that query.");
        assert_eq!(p.line, None);
    }

    #[test]
    fn a_partial_result_keeps_its_rows_and_says_why() {
        let v = json!({ "tables": [{ "columns": [{ "name": "i", "type": "int" }], "rows": [[1]] }],
            "error": { "code": "PartialError", "message": "There were some errors when processing your query.",
                "innererror": { "message": "Query result set has exceeded the internal data size limit" } } });
        let r = parse(&v);
        assert_eq!(r.rows.len(), 1);
        assert_eq!(r.problem.unwrap().message, "Query result set has exceeded the internal data size limit");
    }
}
