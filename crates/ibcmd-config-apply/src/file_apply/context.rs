//! Structural facts from the descriptor that owns the entire File publication.

use std::collections::{BTreeMap, BTreeSet};

mod images;

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Row, TableDefinition, WriteSession};

use crate::{
    portable::{RoleSecurityCensus, StructuralFacts, role_lifecycle_hint},
    restructure::{
        extensions::{ExtensionInputs, schema_tables},
        schema::{DbSchema, TableView, physical_tables},
    },
    snapshot::{ConfigurationSnapshot, file::FileSnapshot},
};

fn actual_name(session: &WriteSession, expected: &str) -> Result<String> {
    let matches = session
        .tables()
        .filter(|t| t.name.eq_ignore_ascii_case(expected))
        .collect::<Vec<_>>();
    let [table] = matches.as_slice() else {
        anyhow::bail!("File role {expected} is missing or has ambiguous physical aliases");
    };
    Ok(table.name.clone())
}

fn checked_rows(session: &mut WriteSession, definition: &TableDefinition) -> Result<Vec<Row>> {
    let name = actual_name(session, &definition.name)?;
    let table = session.table(&name).context("File role vanished")?;
    ensure!(
        table.fields == definition.fields && table.indexes == definition.indexes,
        "File role {name} differs from its schema-owned definition"
    );
    session.verify_table_indexes(&name)?;
    Ok(session.rows(&name)?)
}

fn service_rows(session: &mut WriteSession) -> Result<BTreeMap<&'static str, Vec<Row>>> {
    use ibcmd_filedb::{IndexDefinition, IndexField};
    use ibcmd_mssql_extensions::registry::ExtensionServiceIndexProfile;
    let core = DbSchema::parse(super::initial::CORE_SCHEMA)?;
    for profile in ExtensionServiceIndexProfile::ALL {
        let mut definitions = Vec::new();
        let mut matches = true;
        for role in profile.roles() {
            let entry = core.view(
                core.position(role.logical)
                    .context("independent core service role absent")?,
            )?;
            let mut definition =
                super::tables::definitions(super::initial::CORE_SCHEMA, &physical_tables(&entry)?)?;
            let [definition] = definition.as_mut_slice() else {
                anyhow::bail!("core service role has multiple physical tables")
            };
            definition.indexes = role
                .indexes
                .iter()
                .map(|index| IndexDefinition {
                    name: index.name.into(),
                    unique: index.unique,
                    fields: index
                        .fields
                        .iter()
                        .map(|(name, length)| IndexField {
                            name: (*name).into(),
                            length: *length,
                        })
                        .collect(),
                })
                .collect();
            let actual_name = actual_name(session, role.physical)?;
            let actual = session
                .table(&actual_name)
                .context("File service role vanished")?;
            matches &= actual.fields == definition.fields && actual.indexes == definition.indexes;
            definitions.push((role.logical, definition.clone()));
        }
        if matches {
            return definitions
                .into_iter()
                .map(|(role, definition)| Ok((role, checked_rows(session, &definition)?)))
                .collect();
        }
    }
    anyhow::bail!(
        "File extension service schema-owned definition differs from complete measured index profiles"
    )
}

fn predefined_role(name: &str) -> bool {
    let name = name.strip_prefix('_').unwrap_or(name).to_ascii_lowercase();
    name.strip_prefix("refsinf")
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

fn predefined(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
) -> Result<BTreeSet<String>> {
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut definitions = BTreeMap::new();
    for entry in schema.tables() {
        let view = TableView::new(entry)?;
        if predefined_role(view.name()) {
            for table in physical_tables(&view)? {
                let definition = super::tables::definition(&schema, &table)?;
                definitions.insert(
                    definition.name.to_ascii_uppercase(),
                    (view.name().to_owned(), definition),
                );
            }
        }
    }
    for table in session.tables().filter(|t| predefined_role(&t.name)) {
        ensure!(
            definitions.contains_key(&table.name.to_ascii_uppercase()),
            "File predefined table {} has no source schema definition",
            table.name
        );
    }
    let mut populated = BTreeSet::new();
    for (name, definition) in definitions.values() {
        if !checked_rows(session, definition)?.is_empty() {
            populated.insert(name.clone());
        }
    }
    Ok(populated)
}

fn extensions(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
) -> Result<ExtensionInputs> {
    let mut services = service_rows(session)?;
    let registry = services
        .remove("ExtensionsInfo")
        .context("registry service role vanished")?;
    let registered = registry.len();
    let next = services
        .remove("ExtensionsInfoNGS")
        .context("next registry service role vanished")?;
    let active = session.config_rows("CONFIGCAS")?;
    let staged = session.config_rows("CONFIGCASSAVE")?;
    let restructure = services
        .remove("ExtensionsRestruct")
        .context("restructure service role vanished")?;
    let derived = services
        .remove("ExtensionsRestructNGS")
        .context("derived service role vanished")?;
    let mut tables = BTreeSet::new();
    let mut busy = None;
    for state in source.schema_storage.iter().filter(|state| state.id != 0) {
        if state.id == 1 {
            tables.extend(schema_tables(&state.current_schema)?);
        } else {
            busy = Some(format!(
                "File extension schema role {} is not classified",
                state.id
            ));
        }
    }
    if !next.is_empty() || !staged.is_empty() {
        busy = Some("File has a prepared extension image or registry transition".into());
    }
    if registered == 0
        && (!active.is_empty()
            || !restructure.is_empty()
            || !derived.is_empty()
            || !tables.is_empty())
    {
        busy = Some("File has orphan extension image, schema or restructuring state".into());
    }
    let adoptions = if registered > 0 {
        images::read(session, &registry, &active, &staged)?
    } else {
        Vec::new()
    };
    Ok(ExtensionInputs {
        registered,
        adoptions_read: busy.is_none(),
        adoptions,
        tables,
        schema_busy: busy,
    })
}

pub(super) fn read(session: &mut WriteSession, source: &FileSnapshot) -> Result<StructuralFacts> {
    source.require_current(session)?;
    let predefined = predefined(session, &source.configuration)?;
    let extensions = extensions(session, &source.configuration)?;
    source.require_current(session)?;
    let mut facts = StructuralFacts::verified(
        &source.configuration,
        source.source_identity().to_owned(),
        predefined,
        extensions,
    )?;
    if role_lifecycle_hint(&source.configuration)? {
        let census = RoleSecurityCensus::read(|role, columns| {
            let table = actual_name(session, role)?;
            let actual = session
                .table(&table)
                .context("File Role security table disappeared")?;
            ensure!(
                actual
                    .fields
                    .iter()
                    .map(|field| field.name.to_ascii_lowercase())
                    .eq(columns.iter().map(|name| (*name).to_owned())),
                "File Role security relation {role} has an unrecognized column inventory"
            );
            session.verify_table_indexes(&table)?;
            u64::try_from(session.rows(&table)?.len()).map_err(Into::into)
        })?;
        source.require_current(session)?;
        facts = facts.with_role_security(census);
    }
    Ok(facts)
}

#[cfg(test)]
mod tests;
