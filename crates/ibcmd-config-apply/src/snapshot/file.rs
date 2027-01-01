//! Configuration preimages read through the descriptor that owns a File write lock.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, ConfigRow, FieldKind, Row, Table, WriteSession};

use super::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp};

/// Physical identity includes the entire file and its filesystem identity.
/// The executor submits it to `WriteSession::mutate_at_snapshot_guarded`;
/// a semantic snapshot fingerprint alone does not bind application tables.
#[derive(Clone, Debug)]
pub struct FileSnapshot {
    pub storage: ibcmd_filedb::ConfigStorage,
    pub configuration: ConfigurationSnapshot,
    source_identity: String,
    configuration_fingerprint: [u8; 32],
}

impl FileSnapshot {
    pub fn source_identity(&self) -> &str {
        &self.source_identity
    }

    pub fn require_current(&self, session: &WriteSession) -> Result<()> {
        ensure!(
            self.configuration.fingerprint()? == self.configuration_fingerprint,
            "File semantic snapshot changed after it was read"
        );
        ensure!(
            session.snapshot()? == self.source_identity,
            "File source snapshot changed"
        );
        Ok(())
    }

    /// Plan from a proved first-generation projection without changing the
    /// descriptor identity of the interrupted physical source.
    pub(crate) fn project(&self, configuration: ConfigurationSnapshot) -> Result<Self> {
        configuration.validate()?;
        self.with_configuration(configuration)
    }

    pub(crate) fn prospective_selected_stage(&self, rows: &[ConfigRow]) -> Result<Self> {
        ensure!(
            self.configuration.staged.is_empty(),
            "File already has a stage"
        );
        let mut configuration = self.configuration.clone();
        configuration.staged = rows.iter().cloned().map(stored).collect();
        configuration.validate_for_portable_apply()?;
        self.with_configuration(configuration)
    }

    fn with_configuration(&self, configuration: ConfigurationSnapshot) -> Result<Self> {
        let configuration_fingerprint = configuration.fingerprint()?;
        Ok(Self {
            storage: self.storage,
            configuration,
            configuration_fingerprint,
            source_identity: self.source_identity.clone(),
        })
    }
}

fn stored(row: ConfigRow) -> StoredRow {
    StoredRow {
        name: row.file_name,
        part: row.part_no,
        creation: StoredTimestamp::File(row.creation.0),
        modified: StoredTimestamp::File(row.modified.0),
        attributes: row.attributes,
        data_size: row.data_size,
        bytes: row.binary,
    }
}

struct Columns {
    table: String,
    slots: BTreeMap<String, usize>,
}

impl Columns {
    fn checked(table: &Table, fields: &[(&str, FieldKind, u32)]) -> Result<Self> {
        ensure!(
            table.fields.len() == fields.len(),
            "{}: unexpected field count",
            table.name
        );
        let mut slots = BTreeMap::new();
        for (slot, field) in table.fields.iter().enumerate() {
            let (_, kind, length) = fields
                .iter()
                .find(|(name, _, _)| field.name == *name)
                .with_context(|| format!("{}: unknown field {}", table.name, field.name))?;
            ensure!(
                field.kind == *kind
                    && field.length == *length
                    && field.precision == 0
                    && !field.nullable
                    && !field.case_insensitive,
                "{}.{}: unexpected physical field type",
                table.name,
                field.name
            );
            ensure!(
                slots.insert(field.name.clone(), slot).is_none(),
                "{}: duplicate field {}",
                table.name,
                field.name
            );
        }
        Ok(Self {
            table: table.name.clone(),
            slots,
        })
    }

    fn cell<'a>(&self, row: &'a Row, name: &str) -> Result<&'a Cell> {
        ensure!(
            row.len() == self.slots.len(),
            "{}: record width differs from its description",
            self.table
        );
        let slot = self
            .slots
            .get(name)
            .with_context(|| format!("{}: missing field {name}", self.table))?;
        row.get(*slot)
            .with_context(|| format!("{}: missing value {name}", self.table))
    }

    fn number(&self, row: &Row, name: &str) -> Result<i64> {
        let Cell::Number(value) = self.cell(row, name)? else {
            anyhow::bail!("{}.{name}: expected a number", self.table);
        };
        value
            .parse()
            .with_context(|| format!("{}.{name}: invalid integer", self.table))
    }

    fn binary(&self, row: &Row, name: &str) -> Result<Vec<u8>> {
        let Cell::Binary(value) = self.cell(row, name)? else {
            anyhow::bail!("{}.{name}: expected binary data", self.table);
        };
        Ok(value.clone())
    }
}

fn schema_columns(table: &Table) -> Result<Columns> {
    Columns::checked(
        table,
        &[
            ("SCHEMAID", FieldKind::Numeric, 10),
            ("STATUS", FieldKind::Numeric, 10),
            ("CURRENTSCHEMA", FieldKind::Image, 0),
            ("NEWGENCREATED", FieldKind::Image, 0),
            ("NEWGENDROPPED", FieldKind::Image, 0),
        ],
    )
}

fn schema_states(columns: &Columns, rows: &[Row]) -> Result<Vec<SchemaState>> {
    rows.iter()
        .map(|row| {
            Ok(SchemaState {
                id: columns.number(row, "SCHEMAID")?,
                status: columns.number(row, "STATUS")?,
                current_schema: columns.binary(row, "CURRENTSCHEMA")?,
                new_generation_created: columns.binary(row, "NEWGENCREATED")?,
                new_generation_dropped: columns.binary(row, "NEWGENDROPPED")?,
            })
        })
        .collect()
}

