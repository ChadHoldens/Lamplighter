//! Runtime support dates. Azure publishes an end-of-life date for every App Service
//! runtime in its "web app stacks" list, so Lamplighter reads it instead of keeping its own table.

use std::collections::HashMap;

use chrono::NaiveDate;
use serde_json::Value;

pub const STACKS_PATH: &str = "/providers/Microsoft.Web/webAppStacks?api-version=2023-12-01";

#[derive(Debug, Default)]
pub struct StackTable {
    end_of_life: HashMap<String, NaiveDate>,
}

impl StackTable {
    /// Walks the whole response and keeps every `runtimeVersion` that has an `endOfLifeDate`,
    /// so small changes to the response's nesting don't break it.
    pub fn from_json(v: &Value) -> Self {
        let mut t = Self::default();
        walk(v, &mut t.end_of_life);
        t
    }

    pub fn end_of_life(&self, runtime: &str) -> Option<NaiveDate> {
        self.end_of_life.get(&normalise(runtime)).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.end_of_life.is_empty()
    }
}

fn walk(v: &Value, out: &mut HashMap<String, NaiveDate>) {
    match v {
        Value::Object(map) => {
            if let (Some(Value::String(rt)), Some(Value::String(date))) = (map.get("runtimeVersion"), map.get("endOfLifeDate")) {
                if let Some(d) = date.get(..10).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) {
                    out.entry(normalise(rt)).or_insert(d);
                }
            }
            map.values().for_each(|x| walk(x, out));
        }
        Value::Array(items) => items.iter().for_each(|x| walk(x, out)),
        _ => {}
    }
}

fn normalise(runtime: &str) -> String {
    runtime.trim().to_ascii_uppercase()
}

/// The runtime a site runs: `linuxFxVersion` on Linux ("DOTNETCORE|8.0"), or the .NET
/// version on Windows ("v8.0"). Windows apps on .NET Framework 4.x return None: that
/// framework is supported for as long as Windows is.
pub fn site_runtime(linux_fx: Option<&str>, net_framework: Option<&str>) -> Option<String> {
    if let Some(fx) = linux_fx.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(fx.to_string());
    }
    let v = net_framework?.trim();
    let major: u32 = v.strip_prefix(['v', 'V'])?.split('.').next()?.parse().ok()?;
    (major >= 5).then(|| v.to_string())
}

/// "DOTNETCORE|8.0" → ".NET 8", "NODE|22-lts" → "Node 22 LTS", "v8.0" → ".NET 8".
pub fn runtime_label(runtime: &str) -> String {
    let runtime = runtime.trim();
    let trim_zero = |v: &str| v.strip_suffix(".0").unwrap_or(v).to_string();
    if let Some((stack, version)) = runtime.split_once('|') {
        let version = version.trim();
        return match stack.to_ascii_uppercase().as_str() {
            "DOTNETCORE" | "DOTNET" | "DOTNET-ISOLATED" => format!(".NET {}", trim_zero(version)),
            "NODE" => {
                let v = version.trim_start_matches('~').to_ascii_lowercase();
                match v.strip_suffix("-lts") {
                    Some(n) => format!("Node {n} LTS"),
                    None => format!("Node {v}"),
                }
            }
            "PHP" => format!("PHP {version}"),
            "PYTHON" => format!("Python {version}"),
            "JAVA" => format!("Java {}", version.split('-').next().unwrap_or(version)),
            "DOCKER" | "COMPOSE" => "Container".to_string(),
            other => format!("{other} {version}"),
        };
    }
    match runtime.strip_prefix(['v', 'V']) {
        Some(v) => format!(".NET {}", trim_zero(v)),
        None => runtime.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_end_of_life_dates_wherever_they_sit() {
        let v = json!({ "value": [{ "properties": { "majorVersions": [{ "minorVersions": [
            { "stackSettings": {
                "linuxRuntimeSettings": { "runtimeVersion": "DOTNETCORE|8.0", "endOfLifeDate": "2026-11-10T00:00:00Z" },
                "windowsRuntimeSettings": { "runtimeVersion": "v8.0", "endOfLifeDate": "2026-11-10T00:00:00Z" } } },
            { "stackSettings": { "linuxRuntimeSettings": { "runtimeVersion": "NODE|22-lts", "endOfLifeDate": "2027-04-30T00:00:00Z" } } },
            { "stackSettings": { "linuxRuntimeSettings": { "runtimeVersion": "PHP|8.4" } } }
        ]}]}}]});
        let t = StackTable::from_json(&v);
        let nov10 = NaiveDate::from_ymd_opt(2026, 11, 10).unwrap();
        assert_eq!(t.end_of_life("dotnetcore|8.0"), Some(nov10));
        assert_eq!(t.end_of_life("v8.0"), Some(nov10));
        assert_eq!(t.end_of_life("NODE|22-lts"), NaiveDate::from_ymd_opt(2027, 4, 30));
        assert_eq!(t.end_of_life("PHP|8.4"), None);
        assert!(!t.is_empty());
    }

    #[test]
    fn labels_runtimes_the_way_people_say_them() {
        assert_eq!(runtime_label("DOTNETCORE|8.0"), ".NET 8");
        assert_eq!(runtime_label("DOTNETCORE|10.0"), ".NET 10");
        assert_eq!(runtime_label("NODE|22-lts"), "Node 22 LTS");
        assert_eq!(runtime_label("PHP|8.3"), "PHP 8.3");
        assert_eq!(runtime_label("PYTHON|3.12"), "Python 3.12");
        assert_eq!(runtime_label("JAVA|17-java17"), "Java 17");
        assert_eq!(runtime_label("DOCKER|nginx:latest"), "Container");
        assert_eq!(runtime_label("v8.0"), ".NET 8");
    }

    #[test]
    fn picks_the_linux_runtime_or_a_modern_dotnet_version() {
        assert_eq!(site_runtime(Some("NODE|20-lts"), Some("v4.0")).as_deref(), Some("NODE|20-lts"));
        assert_eq!(site_runtime(Some(""), Some("v8.0")).as_deref(), Some("v8.0"));
        assert_eq!(site_runtime(None, Some("v4.0")), None);
        assert_eq!(site_runtime(None, None), None);
    }
}
