//! Your own names for resources ("Tuition API (prod)" instead of "x100-tuit-api-cc").
//! Azure can't rename an App Service, so these live only on this computer, in Lamplighter's
//! app-data folder, keyed by resource id. Each person's copy keeps its own.

use std::collections::BTreeMap;
use std::path::PathBuf;

use tokio::sync::Mutex;

use crate::error::{AppError, ErrorKind};

pub const MAX_LEN: usize = 80;

pub struct Nicknames {
    path: PathBuf,
    names: Mutex<BTreeMap<String, String>>,
}

/// Trimmed, control characters removed, at most `MAX_LEN` characters. Empty means "use the Azure name".
pub fn clean(name: &str) -> Option<String> {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).collect();
    let cleaned: String = cleaned.trim().chars().take(MAX_LEN).collect();
    let cleaned = cleaned.trim().to_string();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Resource ids and app registration ids only, so the file can't fill with junk keys.
pub fn valid_key(id: &str) -> bool {
    (id.starts_with("/subscriptions/") || id.starts_with("/applications/"))
        && id.len() <= 600
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.()".contains(c))
}

impl Nicknames {
    pub fn load(path: PathBuf) -> Self {
        let names = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<BTreeMap<String, String>>(&text).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|(k, _)| valid_key(k))
            .filter_map(|(k, v)| clean(&v).map(|v| (k.to_lowercase(), v)))
            .collect();
        Self { path, names: Mutex::new(names) }
    }

    pub async fn all(&self) -> BTreeMap<String, String> {
        self.names.lock().await.clone()
    }

    /// Sets or clears (None or blank) a name, saves the file, and returns every name.
    pub async fn set(&self, id: &str, name: Option<&str>) -> Result<BTreeMap<String, String>, AppError> {
        if !valid_key(id) {
            return Err(AppError::new(ErrorKind::InvalidRequest, "set_nickname: bad resource id"));
        }
        let mut names = self.names.lock().await;
        let key = id.to_lowercase();
        match name.and_then(clean) {
            Some(n) => names.insert(key, n),
            None => names.remove(&key),
        };
        self.save(&names).map_err(|e| AppError::new(ErrorKind::Storage, format!("saving nicknames: {e}")))?;
        Ok(names.clone())
    }

    /// Writes to a temporary file and renames it over the old one, so a crash can't leave half a file.
    fn save(&self, names: &BTreeMap<String, String>) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(names)?)?;
        std::fs::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_names() {
        assert_eq!(clean("  Tuition API (prod) ").as_deref(), Some("Tuition API (prod)"));
        assert_eq!(clean("a\u{0}b\nc").as_deref(), Some("abc"));
        assert_eq!(clean("   "), None);
        assert_eq!(clean(&"x".repeat(200)).unwrap().chars().count(), MAX_LEN);
        assert_eq!(clean("Café · 2"), Some("Café · 2".to_string()));
    }

    #[test]
    fn only_accepts_resource_ids_as_keys() {
        assert!(valid_key("/subscriptions/s/resourceGroups/rg/providers/Microsoft.Web/sites/app"));
        assert!(valid_key("/applications/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"));
        assert!(!valid_key("../../etc/passwd"));
        assert!(!valid_key("/subscriptions/s/<script>"));
    }

    #[tokio::test]
    async fn saves_reloads_and_clears() {
        let dir = std::env::temp_dir().join(format!("lamplighter-test-{}", uuid::Uuid::new_v4().simple()));
        let path = dir.join("nicknames.json");
        let id = "/subscriptions/S/resourceGroups/RG/providers/Microsoft.Web/sites/x100-app";

        let store = Nicknames::load(path.clone());
        store.set(id, Some(" Tuition API ")).await.unwrap();
        let reloaded = Nicknames::load(path.clone());
        assert_eq!(reloaded.all().await.get(&id.to_lowercase()).map(String::as_str), Some("Tuition API"));

        reloaded.set(id, Some("")).await.unwrap();
        assert!(Nicknames::load(path.clone()).all().await.is_empty());
        assert!(store.set("bad key", Some("x")).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
