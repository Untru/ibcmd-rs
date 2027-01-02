//! Configuration preimages read through the descriptor that owns a File write lock.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{
    Cell, ConfigHead, ConfigRow, ConfigStorage, FieldKind, Row, Table, Timestamp, WriteSession,
};

use super::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp};

/// Physical identity includes the entire file and its filesystem identity.
/// The executor submits it to `WriteSession::mutate_at_snapshot_guarded`;
/// a semantic snapshot fingerprint alone does not bind application tables.
#[derive(Clone, Debug)]
pub struct FileSnapshot {
    pub storage: ibcmd_filedb::ConfigStorage,
    pub configuration: ConfigurationSnapshot,
    pub(crate) object_stage: Option<ibcmd_filedb::ObjectReferences>,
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
            object_stage: self.object_stage.clone(),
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
    let result = read_classic_stage(session)?;
    result.configuration.validate_selected_storage()?;
    Ok(result)
}

/// A partial ConfigSave edit preserves the existing schema and its indexes.
pub fn read_for_partial_stage(session: &mut WriteSession) -> Result<FileSnapshot> {
    let result = read_classic_stage(session)?;
    result.configuration.validate_partial_file_storage()?;
    Ok(result)
}

fn read_classic_stage(session: &mut WriteSession) -> Result<FileSnapshot> {
    session
        .configuration_storage()?
        .require_classic_operation("Частичная загрузка файлов")?;
    read_physical(session)
}

/// Full physical source for a CF replacement. Unlike an apply, a load
/// replaces its prior stage rather than interpreting or publishing it.
pub fn read_for_cf_stage(session: &mut WriteSession) -> Result<FileSnapshot> {
    let result = if session.configuration_storage()? == ConfigStorage::Objects {
        let identity = session.snapshot()?;
        let main = session
            .object_configuration(ConfigHead::Main)?
            .context("File configuration storage changed")?;
        // A CF replaces the complete visible main tree. Neither stale
        // CONFIG rows nor the physical version marker are its inventory.
        let rows = object_rows(main.rows)?;
        read_services(session, ConfigStorage::Objects, identity, rows, Vec::new())?
    } else {
        read_physical(session)?
    };
    crate::config_reset::require_ordinary_stage_context(&result.configuration)?;
    Ok(result)
}

/// The first classic publication uses the file UUIDs from config/versions
/// or the projected blob IDs. The native 8.5.4 transition assigns fresh
/// generation and map UUIDs and nil root and version service UUIDs.
fn classic_versions(rows: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
    use crate::mssql_config_apply::versions::parse_versions_plain;
    use ibcmd_restructure::brace::{Brace, serialize_row};
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use uuid::Uuid;

    let packed = rows
        .get_mut("versions")
        .context("missing object inventory")?;
    let mut map = parse_versions_plain(&inflate_complete_row(packed)?)?
        .entries
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    map.insert("root".into(), Uuid::nil());
    map.insert("version".into(), Uuid::nil());
    map.insert("versions".into(), Uuid::new_v4());
    let mut fields = vec![
        Brace::num(1),
        Brace::atom(map.len() + 1),
        Brace::str(""),
        Brace::atom(Uuid::new_v4()),
    ];
    for (name, id) in map {
        crate::cancel::check()?;
        fields.extend([Brace::str(name), Brace::atom(id)]);
    }
    *packed = ibcmd_restructure::names::deflate(&serialize_row(&Brace::list(fields)))?;
    Ok(())
}

pub(crate) fn read_for_apply(session: &mut WriteSession) -> Result<(FileSnapshot, Option<String>)> {
    if session.configuration_storage()? != ConfigStorage::Objects {
        return Ok((read_physical(session)?, None));
    }
    let identity = session.snapshot()?;
    let Some(stage) = session
        .first_object_apply()
        .context("Для применения этой конфигурации в хранилище 8.5.4 используйте штатный ibcmd.")?
    else {
        return Ok((read_physical(session)?, None));
    };
    let (mut rows, references) = match stage {
        ibcmd_filedb::ObjectApplyStage::Settled { generation, rows } => {
            let active = object_rows(rows)?;
            let source = read_services(
                session,
                ConfigStorage::Objects,
                identity,
                active,
                Vec::new(),
            )?;
            return Ok((source, Some(generation)));
        }
        ibcmd_filedb::ObjectApplyStage::First { rows, references } => (rows, references),
    };
    if !rows.is_empty() {
        classic_versions(&mut rows)?;
    }
    let staged = object_rows(rows)?;
    let mut source = read_services(
        session,
        ConfigStorage::Objects,
        identity,
        Vec::new(),
        staged,
    )?;
    if !source.configuration.staged.is_empty() {
        source.object_stage = Some(references);
    }
    Ok((source, None))
}

