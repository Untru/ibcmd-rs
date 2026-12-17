//! Existing module publication facts from the complete held PostgreSQL lockset.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::physical::{self, Definition, TableState};
use crate::{
    portable::{self, ChangeContext, ExistingStructuralBuild},
    snapshot::ConfigurationSnapshot,
    sql::postgres::PgConnection,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Database {
    name: String,
    oid: i64,
    address: String,
    port: i64,
}

pub(super) fn database(connection: &mut PgConnection) -> Result<Database> {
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

/// Complete binding inputs for the new resident structural artifact. Existing
/// first/body-only artifact formats and their ownership are unchanged.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    database: Database,
    build: ResidentBuild,
    pub inventory: BTreeSet<String>,
    pub core: Vec<Definition>,
    pub preserved: Vec<TableState>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum ResidentBuild {
    Platform83_2214,
    Platform85_1529,
}

impl From<ExistingStructuralBuild> for ResidentBuild {
    fn from(value: ExistingStructuralBuild) -> Self {
        match value {
            ExistingStructuralBuild::Platform83_2214 => Self::Platform83_2214,
            ExistingStructuralBuild::Platform85_1529 => Self::Platform85_1529,
        }
    }
}

impl ResidentBuild {
    fn profile(self) -> BootstrapProfile {
        match self {
            Self::Platform83_2214 => BootstrapProfile::Platform83,
            Self::Platform85_1529 => BootstrapProfile::Platform85,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Platform83_2214 => "8.3.27.2214",
            Self::Platform85_1529 => "8.5.1.1529",
        }
    }
}

fn profile_name(profile: BootstrapProfile) -> &'static str {
    match profile {
        BootstrapProfile::Platform83 => "8.3.27",
        BootstrapProfile::Platform85 => "8.5.1",
        BootstrapProfile::Platform854 => "8.5.4",
    }
}

impl Record {
    pub(super) fn build(&self) -> ExistingStructuralBuild {
        match self.build {
            ResidentBuild::Platform83_2214 => ExistingStructuralBuild::Platform83_2214,
            ResidentBuild::Platform85_1529 => ExistingStructuralBuild::Platform85_1529,
        }
    }

    pub(super) fn profile(&self) -> BootstrapProfile {
        self.build.profile()
    }

    pub(super) fn binding(&self, source: &ConfigurationSnapshot) -> Result<String> {
        let mut digest = Sha256::new();
        digest.update(source.fingerprint()?);
        digest.update(serde_json::to_vec(&(
            &self.database,
            profile_name(self.build.profile()),
            &self.inventory,
            &self.core,
            &self.preserved,
        ))?);
        digest.update(self.build.name().as_bytes());
        Ok(format!("{:x}", digest.finalize()))
    }

    pub(super) fn require_database(&self, connection: &mut PgConnection) -> Result<()> {
        ensure!(
            database(connection)? == self.database,
            "PostgreSQL recovery belongs to a different database"
        );
        Ok(())
    }
}

pub(super) struct PhysicalContext<'a> {
    database: Database,
    profile: BootstrapProfile,
    inventory: &'a BTreeSet<String>,
    core: &'a [Definition],
    preserved: &'a [TableState],
    build: Option<ExistingStructuralBuild>,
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
            build: None,
        })
    }

    pub(super) fn with_build(mut self, build: ExistingStructuralBuild) -> Result<Self> {
        let exact: ResidentBuild = build.into();
        ensure!(
            self.profile == exact.profile(),
            "existing PostgreSQL structural profile/build mismatch"
        );
        self.build = Some(build);
        Ok(self)
    }

    fn build_name(&self) -> Option<&'static str> {
        self.build.map(|build| ResidentBuild::from(build).name())
    }

    pub(super) fn binding(&self, source: &ConfigurationSnapshot) -> Result<String> {
        let mut digest = Sha256::new();
        digest.update(source.fingerprint()?);
        let profile = profile_name(self.profile);
        digest.update(serde_json::to_vec(&(
            &self.database,
            profile,
            self.inventory,
            self.core,
            self.preserved,
        ))?);
        if let Some(build) = self.build_name() {
            digest.update(build.as_bytes());
        }
        Ok(format!("{:x}", digest.finalize()))
    }

    pub(super) fn record(&self) -> Result<Record> {
        Ok(Record {
            database: self.database.clone(),
            build: self
                .build
                .context("resident recovery requires exact structural build")?
                .into(),
            inventory: self.inventory.clone(),
            core: self.core.to_vec(),
            preserved: self.preserved.to_vec(),
        })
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
        let mut work = portable::node_transition_required(source)?;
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
