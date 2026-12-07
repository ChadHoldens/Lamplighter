//! Your own limits: when CPU, memory, storage, server errors and expiry dates count as
//! "needs attention" or "urgent". Defaults for everything, plus overrides for one resource
//! (a production plan at 50% CPU, say). Kept in Lamplighter's app-data folder, so each
//! computer has its own. Every value is checked here; the page only ever proposes them.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::error::{AppError, ErrorKind};
use crate::nicknames::valid_key;

/// A percentage band: at `warning` it needs attention, at `urgent` it's urgent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub warning: f64,
    pub urgent: f64,
}

/// Server errors in 24 hours. `urgent` is optional: without it, errors only ever need attention.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ErrorBand {
    pub warning: f64,
    #[serde(default)]
    pub urgent: Option<f64>,
}

/// Days before an expiry date: at `warning` days it needs attention, at `urgent` days it's urgent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DayBand {
    pub warning: i64,
    pub urgent: i64,
}

/// Everything a check compares against.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    pub cpu: Band,
    pub memory: Band,
    pub storage: Band,
    pub errors: ErrorBand,
    pub expiry: DayBand,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            cpu: Band { warning: 80.0, urgent: 90.0 },
            memory: Band { warning: 80.0, urgent: 90.0 },
            storage: Band { warning: 80.0, urgent: 90.0 },
            errors: ErrorBand { warning: 100.0, urgent: None },
            expiry: DayBand { warning: 30, urgent: 7 },
        }
    }
}

/// One resource's own limits. Anything left out uses the defaults.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<Band>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Band>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<Band>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<ErrorBand>,
}

impl Overrides {
    fn is_empty(&self) -> bool {
        self.cpu.is_none() && self.memory.is_none() && self.storage.is_none() && self.errors.is_none()
    }
}

/// What's saved, and what the page is sent: the defaults and each resource's overrides,
/// keyed by lower-cased resource id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LimitSet {
    #[serde(default)]
    pub defaults: Limits,
    #[serde(default)]
    pub resources: BTreeMap<String, Overrides>,
}

impl LimitSet {
    /// The limits for one resource: its own where it has them, the defaults otherwise.
    pub fn for_resource(&self, id: &str) -> Limits {
        let mut l = self.defaults;
        if let Some(o) = self.resources.get(&id.to_lowercase()) {
            l.cpu = o.cpu.unwrap_or(l.cpu);
            l.memory = o.memory.unwrap_or(l.memory);
            l.storage = o.storage.unwrap_or(l.storage);
            l.errors = o.errors.unwrap_or(l.errors);
        }
        l
    }
}

/// The most resources that can have their own limits, so the file can't grow without end.
const MAX_OVERRIDES: usize = 2000;

fn whole(v: f64, low: f64, high: f64) -> f64 {
    if v.is_finite() { v.round().clamp(low, high) } else { low }
}

/// Whole percentages from 1 to 100, with urgent never below warning.
pub fn clean_band(b: Band) -> Band {
    let warning = whole(b.warning, 1.0, 100.0);
    let urgent = whole(b.urgent, 1.0, 100.0);
    Band { warning: warning.min(urgent), urgent: warning.max(urgent) }
}

/// At least one error; urgent, when set, never below warning.
pub fn clean_errors(b: ErrorBand) -> ErrorBand {
    let warning = whole(b.warning, 1.0, 1_000_000.0);
    match b.urgent.map(|u| whole(u, 1.0, 1_000_000.0)) {
        Some(u) => ErrorBand { warning: warning.min(u), urgent: Some(warning.max(u)) },
        None => ErrorBand { warning, urgent: None },
    }
}

/// From 1 to 90 days (expiry dates are listed 90 days ahead), with urgent never above warning.
pub fn clean_days(b: DayBand) -> DayBand {
    let warning = b.warning.clamp(1, 90);
    let urgent = b.urgent.clamp(1, 90);
    DayBand { warning: warning.max(urgent), urgent: warning.min(urgent) }
}

pub fn clean_limits(l: Limits) -> Limits {
    Limits {
        cpu: clean_band(l.cpu),
        memory: clean_band(l.memory),
        storage: clean_band(l.storage),
        errors: clean_errors(l.errors),
        expiry: clean_days(l.expiry),
    }
}

pub fn clean_overrides(o: Overrides) -> Overrides {
    Overrides {
        cpu: o.cpu.map(clean_band),
        memory: o.memory.map(clean_band),
        storage: o.storage.map(clean_band),
        errors: o.errors.map(clean_errors),
    }
}

pub struct LimitStore {
    path: PathBuf,
    set: Mutex<LimitSet>,
}

impl LimitStore {
    pub fn load(path: PathBuf) -> Self {
        let saved: LimitSet = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let set = LimitSet {
            defaults: clean_limits(saved.defaults),
            resources: saved
                .resources
                .into_iter()
                .filter(|(k, _)| valid_key(k))
                .map(|(k, o)| (k.to_lowercase(), clean_overrides(o)))
                .filter(|(_, o)| !o.is_empty())
                .take(MAX_OVERRIDES)
                .collect(),
        };
        Self { path, set: Mutex::new(set) }
    }