/// Reset discards a complete prepared stage, rather than applying it. Its
/// semantic admission is separate from apply (notably a same-generation
/// ordinary stage may be discarded). The whole descriptor and all physical
/// row groups remain bound exactly as in `read`.
pub(crate) fn read_physical(session: &mut WriteSession) -> Result<FileSnapshot> {
    let storage = session.require_main_config()?;
    let source_identity = session.snapshot()?;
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
    read_services(session, storage, source_identity, active, staged)
}

// Object blobs have no File row clocks. The first publication planner
// stamps every output part with its publication time.
fn object_rows(rows: BTreeMap<String, Vec<u8>>) -> Result<Vec<StoredRow>> {
    let clock = StoredTimestamp::File(Timestamp::now_utc().0);
    let mut parts = Vec::new();
    for (name, bytes) in rows {
        let data_size = u64::try_from(bytes.len())?;
        ensure!(data_size > 0, "empty packed object row {name}");
        for (part, chunk) in bytes
            .chunks(crate::portable::CONFIG_ROW_PART_BYTES)
            .enumerate()
        {
            crate::cancel::check()?;
            parts.push(StoredRow {
                name: name.clone(),
                part: u32::try_from(part)?,
                creation: clock.clone(),
                modified: clock.clone(),
                attributes: 0,
                data_size,
                bytes: chunk.to_vec(),
            });
        }
    }
    Ok(parts)
}

