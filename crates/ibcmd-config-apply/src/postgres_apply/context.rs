//! Existing module publication facts from the complete held PostgreSQL lockset.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::physical::{self, Definition, TableState};
use crate::{
    portable::{self, ChangeContext},
    snapshot::ConfigurationSnapshot,
    sql::postgres::PgConnection,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Database {
    name: String,
    oid: i64,
    address: String,
    port: i64,
}

fn database(connection: &mut PgConnection) -> Result<Database> {
    let mut value = None;
    physical::query_on(
        connection,
        "SELECT pg_catalog.current_database()::pg_catalog.text, oid::bigint, coalesce(pg_catalog.inet_server_addr()::pg_catalog.text,''), coalesce(pg_catalog.inet_server_port(),0) FROM pg_catalog.pg_database WHERE datname=pg_catalog.current_database()",
        &[],
        &mut |mut row| {
            ensure!(
                row.values.len() == 4 && value.is_none(),
                "ambiguous PostgreSQL database identity"
            );
            value = Some(Database {
                name: row.take_text(0)?,
                oid: row.i64(1)?,
                address: row.take_text(2)?,
                port: row.i64(3)?,
            });
            Ok(())
        },
    )?;
    value.context("missing PostgreSQL database identity")
}

pub(super) struct PhysicalContext<'a> {
    database: Database,
    profile: BootstrapProfile,
    inventory: &'a BTreeSet<String>,
    core: &'a [Definition],
    preserved: &'a [TableState],
}

impl<'a> PhysicalContext<'a> {
    pub(super) fn read(
        connection: &mut PgConnection,
        profile: BootstrapProfile,
        inventory: &'a BTreeSet<String>,
        core: &'a [Definition],
        preserved: &'a [TableState],
    ) -> Result<Self> {
        // Active or pending extension state has its own publication protocol.
        // The existing first-application extension guards stay independent.
        // The common executor has already checked ConfigCAS and the two
        // ordinary extension-info tables in this same transaction.
        for name in ["_extensionsrestruct", "_extensionsrestructngs"] {
            ensure!(
                inventory.contains(name) && physical::row_count(connection, name)? == 0,
                "existing PostgreSQL module publication has unresolved extension state {name}"
            );
        }
        Ok(Self {
            database: database(connection)?,
            profile,
            inventory,
            core,
            preserved,
        })
    }

    pub(super) fn binding(&self, source: &ConfigurationSnapshot) -> Result<String> {
        let mut digest = Sha256::new();
        digest.update(source.fingerprint()?);
        let profile = match self.profile {
            BootstrapProfile::Platform83 => "8.3.27",
            BootstrapProfile::Platform85 => "8.5.1",
        };
        digest.update(serde_json::to_vec(&(
            &self.database,
            profile,
            self.inventory,
            self.core,
            self.preserved,
        ))?);
        Ok(format!("{:x}", digest.finalize()))
    }

    pub(super) fn require_database(&self, connection: &mut PgConnection) -> Result<()> {
        ensure!(
            database(connection)? == self.database,
            "PostgreSQL publication database identity changed"
        );
        Ok(())
    }

    pub(super) fn require_current(&self, connection: &mut PgConnection) -> Result<()> {
        self.require_database(connection)?;
        ensure!(
            physical::relations(connection)? == *self.inventory,
            "PostgreSQL publication relation inventory changed"
        );
        ensure!(
            physical::require_core_layout(connection)? == self.core,
            "PostgreSQL service definitions changed before publication"
        );
        physical::verify_preserved(connection, self.preserved)
    }

    pub(super) fn change(
        &self,
        connection: &mut PgConnection,
        source: &ConfigurationSnapshot,
    ) -> Result<ChangeContext> {
        let mut work = portable::registration_work(source)?;
        for role in ["_configchngr", "_configchngr_extprops"] {
            ensure!(
                !self
                    .inventory
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(role) && name != role),
                "ambiguous PostgreSQL registration relation {role}"
            );
            if self.inventory.contains(role) {
                work |= physical::row_count(connection, role)? != 0;
            }
        }
        ChangeContext::verified(source, self.binding(source)?, self.profile, work)
    }
}
