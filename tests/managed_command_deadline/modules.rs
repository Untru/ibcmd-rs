#[path = "../../crates/ibcmd-mssql-live/src/mssql_managed_worker/child.rs"]
pub(super) mod child;
#[path = "../../crates/ibcmd-mssql-live/src/mssql_managed_worker/command.rs"]
pub(super) mod command;
#[path = "../../crates/ibcmd-mssql-live/src/mssql_managed_worker/identity.rs"]
mod identity;
#[cfg(windows)]
#[path = "../../crates/ibcmd-mssql-live/src/mssql_managed_worker/paths.rs"]
mod paths;
#[cfg(windows)]
#[path = "../../crates/ibcmd-mssql-live/src/mssql_managed_worker/native/quarantine.rs"]
mod quarantine;

use identity::ProcessIdentity;