pub(crate) fn read_services(
    session: &mut WriteSession,
    storage: ConfigStorage,
    source_identity: String,
    active: Vec<StoredRow>,
    staged: Vec<StoredRow>,
) -> Result<FileSnapshot> {
    session.validate_table_layouts(&["DBSCHEMA", "SCHEMASTORAGE"])?;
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
        object_stage: None,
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
    use ibcmd_restructure_engine::restructure::storage;

    const EXTENDED_EMPTY: &[u8] = b"\xef\xbb\xbf{0,\r\n{0},0}";
    const INDEXED: &str = concat!(
        "\u{feff}{0,{1,",
        r#"{"AccumRg7","N",7,"",{1,{"Fld8",0,{1,{"N",10,0,"",0}},"",0}},{0},"#,
        r#"{1,{"Additional1",0,{1,"Fld8"},0,0,0,{0},1,1,""}},"#,
        r#"1,"S",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1",{0}}},9}"#,
    );

    fn source(schema: &[u8], marker: &[u8]) -> ConfigurationSnapshot {
        ConfigurationSnapshot {
            active: vec![StoredRow {
                name: "version".into(),
                part: 0,
                creation: StoredTimestamp::File([0; 7]),
                modified: StoredTimestamp::File([0; 7]),
                attributes: 0,
                data_size: 1,
                bytes: vec![1],
            }],
            staged: vec![],
            params: vec![],
            files: vec![],
            published_schema: schema.to_vec(),
            schema_storage: vec![SchemaState {
                id: 0,
                status: storage::STATUS_IDLE,
                current_schema: schema.to_vec(),
                new_generation_created: marker.to_vec(),
                new_generation_dropped: marker.to_vec(),
            }],
        }
    }

    #[test]
    fn an_extended_additional_index_is_settled_only_for_partial_file_staging() {
        let mut s = source(INDEXED.as_bytes(), EXTENDED_EMPTY);
        s.validate_partial_file_storage().unwrap();
        assert!(s.validate_selected_storage().is_err());
        assert!(s.validate_schema().is_err());
        assert!(crate::config_reset::require_ordinary_stage_context(&s).is_err());

        s.published_schema.push(b' ');
        assert!(s.validate_partial_file_storage().is_err());
        s.published_schema.pop().unwrap();
        s.params = s.active.clone();
        s.params[0].name = "probe_dynupdate_history".into();
        assert!(s.validate_partial_file_storage().is_err());
        s.params.clear();
        s.active[0].name = "DynamicallyUpdated".into();
        assert!(s.validate_partial_file_storage().is_err());
    }

    #[test]
    fn the_file_exception_needs_a_single_applied_main_and_no_stage() {
        let mut s = source(INDEXED.as_bytes(), EXTENDED_EMPTY);
        s.staged = s.active.clone();
        assert!(s.validate_partial_file_storage().is_err());
        s.staged.clear();
        let mut extension = s.schema_storage[0].clone();
        extension.id = 1;
        extension.current_schema = EXTENDED_EMPTY.to_vec();
        s.schema_storage.push(extension);
        assert!(s.validate_partial_file_storage().is_err());
        s.schema_storage.truncate(1);
        s.active.clear();
        assert!(s.validate_partial_file_storage().is_err());
    }

    #[test]
    fn a_matching_published_schema_does_not_prove_a_generation_finished() {
        let classic = br#"{0,{1,{"T","N",7,"",{0},{0},{0},1,"R",{0},{0},"",0,0}}}"#;
        let extended = br#"{0,{1,{"T","N",7,"",{0},{0},{0},1,"R",{0},{0},"",0,0,{0}}},1}"#;
        for (schema, marker) in [
            (storage::EMPTY_GENERATION, storage::EMPTY_GENERATION),
            (classic.as_slice(), storage::EMPTY_GENERATION),
            (extended.as_slice(), EXTENDED_EMPTY),
            (INDEXED.as_bytes(), EXTENDED_EMPTY),
        ] {
            let s = source(schema, marker);
            s.validate_partial_file_storage().unwrap();
            for status in [
                storage::STATUS_CREATED,
                storage::STATUS_LOADED,
                storage::STATUS_DROPPED,
            ] {
                let mut busy = s.clone();
                busy.schema_storage[0].status = status;
                assert!(busy.validate_partial_file_storage().is_err());
            }
            for bad in [classic.as_slice(), extended.as_slice(), b"", b"{0,{0},1}"] {
                let mut busy = s.clone();
                busy.schema_storage[0].new_generation_created = bad.to_vec();
                assert!(busy.validate_partial_file_storage().is_err());
                busy.schema_storage[0].status = storage::STATUS_CREATED;
                assert!(busy.validate_partial_file_storage().is_err());
                let mut dropped = s.clone();
                dropped.schema_storage[0].new_generation_dropped = bad.to_vec();
                assert!(dropped.validate_partial_file_storage().is_err());
            }
        }
    }

    #[test]
    fn file_staging_refuses_mixed_markers_and_unproven_index_shapes() {
        for schema in [
            INDEXED.replace("\"N\",7,\"\"", "\"N\",7,0"),
            INDEXED.replace("NewGen.AdditionalIndexes", "Unknown"),
            INDEXED.replace("Additional1", "Additional2"),
            INDEXED.replace("1,\"NewGen.", "0,\"NewGen."),
            INDEXED.replace("{1,{\"Additional1\"", "{2,{\"Additional1\""),
            INDEXED.replace("1,\"Fld8\"", "1,\"Missing\""),
            INDEXED.replace("{0},1,1,\"\"", "{1,\"Fld8\"},1,1,\"\""),
            INDEXED.replace(",1,1,\"\"", ",0,0,\"\""),
            INDEXED.replace(",1,1,\"\"", ",1,1,\"unknown\""),
            INDEXED.replace(",{0}}},9", ",{1}}},9"),
            INDEXED.replace("},9}", "},0}"),
            INDEXED.replace("{0,{1,", "{0,,{1,"),
        ] {
            let s = source(schema.as_bytes(), EXTENDED_EMPTY);
            assert!(s.validate_partial_file_storage().is_err(), "{schema}");
        }
        for (schema, wrong) in [
            (INDEXED.as_bytes(), storage::EMPTY_GENERATION),
            (storage::EMPTY_GENERATION, EXTENDED_EMPTY),
        ] {
            assert!(
                source(schema, wrong)
                    .validate_partial_file_storage()
                    .is_err()
            );
        }
        let mut mixed = source(INDEXED.as_bytes(), EXTENDED_EMPTY);
        mixed.schema_storage[0].new_generation_dropped = storage::EMPTY_GENERATION.to_vec();
        assert!(mixed.validate_partial_file_storage().is_err());
    }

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