/// Read and validate all configuration inputs while retaining the same writer
/// lock. No second descriptor or path-based reader is opened.
pub fn read(session: &mut WriteSession) -> Result<FileSnapshot> {
    let result = read_physical(session)?;
    result.configuration.validate()?;
    Ok(result)
}

/// Same descriptor-owned physical preimages for ordinary selected staging.
/// Its source planner checks native map dialect independently of apply.
pub fn read_for_selected_stage(session: &mut WriteSession) -> Result<FileSnapshot> {
    let result = read_physical(session)?;
    result.configuration.validate_selected_storage()?;
    Ok(result)
}

/// Full physical source for a CF replacement. Unlike an apply, a load
/// replaces its prior stage rather than interpreting or publishing it.
pub fn read_for_cf_stage(session: &mut WriteSession) -> Result<FileSnapshot> {
    let result = read_physical(session)?;
    crate::config_reset::require_ordinary_stage_context(&result.configuration)?;
    Ok(result)
}

/// Reset discards a complete prepared stage, rather than applying it. Its
/// semantic admission is separate from apply (notably a same-generation
/// ordinary stage may be discarded). The whole descriptor and all physical
/// row groups remain bound exactly as in `read`.
pub(crate) fn read_physical(session: &mut WriteSession) -> Result<FileSnapshot> {
    let storage = session.require_main_config()?;
    let source_identity = session.snapshot()?;
    session.validate_table_layouts(&["DBSCHEMA", "SCHEMASTORAGE"])?;
    let active = session
        .config_rows("CONFIG")?
        .into_iter()
        .map(stored)
        .collect();
    let staged = session
        .config_rows("CONFIGSAVE")?
        .into_iter()
        .map(stored)
        .collect();
    let params = session
        .config_rows("PARAMS")?
        .into_iter()
        .map(stored)
        .collect();
    let files = session
        .config_rows("FILES")?
        .into_iter()
        .map(stored)
        .collect();
    let schema = Columns::checked(
        session
            .table("DBSCHEMA")
            .context("File has no DBSCHEMA table")?,
        &[("SERIALIZEDDATA", FieldKind::Image, 0)],
    )?;
    let schemas = session.rows("DBSCHEMA")?;
    let [schema_row] = schemas.as_slice() else {
        anyhow::bail!("DBSCHEMA must contain exactly one row");
    };
    let published_schema = schema.binary(schema_row, "SERIALIZEDDATA")?;
    let columns = schema_columns(
        session
            .table("SCHEMASTORAGE")
            .context("File has no SCHEMASTORAGE table")?,
    )?;
    let schema_storage = schema_states(&columns, &session.rows("SCHEMASTORAGE")?)?;
    let configuration = ConfigurationSnapshot {
        active,
        staged,
        params,
        files,
        published_schema,
        schema_storage,
    };
    let configuration_fingerprint = configuration.fingerprint()?;
    let result = FileSnapshot {
        storage,
        configuration,
        source_identity,
        configuration_fingerprint,
    };
    result.require_current(session)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_filedb::Field;

    fn table() -> Table {
        let fields = [
            ("NEWGENCREATED", FieldKind::Image, 0),
            ("STATUS", FieldKind::Numeric, 10),
            ("CURRENTSCHEMA", FieldKind::Image, 0),
            ("SCHEMAID", FieldKind::Numeric, 10),
            ("NEWGENDROPPED", FieldKind::Image, 0),
        ]
        .into_iter()
        .map(|(name, kind, length)| Field {
            name: name.into(),
            kind,
            length,
            precision: 0,
            nullable: false,
            case_insensitive: false,
        })
        .collect();
        Table {
            name: "SCHEMASTORAGE".into(),
            fields,
            index_names: vec![],
            indexes: vec![],
            records_page: 1,
            blob_page: 2,
            index_page: 0,
        }
    }

    #[test]
    fn service_fields_are_selected_by_name_and_their_native_types() {
        let table = table();
        let columns = schema_columns(&table).unwrap();
        let rows = vec![vec![
            Cell::Binary(vec![1]),
            Cell::Number("100".into()),
            Cell::Binary(vec![2]),
            Cell::Number("0".into()),
            Cell::Binary(vec![3]),
        ]];
        let states = schema_states(&columns, &rows).unwrap();
        let state = states.first().unwrap();
        assert_eq!((state.id, state.status), (0, 100));
        assert_eq!(state.current_schema, [2]);
        assert_eq!(state.new_generation_created, [1]);
        assert_eq!(state.new_generation_dropped, [3]);
        for wrong in [FieldKind::Binary, FieldKind::VarString] {
            let mut changed = table.clone();
            changed
                .fields
                .iter_mut()
                .find(|f| f.name == "STATUS")
                .unwrap()
                .kind = wrong;
            assert!(schema_columns(&changed).is_err());
        }
        let mut changed = table;
        changed
            .fields
            .iter_mut()
            .find(|f| f.name == "STATUS")
            .unwrap()
            .precision = 1;
        assert!(schema_columns(&changed).is_err());
    }

    #[test]
    fn duplicate_columns_missing_values_and_noninteger_status_are_rejected() {
        let mut table = table();
        table.fields.first_mut().unwrap().name = "STATUS".into();
        assert!(schema_columns(&table).is_err());
        let columns = schema_columns(&self::table()).unwrap();
        assert!(schema_states(&columns, &[vec![]]).is_err());
        let rows = vec![vec![
            Cell::Binary(vec![]),
            Cell::Number("100.1".into()),
            Cell::Binary(vec![]),
            Cell::Number("0".into()),
            Cell::Binary(vec![]),
        ]];
        assert!(schema_states(&columns, &rows).is_err());
    }
}
