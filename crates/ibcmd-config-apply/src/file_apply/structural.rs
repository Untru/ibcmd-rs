//! The held existing File Catalog consumer. Never execute rendered SQL.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Row, TableDefinition, WriteSession};
use ibcmd_restructure::{
    schema::{DbSchema, PhysicalTable, SqlType, TableView, physical_tables},
    service_cache::{DB_NAMES, DB_NAMES_VERSION},
};
use sha2::{Digest, Sha256};

use crate::{
    portable::{PublicationPlan, StructuralFacts},
    restructure::plan::{
        PREDEFINED_STATE_TABLE_KIND,
        value::{ColumnValue, NativeDefault},
    },
    snapshot::{file::FileSnapshot, repair::logical_stored_row},
};

fn checked_name(session: &WriteSession, definition: &TableDefinition) -> Result<String> {
    let matches = session
        .tables()
        .filter(|table| table.name.eq_ignore_ascii_case(&definition.name))
        .collect::<Vec<_>>();
    let [table] = matches.as_slice() else {
        anyhow::bail!("absent or ambiguous physical table {}", definition.name);
    };
    ensure!(
        table.fields == definition.fields && table.indexes == definition.indexes,
        "File source definition {} differs from old DBSchema",
        definition.name
    );
    Ok(table.name.clone())
}

