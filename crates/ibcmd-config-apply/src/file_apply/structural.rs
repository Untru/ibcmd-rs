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

/// The measured File core has tables outside the DBMS-facing DBSchema.
/// Require those exact names plus every relation declared by the held schema,
/// not just the columns whose numbers resemble the proposed allocation.
pub(super) fn require_relation_inventory(session: &WriteSession, schema: &DbSchema) -> Result<()> {
    let declared = super::repair::physical_names(schema)?;
    let core = super::repair::measured_core_catalog()?
        .into_iter()
        .map(|table| table.name.to_uppercase())
        .collect::<BTreeSet<_>>();
    let expected = declared.union(&core).cloned().collect::<BTreeSet<_>>();
    let application = declared.difference(&core).cloned().collect::<BTreeSet<_>>();
    let mut actual = BTreeMap::new();
    for table in session.tables() {
        ensure!(
            actual.insert(table.name.to_uppercase(), table).is_none(),
            "ambiguous File relation inventory"
        );
    }
    let names = actual.keys().cloned().collect::<BTreeSet<_>>();
    ensure!(
        names == expected,
        "unclassified File relation inventory (missing {:?}, unexpected {:?})",
        expected.difference(&names).collect::<Vec<_>>(),
        names.difference(&expected).collect::<Vec<_>>()
    );
    // Use the same physical-column projection as the shared migration and
    // File materializer. An undeclared field in a different application
    // relation can consume a number just as an undeclared relation can.
    // No physical name-prefix heuristic can establish that census.
    let mut projected = BTreeSet::new();
    for entry in schema.tables() {
        let owner = TableView::new(entry)?;
        let main = format!("_{}", owner.name()).to_uppercase();
        if !application.contains(&main)
            && !owner.subtables()?.iter().any(|child| {
                application.contains(&format!("_{}_{}", owner.name(), child.name()).to_uppercase())
            })
        {
            continue;
        }
        for table in physical_tables(&owner)? {
            let name = table.name.to_uppercase();
            if !application.contains(&name) {
                continue;
            }
            let current = actual
                .get(&name)
                .context("declared File application relation missing")?;
            ensure!(
                projected.insert(name.clone())
                    && current
                        .fields
                        .iter()
                        .map(|field| field.name.to_uppercase())
                        .eq(table
                            .columns
                            .iter()
                            .map(|column| column.name.to_uppercase())),
                "unclassified File application column inventory in {name}"
            );
        }
    }
    ensure!(
        projected == application,
        "unclassified File application column inventory"
    );
    Ok(())
}

/// The already checked environment has an empty extension registry, CAS and
/// non-main schema. Read actual ordinary predefined companion relations;
/// absence cannot be inferred from the declared metadata.
pub(super) fn facts(session: &mut WriteSession, source: &FileSnapshot) -> Result<StructuralFacts> {
    source.require_current(session)?;
    let schema = DbSchema::parse_strict(&source.configuration.published_schema)?;
    require_relation_inventory(session, &schema)?;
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

/// Validate the held File table even for a metadata-only LevelCount change.
pub(super) fn prepare_catalog_property(
    session: &mut WriteSession,
    source: &FileSnapshot,
    publication: &PublicationPlan,
    table: &str,
    widen: bool,
) -> Result<Option<Prepared>> {
    ensure!(
        publication.created_tables().is_empty()
            && publication.initial_rows().is_empty()
            && publication.existing_initial_rows().is_empty()
            && publication.structural_plan().is_none()
            && publication.enum_order().is_none(),
        "unexpected operations alongside File Catalog property change"
    );
    let old = DbSchema::parse_strict(&source.configuration.published_schema)?;
    require_relation_inventory(session, &old)?;
    let mut expected = only_physical(&old, table)?;
    let actual = checked_name(session, &super::tables::definition(&old, &expected)?)?;
    session.validate_table_layouts(&[&actual])?;
    session.verify_table_indexes(&actual)?;

    let target = &publication.output().published_schema;
    if !widen {
        ensure!(
            target == &source.configuration.published_schema,
            "flat Catalog LevelCount changes the File schema"
        );
        source.require_current(session)?;
        return Ok(None);
    }

    const CODE_COLUMN: &str = "_Code";
    let code = expected
        .columns
        .iter_mut()
        .find(|column| column.name == CODE_COLUMN)
        .context("missing Catalog code column")?;
    ensure!(
        code.sql_type == SqlType::NVarChar(9) && !code.nullable && !code.identity,
        "unmeasured File Catalog code source"
    );
    code.sql_type = SqlType::NVarChar(11);
    let new = DbSchema::parse_strict(target)?;
    let after = only_physical(&new, table)?;
    let mut definition = super::tables::definition(&new, &after)?;
    // Project the widened field through the original native index declarations.
    ensure!(
        after == expected && definition == super::tables::definition(&old, &expected)?,
        "File Catalog change exceeds the measured code widening"
    );
    let mut versions = after
        .columns
        .iter()
        .enumerate()
        .filter(|(_, column)| column.sql_type == SqlType::Timestamp);
    let (Some((slot, _)), None) = (versions.next(), versions.next()) else {
        anyhow::bail!("Catalog widening requires exactly one row version");
    };
    let mut rows = session.rows(&actual)?;
    for (ordinal, row) in rows.iter_mut().enumerate() {
        crate::cancel::check()?;
        let Some(Cell::RowVersion(version)) = row.get_mut(slot) else {
            anyhow::bail!("Catalog source record lacks its row version");
        };
        *version = ibcmd_filedb::regenerated_row_version(ordinal)?;
    }
    definition.name = actual;
    source.require_current(session)?;
    Ok(Some(Prepared { definition, rows }))
}

enum Copy {
    Source(usize),
    NewEmptyString,
    NewEmptyReference,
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
            && publication.existing_initial_rows().is_empty()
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
    require_relation_inventory(session, &old)?;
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
            ColumnValue::Default {
                value: NativeDefault::EmptyReference,
                column_type: SqlType::Reference,
                when: None,
            } => {
                ensure!(
                    !column.nullable
                        && column.sql_type == SqlType::Reference
                        && !before.columns.iter().any(|old| old.name == column.name),
                    "unmeasured Catalog reference default target"
                );
                additions += 1;
                copy.push(Copy::NewEmptyReference);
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
                        Copy::NewEmptyReference => Cell::Binary(vec![0; 16]),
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
