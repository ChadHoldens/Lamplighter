//! Restart, stop and start for App Services, Function Apps and Standard Logic Apps.
//! The first things Lamplighter changes in Azure, so they're kept narrow: one site at a time,
//! only sites the last check listed, and the window asks before Restart and Stop.

use std::collections::{HashMap, HashSet};

use tokio::sync::Mutex;

use super::client::{Arm, AzError};
use crate::model::Action;

const SITE_API: &str = "2023-12-01";

impl Action {
    pub fn verb(self) -> &'static str {
        match self {
            Self::Restart => "restart",
            Self::Stop => "stop",
            Self::Start => "start",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "restart" => Some(Self::Restart),
            "stop" => Some(Self::Stop),
            "start" => Some(Self::Start),
            _ => None,
        }
    }
}

/// What a site's buttons offer: a stopped site can only be started.
pub fn available(state: Option<&str>) -> Vec<Action> {
    match state {
        Some(s) if s.eq_ignore_ascii_case("Stopped") => vec![Action::Start],
        _ => vec![Action::Restart, Action::Stop],
    }
}

/// "/subscriptions/{id}/resourceGroups/{rg}/providers/Microsoft.Web/sites/{name}",
/// optionally followed by "/slots/{slot}", and nothing more.
pub fn is_site_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('/').collect();
    let safe = |s: &str| !s.is_empty() && s != "." && s != ".." && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.()".contains(c));
    let slot_ok = match parts.len() {
        9 => true,
        11 => parts[9].eq_ignore_ascii_case("slots") && safe(parts[10]),
        _ => false,
    };
    slot_ok
        && parts[0].is_empty()
        && parts[1].eq_ignore_ascii_case("subscriptions")
        && safe(parts[2])
        && parts[3].eq_ignore_ascii_case("resourceGroups")
        && safe(parts[4])
        && parts[5].eq_ignore_ascii_case("providers")
        && parts[6].eq_ignore_ascii_case("Microsoft.Web")
        && parts[7].eq_ignore_ascii_case("sites")
        && safe(parts[8])
}

/// Sites each tenant's last check listed. Actions are refused for anything else,
/// whatever the page sends.
#[derive(Default)]
pub struct KnownSites(Mutex<HashMap<String, HashSet<String>>>);

impl KnownSites {
    pub async fn replace(&self, tenant_id: &str, ids: impl IntoIterator<Item = String>) {
        let ids = ids.into_iter().map(|id| id.to_lowercase()).collect();
        self.0.lock().await.insert(tenant_id.to_string(), ids);
    }

    pub async fn contains(&self, tenant_id: &str, id: &str) -> bool {
        self.0.lock().await.get(tenant_id).is_some_and(|ids| ids.contains(&id.to_lowercase()))
    }
}

/// Sends the action. Azure answers as soon as it has accepted it; the site takes a little
/// longer to come back, which the next check shows.
pub async fn run(arm: &Arm, site_id: &str, action: Action) -> Result<(), AzError> {
    arm.post_empty(&format!("{site_id}/{}?api-version={SITE_API}", action.verb())).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: &str = "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/rg-app(1)/providers/Microsoft.Web/sites/tuition-api";

    #[test]
    fn accepts_only_plain_site_ids() {
        assert!(is_site_id(SITE));
        assert!(is_site_id(&SITE.to_lowercase()));
        assert!(is_site_id(&format!("{SITE}/slots/staging")));
        assert!(!is_site_id(&format!("{SITE}/slots/")));
        assert!(!is_site_id(&format!("{SITE}/slots/..")));
        assert!(!is_site_id(&format!("{SITE}/config/web")));
        assert!(!is_site_id(&format!("{SITE}/slots/staging/config")));
        assert!(!is_site_id(&SITE.replace("Microsoft.Web/sites", "Microsoft.Web/serverfarms")));
        assert!(!is_site_id(&SITE.replace("tuition-api", "tuition-api?x=1")));
        assert!(!is_site_id(&SITE.replace("tuition-api", "")));
        assert!(!is_site_id("/subscriptions/x/resourceGroups/rg/providers/Microsoft.Web/sites/../../other"));
        assert!(!is_site_id("https://management.azure.com/subscriptions/x"));
    }

    #[test]
    fn offers_start_only_when_stopped() {
        assert_eq!(available(Some("Stopped")), vec![Action::Start]);
        assert_eq!(available(Some("Running")), vec![Action::Restart, Action::Stop]);
        assert_eq!(available(None), vec![Action::Restart, Action::Stop]);
        assert_eq!(Action::parse("restart"), Some(Action::Restart));
        assert_eq!(Action::parse("delete"), None);
    }

    #[tokio::test]
    async fn remembers_sites_per_tenant() {
        let known = KnownSites::default();
        known.replace("t1", [SITE.to_string()]).await;
        assert!(known.contains("t1", &SITE.to_uppercase()).await);
        assert!(!known.contains("t2", SITE).await);
        known.replace("t1", Vec::<String>::new()).await;
        assert!(!known.contains("t1", SITE).await);
    }
}