fn predefined_role(name: &str) -> bool {
    let prefix = PREDEFINED_STATE_TABLE_KIND.to_ascii_lowercase();
    name.strip_prefix('_')
        .unwrap_or(name)
        .to_ascii_lowercase()
        .strip_prefix(&prefix)
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The already checked environment has an empty extension registry, CAS and
/// non-main schema. Read actual ordinary predefined companion relations;
/// absence cannot be inferred from the declared metadata.
pub(super) fn facts(session: &mut WriteSession, source: &FileSnapshot) -> Result<StructuralFacts> {
    source.require_current(session)?;
    let schema = DbSchema::parse_strict(&source.configuration.published_schema)?;
    let mut definitions = BTreeMap::new();
    for entry in schema.tables() {
        let owner = TableView::new(entry)?;
        if predefined_role(owner.name()) {
            for physical in physical_tables(&owner)? {
                let definition = super::tables::definition(&schema, &physical)?;
                ensure!(
                    definitions
                        .insert(
                            definition.name.to_ascii_uppercase(),
                            (owner.name().to_owned(), definition)
                        )
                        .is_none(),
                    "duplicate predefined companion definition"
                );
            }
        }
    }
    for actual in session
        .tables()
        .filter(|table| predefined_role(&table.name))
    {
        ensure!(
            definitions.contains_key(&actual.name.to_ascii_uppercase()),
            "unclassified predefined companion relation"
        );
    }
    let mut populated = BTreeSet::new();
    for (owner, definition) in definitions.values() {
        let name = checked_name(session, definition)?;
        session.validate_table_layouts(&[&name])?;
        session.verify_table_indexes(&name)?;
        if !session.rows(&name)?.is_empty() {
            populated.insert(owner.clone());
        }
    }
    source.require_current(session)?;
    StructuralFacts::verified(
        &source.configuration,
        source.source_identity().to_owned(),
        populated,
    )
}

pub(super) struct Prepared {
    pub definition: TableDefinition,
    pub rows: Vec<Row>,
}

fn only_physical(schema: &DbSchema, owner: &str) -> Result<PhysicalTable> {
    let tables = physical_tables(&schema.named(owner)?)?;
    ensure!(
        tables.len() == 1,
        "unmeasured File Catalog companion-table transition"
    );
    tables.into_iter().next().context("missing Catalog table")
}

enum Copy {
    Source(usize),
    NewEmptyString,
    NewVersion,
}

pub(super) fn prepare(
    session: &mut WriteSession,
    source: &FileSnapshot,
    publication: &PublicationPlan,
) -> Result<Prepared> {
    let plan = publication
        .structural_plan()
        .context("missing retained structure plan")?;
    let [object] = plan.objects.as_slice() else {
        anyhow::bail!("expected one structural Catalog owner");
    };
    let [table] = object.tables.as_slice() else {
        anyhow::bail!("expected one structural Catalog table");
    };
    let [addition] = object.additions.as_slice() else {
        anyhow::bail!("expected one Catalog addition");
    };
    ensure!(
        !session
            .tables()
            .any(|table| table.fields.iter().any(|field| {
                ibcmd_restructure::names::physical_attribute_number(&field.name)
                    == Some(addition.number)
            })),
        "proposed DBNames allocation is occupied by an actual File field"
    );
    ensure!(
        publication.created_tables().is_empty()
            && publication.initial_rows().is_empty()
            && !table.create,
        "existing structural plan has unconsumed initial operations"
    );
    ensure!(
        publication.output().published_schema == plan.new_schema,
        "structural target schema differs from planned output"
    );
    let old_schema = &source.configuration.published_schema;
    ensure!(
        format!("{:x}", Sha256::digest(old_schema)) == plan.old_schema_sha256,
        "File structural source schema changed"
    );
    let old_names = logical_stored_row("Params", &source.configuration.params, DB_NAMES)?
        .context("missing old DBNames")?;
    ensure!(
        old_names.len() == plan.old_names_size
            && format!("{:x}", Sha256::digest(&old_names)) == plan.old_names_sha256,
        "File structural source DBNames changed"
    );
    for (name, bytes) in [
        (DB_NAMES, &plan.new_names_row),
        (DB_NAMES_VERSION, &plan.names_version_row),
    ]
    .into_iter()
    .chain(
        plan.caches
            .iter()
            .map(|cache| (cache.row_name.as_str(), &cache.row)),
    ) {
        ensure!(
            logical_stored_row("Params", &publication.output().params, name)?.as_ref()
                == Some(bytes),
            "unconsumed structural service row {name}"
        );
    }
    let old = DbSchema::parse_strict(old_schema)?;
    let new = DbSchema::parse_strict(&plan.new_schema)?;
    ensure!(
        old.len() == new.len(),
        "existing additive plan changes unrelated owner census"
    );
    // The measured engine may move the rebuilt owner; all remaining entries
    // retain their complete bytes and relative order.
    fn unchanged<'a>(
        schema: &'a DbSchema,
        owner: &str,
    ) -> Result<Vec<&'a ibcmd_restructure::brace::Brace>> {
        let mut result = Vec::new();
        for entry in schema.tables() {
            if TableView::new(entry)?.name() != owner {
                result.push(entry);
            }
        }
        Ok(result)
    }
    ensure!(
        unchanged(&old, &object.object)? == unchanged(&new, &object.object)?,
        "existing additive plan changes unrelated schema owners"
    );
    let before = only_physical(&old, &object.object)?;
    let after = only_physical(&new, &object.object)?;
    ensure!(
        before.name == after.name && before.columns == table.old_columns && after == table.table,
        "typed Catalog tables differ from complete pre/post schema"
    );
    let old_definition = super::tables::definition(&old, &before)?;
    let definition = super::tables::definition(&new, &after)?;
    let actual = checked_name(session, &old_definition)?;
    session.validate_table_layouts(&[&actual])?;
    session.verify_table_indexes(&actual)?;

    ensure!(
        table.insert_columns.len() == table.copy_values.len(),
        "typed Catalog copy map differs from target column census"
    );
    let mut values = BTreeMap::new();
    for (column, value) in table.insert_columns.iter().zip(&table.copy_values) {
        ensure!(
            values.insert(column.as_str(), value).is_none(),
            "duplicate target migration column"
        );
    }
    let mut copied = BTreeSet::new();
    let mut additions = 0;
    let mut versions = 0;
    let mut copy = Vec::new();
    for column in &after.columns {
        if column.sql_type == SqlType::Timestamp {
            let old_column = before
                .columns
                .iter()
                .find(|old| old.name == column.name)
                .context("missing original row version")?;
            ensure!(
                old_column == column && !values.contains_key(column.name.as_str()),
                "unclassified row-version operation"
            );
            ensure!(
                copied.insert(column.name.as_str()),
                "duplicate original row-version column"
            );
            versions += 1;
            copy.push(Copy::NewVersion);
            continue;
        }
        let value = values
            .remove(column.name.as_str())
            .context("missing typed Catalog value")?;
        match value {
            ColumnValue::Source {
                table,
                column: source_column,
            } => {
                ensure!(
                    table == &before.name && source_column == &column.name,
                    "unmeasured cross-table or renamed existing copy"
                );
                let slot = before
                    .columns
                    .iter()
                    .position(|old| old.name == *source_column)
                    .context("missing typed source column")?;
                ensure!(
                    before.columns[slot] == *column && copied.insert(source_column.as_str()),
                    "changed/duplicate existing Catalog source column"
                );
                copy.push(Copy::Source(slot));
            }
            ColumnValue::Default {
                value: NativeDefault::EmptyString,
                column_type: SqlType::NVarChar(length),
                when: None,
            } => {
                ensure!(
                    !column.nullable
                        && column.sql_type == SqlType::NVarChar(*length)
                        && *length > 0
                        && !before.columns.iter().any(|old| old.name == column.name),
                    "unmeasured Catalog default target"
                );
                additions += 1;
                copy.push(Copy::NewEmptyString);
            }
            _ => anyhow::bail!("unmeasured existing Catalog File migration value"),
        }
    }
    ensure!(
        additions == 1
            && versions == 1
            && values.is_empty()
            && copied.len() == before.columns.len(),
        "Catalog migration must consume every original and exactly one new column"
    );
    let mut rows = Vec::new();
    for (ordinal, row) in session.rows(&actual)?.into_iter().enumerate() {
        crate::cancel::check()?;
        ensure!(
            row.len() == before.columns.len(),
            "Catalog source record has wrong width"
        );
        rows.push(
            copy.iter()
                .map(|value| -> Result<Cell> {
                    Ok(match value {
                        Copy::Source(slot) => row[*slot].clone(),
                        Copy::NewEmptyString => Cell::String(String::new()),
                        Copy::NewVersion => {
                            Cell::RowVersion(ibcmd_filedb::regenerated_row_version(ordinal)?)
                        }
                    })
                })
                .collect::<Result<Row>>()?,
        );
    }
    source.require_current(session)?;
    Ok(Prepared { definition, rows })
}
