//! Physical PostgreSQL facts bound to the shared publication context.
use std::collections::BTreeSet;

use anyhow::{Context as _, Result, ensure};
use ibcmd_restructure::{
    names::DbNames,
    service_cache::{DB_NAMES, DB_NAMES_EXTENSION_PREFIX},
};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::physical::{self, CoreDefinition, TableState};
use crate::{
    portable::ChangeContext,
    snapshot::{ConfigurationSnapshot, logical_stored_row},
    sql::postgres::{PgConnection, query_on},
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Database {
    name: String,
    oid: i64,
    address: String,
    port: i64,
}

pub(super) fn database(connection: &mut PgConnection) -> Result<Database> {
    let mut values = Vec::new();
    query_on(
        connection,
        "SELECT current_database()::text, oid::bigint, coalesce(inet_server_addr()::text,''), coalesce(inet_server_port(),0) FROM pg_catalog.pg_database WHERE datname=current_database()",
        &[],
        &mut |mut row| {
            values.push(Database {
                name: row.take_text(0)?,
                oid: row.i64(1)?,
                address: row.take_text(2)?,
                port: row.i64(3)?,
            });
            Ok(())
        },
    )?;
    ensure!(
        values.len() == 1,
        "PostgreSQL database identity is unavailable"
    );
    Ok(values.remove(0))
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
enum Profile {
    Platform83,
    Platform85,
}
impl From<BootstrapProfile> for Profile {
    fn from(value: BootstrapProfile) -> Self {
        match value {
            BootstrapProfile::Platform83 => Self::Platform83,
            BootstrapProfile::Platform85 => Self::Platform85,
        }
    }
}
impl From<Profile> for BootstrapProfile {
    fn from(value: Profile) -> Self {
        match value {
            Profile::Platform83 => Self::Platform83,
            Profile::Platform85 => Self::Platform85,
        }
    }
}

/// Persistable physical scope: root/source bytes are separately fingerprinted
/// with it, while every layout and non-configuration record is retained here.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct PhysicalContext {
    database: Database,
    profile: Profile,
    inventory: BTreeSet<String>,
    core: Vec<CoreDefinition>,
    preserved: Vec<TableState>,
}

impl PhysicalContext {
    pub(super) fn bootstrap_profile(&self) -> BootstrapProfile {
        self.profile.into()
    }

    pub(super) fn inventory(&self) -> &BTreeSet<String> {
        &self.inventory
    }

    pub(super) fn verify_job_definitions(
        &self,
        connection: &mut PgConnection,
        transitions: &[crate::portable::scheduled_jobs::Transition],
    ) -> Result<()> {
        let names = super::scheduled_jobs::retained_changed_names(transitions);
        let before = self
            .preserved
            .iter()
            .filter(|state| names.contains(&state.name))
            .cloned()
            .collect::<Vec<_>>();
        ensure!(
            before.len() == names.len(),
            "missing original ScheduledJob physical definitions"
        );
        physical::verify_metadata(connection, &before)
    }

    pub(super) fn read(
        connection: &mut PgConnection,
        profile: BootstrapProfile,
        inventory: &BTreeSet<String>,
        preserved: &[TableState],
    ) -> Result<Self> {
        Ok(Self {
            database: database(connection)?,
            profile: profile.into(),
            inventory: inventory.clone(),
            core: physical::core_definitions(connection)?,
            preserved: preserved.to_vec(),
        })
    }

    pub(super) fn binding(&self, source: &ConfigurationSnapshot) -> Result<String> {
        let mut digest = Sha256::new();
        digest.update(source.fingerprint()?);
        digest.update(serde_json::to_vec(self)?);
        Ok(format!("{:x}", digest.finalize()))
    }

    pub(super) fn verify(&self, connection: &mut PgConnection, created: &[String]) -> Result<()> {
        self.verify_transition(connection, created, &[])
    }

    pub(super) fn verify_seeds(
        &self,
        connection: &mut PgConnection,
        groups: &[ibcmd_restructure::initial::InitialTableRows],
    ) -> Result<()> {
        physical::verify_metadata(
            connection,
            &physical::seed_preimages(&self.preserved, groups)?,
        )
    }

    pub(super) fn enum_order_preimages(
        &self,
        changes: &[ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition],
    ) -> Result<Vec<TableState>> {
        physical::enum_order_preimages(&self.preserved, changes)
    }

    pub(super) fn verify_transition(
        &self,
        connection: &mut PgConnection,
        created: &[String],
        replaced: &[String],
    ) -> Result<()> {
        self.verify_membership_transition(connection, created, replaced, &[])
    }

    pub(super) fn verify_membership_transition(
        &self,
        connection: &mut PgConnection,
        created: &[String],
        replaced: &[String],
        dropped: &[String],
    ) -> Result<()> {
        crate::cancel::check()?;
        ensure!(
            database(connection)? == self.database,
            "PostgreSQL publication belongs to a different database"
        );
        let mut expected = self.inventory.clone();
        for name in dropped {
            ensure!(
                expected.remove(name),
                "PostgreSQL removed relation was not in preimage"
            );
        }
        expected.extend(created.iter().cloned());
        ensure!(
            physical::relations(connection)? == expected,
            "PostgreSQL publication relation inventory changed"
        );
        physical::verify_core_unchanged(connection, &self.core)?;
        let replaced = replaced.iter().map(String::as_str).collect::<BTreeSet<_>>();
        let retained = self
            .preserved
            .iter()
            .filter(|table| {
                !replaced.contains(table.name.as_str()) && !dropped.contains(&table.name)
            })
            .cloned()
            .collect::<Vec<_>>();
        physical::verify_untouched(connection, &retained)
    }

    pub(super) fn verify_restoration(
        &self,
        connection: &mut PgConnection,
        recreated: &[String],
        job_recreation: &physical::JobRecreationProof,
    ) -> Result<()> {
        self.verify_transition(connection, &[], recreated)?;
        let restored = self
            .preserved
            .iter()
            .filter(|table| recreated.contains(&table.name))
            .cloned()
            .collect::<Vec<_>>();
        physical::verify_restored(connection, &restored, recreated, job_recreation)
    }

    pub(super) fn verify_finalization(
        &self,
        connection: &mut PgConnection,
        created: &[String],
        replaced: &[String],
    ) -> Result<()> {
        ensure!(
            database(connection)? == self.database,
            "PostgreSQL finalization belongs to a different database"
        );
        let mut expected = self.inventory.clone();
        expected.extend(created.iter().cloned());
        ensure!(
            physical::relations(connection)? == expected,
            "PostgreSQL finalization public inventory changed"
        );
        physical::verify_core_unchanged(connection, &self.core)?;
        let retained = self
            .preserved
            .iter()
            .filter(|t| !replaced.contains(&t.name))
            .cloned()
            .collect::<Vec<_>>();
        physical::verify_metadata(connection, &retained)
    }

    pub(super) fn change(
        &self,
        connection: &mut PgConnection,
        source: &ConfigurationSnapshot,
    ) -> Result<ChangeContext> {
        self.verify(connection, &[])?;
        let names = source
            .params
            .iter()
            .filter(|row| {
                row.part == 0
                    && (row.name.eq_ignore_ascii_case(DB_NAMES)
                        || row
                            .name
                            .to_ascii_lowercase()
                            .starts_with(&DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase()))
            })
            .map(|row| row.name.clone())
            .collect::<Vec<_>>();
        ensure!(
            names.iter().any(|name| name.eq_ignore_ascii_case(DB_NAMES)),
            "existing PostgreSQL context has no main DBNames"
        );
        let mut work = false;
        let mut has_jobs = false;
        for name in names {
            let bytes = logical_stored_row("Params", &source.params, &name)?
                .context("context DBNames vanished")?;
            let names = DbNames::parse_row(&bytes)?;
            work |= names.numbers_of("Node").next().is_some();
            has_jobs |= names
                .numbers_of(ibcmd_restructure::scheduled_jobs::JobLayout::TABLE_KIND)
                .next()
                .is_some();
        }
        // These are logical native table roles, explicitly lowered at the
        // backend boundary. Unrelated quoted case aliases remain distinct.
        let mut config_registration_absent = true;
        for role in ["_ConfigChngR", "_ConfigChngR_ExtProps"] {
            let actual = role.to_ascii_lowercase();
            if self.inventory.contains(&actual) {
                config_registration_absent = false;
                work |= physical::row_count(connection, &actual)? != 0;
            }
        }
        let binding = self.binding(source)?;
        let mut predefined = BTreeSet::new();
        for actual in &self.inventory {
            if let Some(number) = actual.strip_prefix("_refsinf")
                && !number.is_empty()
                && number.bytes().all(|byte| byte.is_ascii_digit())
                && physical::row_count(connection, actual)? != 0
            {
                predefined.insert(format!("RefSInf{number}"));
            }
        }
        let registered = usize::try_from(physical::row_count(connection, "_extensionsinfo")?)?;
        let mut extension_tables = BTreeSet::new();
        let mut schema_busy = None;
        for state in source.schema_storage.iter().filter(|state| state.id != 0) {
            if state.id == 1 {
                let schema = ibcmd_restructure::schema::DbSchema::parse(&state.current_schema)?;
                for index in 0..schema.len() {
                    extension_tables.insert(schema.view(index)?.name().to_owned());
                }
            } else {
                schema_busy = Some(format!(
                    "PostgreSQL extension schema role {} is not classified",
                    state.id
                ));
            }
        }
        if registered == 0
            && (physical::row_count(connection, "_extensionsrestruct")? != 0
                || physical::row_count(connection, "_extensionsrestructngs")? != 0
                || !extension_tables.is_empty())
        {
            schema_busy =
                Some("PostgreSQL has orphan extension schema or restructuring state".into());
        }
        let extensions = crate::restructure::extensions::ExtensionInputs {
            registered,
            adoptions_read: registered == 0,
            tables: extension_tables,
            schema_busy,
            ..Default::default()
        };
        let mut facts = crate::portable::StructuralFacts::verified(
            source,
            binding.clone(),
            predefined,
            extensions,
        )?;
        if crate::portable::role_lifecycle_hint(source)? {
            let census = crate::portable::RoleSecurityCensus::read(|name, columns| {
                let table=self.preserved.iter().find(|state|state.name==name).context("PostgreSQL Role security relation is absent from locked preservation census")?;
                table.role_security_count(columns)
            })?;
            facts = facts.with_role_security(census);
        }
        let jobs = if has_jobs || crate::portable::scheduled_jobs::may_add_definition(source) {
            super::scheduled_jobs::read(connection, source, self.profile.into(), &self.inventory)?
        } else {
            None
        };
        let option_stores = crate::portable::FunctionalOptionStoreCensus::read(
            source,
            self.profile.into(),
            |table| {
                let renderer = super::Renderer::new(physical::identifier_bound(connection)?)?;
                ensure!(
                    self.inventory
                        .iter()
                        .filter(|name| name.eq_ignore_ascii_case(&table.name))
                        .count()
                        == 1,
                    "PostgreSQL FunctionalOption store relation is absent or ambiguous"
                );
                physical::verify_created_definition(connection, table, &renderer)
            },
        )?;
        let empty_registration = if config_registration_absent {
            None
        } else {
            super::registrations::read(connection, source, self.profile.into(), &self.inventory)?
        };
        ChangeContext::verified(source, binding, self.profile.into(), work)?
            .with_configuration_registration_absent(config_registration_absent)
            .with_distributed_registration(empty_registration)
            .with_node_relations(crate::portable::NodeRelationCensus::read(
                self.inventory.iter().map(String::as_str),
            )?)
            .with_scheduled_jobs(jobs)
            .with_functional_option_stores(option_stores)
            .with_structural_facts(source, facts)
    }
}
