//! The last check of each Azure account, and the list of accounts, kept on this computer so
//! the window can show them the moment it opens while a fresh check runs. They live in
//! Lamplighter's app-data folder, next to your own names. Key Vault item names are left out
//! of the copy on disk: a vault's items come back with the fresh check.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::{json, Value};

use crate::azure::auth::Tenant;
use crate::azure::secrets::is_guid;
use crate::model::Snapshot;

/// Bumped whenever what's saved changes shape; an older file is simply ignored.
const VERSION: u64 = 1;

pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn read(&self, name: &str) -> Option<Value> {
        let text = std::fs::read_to_string(self.dir.join(name)).ok()?;
        let mut saved: Value = serde_json::from_str(&text).ok()?;
        (saved["version"].as_u64() == Some(VERSION)).then(|| saved["data"].take())
    }

    /// Writes to a temporary file and renames it over the old one, so a crash can't leave half a file.
    /// A cache that can't be written only means a slower start next time, so failures are just logged.
    fn write<T: Serialize>(&self, name: &str, data: &T) {
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(&self.dir)?;
            let path = self.dir.join(name);
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec(&json!({ "version": VERSION, "data": data }))?)?;
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = result {
            eprintln!("[lamplighter] couldn't save the cache ({name}): {e}");
        }
    }

    pub fn tenants(&self) -> Option<Value> {
        self.read("tenants.json").filter(Value::is_array)
    }

    pub fn save_tenants(&self, tenants: &[Tenant]) {
        self.write("tenants.json", &tenants);
    }

    /// The last check of one account, or None if there isn't one (or the id isn't a tenant id).
    pub fn snapshot(&self, tenant_id: &str) -> Option<Value> {
        if !is_guid(tenant_id) {
            return None;
        }
        self.read(&format!("check-{}.json", tenant_id.to_lowercase())).filter(Value::is_object)
    }

    pub fn save_snapshot(&self, snapshot: &Snapshot) {
        if !is_guid(&snapshot.tenant_id) {
            return;
        }
        let Ok(mut value) = serde_json::to_value(snapshot) else { return };
        strip_vault_items(&mut value);
        self.write(&format!("check-{}.json", snapshot.tenant_id.to_lowercase()), &value);
    }
}

/// Key Vault item names stay out of the file.
fn strip_vault_items(snapshot: &mut Value) {
    if let Some(list) = snapshot["resources"].as_array_mut() {
        for r in list {
            if let Some(obj) = r.as_object_mut() {
                obj.remove("vaultItems");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TENANT: &str = "00000000-0000-0000-0000-0000000000a1";

    fn snapshot() -> Snapshot {
        Snapshot { tenant_id: TENANT.into(), checked_at: "2026-12-06T12:00:00Z".into(), subscription_count: 1, resources: Vec::new(), log_sources: Vec::new(), notes: vec!["n".into()] }
    }

    #[test]
    fn keeps_the_last_check_per_account() {
        let dir = std::env::temp_dir().join(format!("lamplighter-cache-{}", uuid::Uuid::new_v4()));
        let cache = Cache::new(dir.clone());
        assert!(cache.snapshot(TENANT).is_none());
        cache.save_snapshot(&snapshot());
        let back = cache.snapshot(TENANT).unwrap();
        assert_eq!(back["checkedAt"], "2026-12-06T12:00:00Z");
        assert_eq!(back["notes"][0], "n");
        // Ids that aren't tenant ids never become file names.
        assert!(cache.snapshot("../../etc/passwd").is_none());
        // A file from another version is ignored.
        std::fs::write(dir.join(format!("check-{TENANT}.json")), r#"{"version":0,"data":{}}"#).unwrap();
        assert!(cache.snapshot(TENANT).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn vault_item_names_stay_out_of_the_file() {
        let mut v = json!({ "resources": [{ "id": "a", "vaultItems": [{ "name": "secret-name" }] }, { "id": "b" }] });
        strip_vault_items(&mut v);
        assert!(v["resources"][0].get("vaultItems").is_none());
        assert_eq!(v["resources"][1]["id"], "b");
    }
}