    pub async fn all(&self) -> LimitSet {
        self.set.lock().await.clone()
    }

    /// New defaults (None goes back to Lamplighter's own). Returns everything, as saved.
    pub async fn set_defaults(&self, defaults: Option<Limits>) -> Result<LimitSet, AppError> {
        let mut set = self.set.lock().await;
        set.defaults = clean_limits(defaults.unwrap_or_default());
        self.save(&set)?;
        Ok(set.clone())
    }

    /// One resource's own limits; None (or nothing set) goes back to the defaults.
    pub async fn set_resource(&self, id: &str, overrides: Option<Overrides>) -> Result<LimitSet, AppError> {
        if !valid_key(id) {
            return Err(AppError::new(ErrorKind::InvalidRequest, "set_resource_limits: bad resource id"));
        }
        let mut set = self.set.lock().await;
        let key = id.to_lowercase();
        match overrides.map(clean_overrides).filter(|o| !o.is_empty()) {
            Some(o) => {
                if !set.resources.contains_key(&key) && set.resources.len() >= MAX_OVERRIDES {
                    return Err(AppError::new(ErrorKind::InvalidRequest, "set_resource_limits: too many resources with their own limits"));
                }
                set.resources.insert(key, o);
            }
            None => {
                set.resources.remove(&key);
            }
        }
        self.save(&set)?;
        Ok(set.clone())
    }

    /// Writes to a temporary file and renames it over the old one, so a crash can't leave half a file.
    fn save(&self, set: &LimitSet) -> Result<(), AppError> {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = self.path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(set)?)?;
            std::fs::rename(&tmp, &self.path)
        };
        write().map_err(|e| AppError::new(ErrorKind::Storage, format!("saving limits: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_are_whole_percentages_in_order() {
        assert_eq!(clean_band(Band { warning: 50.4, urgent: 75.6 }), Band { warning: 50.0, urgent: 76.0 });
        assert_eq!(clean_band(Band { warning: 95.0, urgent: 60.0 }), Band { warning: 60.0, urgent: 95.0 });
        assert_eq!(clean_band(Band { warning: -5.0, urgent: 400.0 }), Band { warning: 1.0, urgent: 100.0 });
        assert_eq!(clean_band(Band { warning: f64::NAN, urgent: f64::INFINITY }), Band { warning: 1.0, urgent: 1.0 });
    }

    #[test]
    fn errors_and_days_are_kept_sensible() {
        assert_eq!(clean_errors(ErrorBand { warning: 0.0, urgent: None }), ErrorBand { warning: 1.0, urgent: None });
        assert_eq!(clean_errors(ErrorBand { warning: 500.0, urgent: Some(50.0) }), ErrorBand { warning: 50.0, urgent: Some(500.0) });
        assert_eq!(clean_days(DayBand { warning: 3, urgent: 14 }), DayBand { warning: 14, urgent: 3 });
        assert_eq!(clean_days(DayBand { warning: 400, urgent: 0 }), DayBand { warning: 90, urgent: 1 });
    }

    #[test]
    fn a_resource_uses_its_own_limits_and_the_defaults_for_the_rest() {
        let mut set = LimitSet::default();
        set.resources.insert(
            "/subscriptions/s/resourcegroups/rg/providers/microsoft.web/serverfarms/plan".into(),
            Overrides { cpu: Some(Band { warning: 50.0, urgent: 70.0 }), ..Default::default() },
        );
        let l = set.for_resource("/subscriptions/S/resourceGroups/RG/providers/Microsoft.Web/serverfarms/plan");
        assert_eq!(l.cpu, Band { warning: 50.0, urgent: 70.0 });
        assert_eq!(l.memory, Limits::default().memory);
        assert_eq!(set.for_resource("/subscriptions/s/other"), Limits::default());
    }

    #[test]
    fn saves_and_loads_again() {
        let dir = std::env::temp_dir().join(format!("lamplighter-limits-{}", uuid::Uuid::new_v4()));
        let path = dir.join("limits.json");
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let store = LimitStore::load(path.clone());
            let d = Limits { cpu: Band { warning: 60.0, urgent: 85.0 }, ..Default::default() };
            store.set_defaults(Some(d)).await.unwrap();
            store
                .set_resource("/subscriptions/s/resourceGroups/rg/providers/Microsoft.Web/serverfarms/p", Some(Overrides { memory: Some(Band { warning: 40.0, urgent: 50.0 }), ..Default::default() }))
                .await
                .unwrap();
            assert!(store.set_resource("not a resource", Some(Overrides::default())).await.is_err());
            let again = LimitStore::load(path.clone()).all().await;
            assert_eq!(again.defaults.cpu.warning, 60.0);
            assert_eq!(again.resources.len(), 1);
            // Clearing a resource's own limits removes it from the file.
            store.set_resource("/subscriptions/s/resourceGroups/rg/providers/Microsoft.Web/serverfarms/p", None).await.unwrap();
            assert!(LimitStore::load(path.clone()).all().await.resources.is_empty());
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
