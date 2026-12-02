//! Structural facts from the descriptor that owns the entire File publication.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Row, TableDefinition, WriteSession};

use crate::{
    portable::StructuralFacts,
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

fn core_rows(session: &mut WriteSession, schema: &DbSchema, role: &str) -> Result<Vec<Row>> {
    let entry = schema.view(
        schema
            .position(role)
            .with_context(|| format!("core schema has no File role {role}"))?,
    )?;
    let definitions =
        super::tables::definitions(super::initial::CORE_SCHEMA, &physical_tables(&entry)?)?;
    let [definition] = definitions.as_slice() else {
        anyhow::bail!("core File role has multiple physical tables")
    };
    checked_rows(session, definition)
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
    let core = DbSchema::parse(super::initial::CORE_SCHEMA)?;
    let registered = core_rows(session, &core, "ExtensionsInfo")?.len();
    let next = core_rows(session, &core, "ExtensionsInfoNGS")?;
    let active = session.config_rows("CONFIGCAS")?;
    let staged = session.config_rows("CONFIGCASSAVE")?;
    let restructure = core_rows(session, &core, "ExtensionsRestruct")?;
    let derived = core_rows(session, &core, "ExtensionsRestructNGS")?;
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
    Ok(ExtensionInputs {
        registered,
        adoptions_read: registered == 0 && busy.is_none(),
        adoptions: Vec::new(),
        tables,
        schema_busy: busy,
    })
}

pub(super) fn read(session: &mut WriteSession, source: &FileSnapshot) -> Result<StructuralFacts> {
    source.require_current(session)?;
    let predefined = predefined(session, &source.configuration)?;
    let extensions = extensions(session, &source.configuration)?;
    source.require_current(session)?;
    StructuralFacts::verified(
        &source.configuration,
        source.source_identity().to_owned(),
        predefined,
        extensions,
    )
}
