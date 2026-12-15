//! Everything Azure: signing in through the Azure CLI, calling Azure Resource Manager,
//! and turning what comes back into cards.

pub mod actions;
pub mod appsettings;
pub mod auth;
pub mod checks;
pub mod client;
pub mod directory;
pub mod flow;
pub mod identity;
pub mod inventory;
pub mod kql;
pub mod logs;
pub mod secrets;
pub mod stacks;
