//! Pure checked first-publication route using only synthetic in-memory metadata.
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure::names::deflate;
use ibcmd_restructure_engine::restructure::storage;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::*;
use crate::{
    mssql_main_activation::{MainActivationRowSource, MainStorageRow},
    snapshot::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp},
    sql::{Dbms, ScriptVariables, SqlLogin, SqlRow, SqlTarget, SqlValue},
};

const CLOCK: &str = "4026-12-01T23:00:00";

#[derive(Debug)]
struct UnusedActivation;
impl MainActivationRowSource for UnusedActivation {
    fn fetch_rows(
        &self,
        _: &SqlExec,
        _: &str,
        _: &str,
        _: &BTreeSet<String>,
    ) -> Result<Vec<MainStorageRow>> {
        bail!("initial apply must not read an existing activation")
    }
}

struct NeverGate;
impl StructuralGate for NeverGate {
    fn name(&self) -> &'static str {
        "never"
    }
    fn check(&self, _: &GateInput<'_>) -> Result<GateVerdict> {
        bail!("first publication used the existing-change gate")
    }
}

fn stored(name: &str, bytes: Vec<u8>) -> StoredRow {
    let clock = StoredTimestamp::SqlServer(CLOCK.into());
    StoredRow {
        name: name.into(),
        part: 0,
        creation: clock.clone(),
        modified: clock,
        attributes: 0,
        data_size: bytes.len() as u64,
        bytes,
    }
}

pub(super) fn stage() -> ConfigurationSnapshot {
    stage_profile(false)
}

#[path = "../../../../tests/support/accumulation_register_source.rs"]
mod accumulation_register_source;
#[path = "../../../../tests/common/initial_constants.rs"]
mod initial_constants;
#[path = "../../../../tests/common/initial_enums.rs"]
mod initial_enums;
#[path = "../../../../tests/common/selected_scalar_templates.rs"]
mod selected_scalar_templates;

pub(crate) fn stage_profile(is85: bool) -> ConfigurationSnapshot {
    stage_profile_with_cohort(is85, false, false, None)
}

pub(crate) fn repair_stage(is85: bool) -> ConfigurationSnapshot {
    stage_profile_with_objects(is85, false, false, None, true, None)
}

pub(crate) fn enum_stage_profile(is85: bool) -> ConfigurationSnapshot {
    stage_profile_with_cohort(is85, true, false, None)
}

pub(crate) fn constant_stage_profile(is85: bool) -> ConfigurationSnapshot {
    stage_profile_with_cohort(is85, false, true, None)
}

pub(crate) fn scheduled_job_stage_profile(is85: bool, predefined: bool) -> ConfigurationSnapshot {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let source = fixtures.join(if is85 {
        "tiny-source"
    } else {
        "empty-xml-8.3.27"
    });
    let xml_version = if is85 { "2.21" } else { "2.20" };
    let mut config = std::fs::read(source.join("Configuration.xml")).unwrap();
    let mut files = vec![(source.join("Configuration.xml"), Arc::new(config.clone()))];
    for family in ["Languages", "CommonModules"] {
        let directory = source.join(family);
        if !directory.exists() {
            continue;
        }
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "xml") {
                let bytes = std::fs::read(&path).unwrap();
                files.push((path, Arc::new(bytes)));
            }
        }
    }
    let has_common_module = files
        .iter()
        .any(|(path, _)| path.ends_with("ФайловаяБазаПроверка.xml"));
    let module_name = "ФайловаяБазаПроверка";
    let mut extra_children = String::new();
    if !has_common_module {
        extra_children.push_str(&format!("<CommonModule>{module_name}</CommonModule>"));
        let module_xml = std::fs::read_to_string(
            fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка.xml"),
        )
        .unwrap()
        .replace("version=\"2.21\"", &format!("version=\"{xml_version}\""));
        files.push((
            source.join(format!("CommonModules/{module_name}.xml")),
            Arc::new(module_xml.into_bytes()),
        ));
    }
    let job_name = if predefined {
        "PredefinedRepairJob"
    } else {
        "OrdinaryRepairJob"
    };
    extra_children.push_str(&format!("<ScheduledJob>{job_name}</ScheduledJob>"));
    config = String::from_utf8(config)
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("{extra_children}</ChildObjects>"),
        )
        .into_bytes();
    files[0].1 = Arc::new(config.clone());
    let job_uuid = if predefined {
        "5db4798b-c975-5597-a3fa-f8fd307ac44a"
    } else {
        "5db4798b-c975-5597-a3fa-f8fd307ac44b"
    };
    let job_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" version=\"{xml_version}\">\n\
\t<ScheduledJob uuid=\"{job_uuid}\">\n\
\t\t<Properties>\n\
\t\t\t<Name>{job_name}</Name>\n\
\t\t\t<Synonym/>\n\
\t\t\t<Comment/>\n\
\t\t\t<MethodName>CommonModule.{module_name}.Run</MethodName>\n\
\t\t\t<Description>Repair control job</Description>\n\
\t\t\t<Key>RepairControlKey</Key>\n\
\t\t\t<Use>true</Use>\n\
\t\t\t<Predefined>{predefined}</Predefined>\n\
\t\t\t<RestartCountOnFailure>3</RestartCountOnFailure>\n\
\t\t\t<RestartIntervalOnFailure>10</RestartIntervalOnFailure>\n\
\t\t</Properties>\n\
\t</ScheduledJob>\n\
</MetaDataObject>"
    );
    files.push((
        source.join(format!("ScheduledJobs/{job_name}.xml")),
        Arc::new(job_xml.into_bytes()),
    ));
    let context = DescriptorContext::with_files(&source, xml_version, &files).unwrap();
    let facts = root::configuration_facts(&config).unwrap();
    let mut staged = vec![
        stored("root", deflate(&root::root_row(&facts)).unwrap()),
        stored(
            "version",
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ];
    let module_bsl = std::fs::read(
        fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
    )
    .unwrap();
    for entry in context.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        let bytes = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        staged.push(stored(&entry.uuid, deflate(&bytes).unwrap()));
        if entry.kind == "CommonModule" {
            let packed =
                ibcmd_module_blob::pack_module_blob_bytes_base_free(&module_bsl, None).unwrap();
            staged.push(stored(&format!("{}.0", entry.uuid), packed.blob));
        }
    }
    let names = staged
        .iter()
        .map(|row| row.name.clone())
        .collect::<Vec<_>>();
    staged.push(stored(
        "versions",
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    ));
    let schema = storage::EMPTY_GENERATION.to_vec();
    ConfigurationSnapshot {
        active: vec![],
        staged,
        params: vec![
            stored("DBNames", deflate(b"{52,{0}}").unwrap()),
            stored("unrelated-param", b"synthetic".to_vec()),
        ],
        files: vec![stored("unrelated-file", b"synthetic".to_vec())],
        published_schema: schema.clone(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: storage::STATUS_IDLE,
            current_schema: schema.clone(),
            new_generation_created: schema.clone(),
            new_generation_dropped: schema,
        }],
    }
}

fn stage_profile_with_cohort(
    is85: bool,
    enums: bool,
    constants: bool,
    accumulation: Option<accumulation_register_source::Case>,
) -> ConfigurationSnapshot {
    stage_profile_with_objects(is85, enums, constants, accumulation, false, None)
}

fn stage_profile_with_objects(
    is85: bool,
    enums: bool,
    constants: bool,
    accumulation: Option<accumulation_register_source::Case>,
    repair: bool,
    exchange: Option<&str>,
) -> ConfigurationSnapshot {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let source = fixtures.join(if is85 {
        "tiny-source"
    } else {
        "empty-xml-8.3.27"
    });
    let mut config = std::fs::read(source.join("Configuration.xml")).unwrap();
    let mut files = vec![(source.join("Configuration.xml"), Arc::new(config.clone()))];
    for family in ["Languages", "CommonModules"] {
        let directory = source.join(family);
        if !directory.exists() {
            continue;
        }
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "xml") {
                let bytes = std::fs::read(&path).unwrap();
                files.push((path, Arc::new(bytes)));
            }
        }
    }
    if enums {
        initial_enums::append(&fixtures, &source, is85, &mut config, &mut files);
    }
    if constants {
        initial_constants::append(&fixtures, &source, is85, false, &mut config, &mut files);
    }
    if let Some(case) = accumulation {
        accumulation_register_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            is85,
            &mut config,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(config.clone());
    }
    if let Some(exchange) = exchange {
        let relative = format!("ExchangePlans/{exchange}.xml");
        let native = fixtures
            .join("../1c-fixtures/coverage")
            .join(if is85 { "8.5.1.1529" } else { "8.3.27.2214" })
            .join("combined/native");
        files.push((
            source.join(&relative),
            Arc::new(std::fs::read(native.join(relative)).unwrap()),
        ));
        config = String::from_utf8(config)
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<ExchangePlan>{exchange}</ExchangePlan></ChildObjects>"),
            )
            .into_bytes();
        files[0].1 = Arc::new(config.clone());
    }
    if repair {
        config = String::from_utf8(config)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<Catalog>CovTemplate</Catalog><Document>CovTemplate</Document></ChildObjects>",
            )
            .into_bytes();
        files[0].1 = Arc::new(config.clone());
        let coverage = fixtures.join("../1c-fixtures/coverage");
        for (family, folder) in [("Catalogs", "catalogs"), ("Documents", "documents")] {
            let native = if is85 {
                coverage.join("8.5.1.1529/combined")
            } else {
                coverage.join("8.3.27.2342").join(folder)
            };
            let relative = format!("{family}/CovTemplate.xml");
            files.push((
                source.join(&relative),
                Arc::new(std::fs::read(native.join("native").join(relative)).unwrap()),
            ));
        }
    }
    let context =
        DescriptorContext::with_files(&source, if is85 { "2.21" } else { "2.20" }, &files).unwrap();
    let facts = root::configuration_facts(&config).unwrap();
    let mut staged = vec![
        stored("root", deflate(&root::root_row(&facts)).unwrap()),
        stored(
            "version",
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ];
    for entry in context.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        let bytes = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        staged.push(stored(&entry.uuid, deflate(&bytes).unwrap()));
        if entry.kind == "CommonModule" {
            let module =
                std::fs::read(source.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"))
                    .unwrap();
            let packed =
                ibcmd_module_blob::pack_module_blob_bytes_base_free(&module, None).unwrap();
            staged.push(stored(&format!("{}.0", entry.uuid), packed.blob));
        }
    }
    let names = staged
        .iter()
        .map(|row| row.name.clone())
        .collect::<Vec<_>>();
    staged.push(stored(
        "versions",
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    ));
    let schema = storage::EMPTY_GENERATION.to_vec();
    ConfigurationSnapshot {
        active: vec![],
        staged,
        params: vec![
            stored("DBNames", deflate(b"{52,{0}}").unwrap()),
            stored("unrelated-param", b"synthetic".to_vec()),
        ],
        files: vec![stored("unrelated-file", b"synthetic".to_vec())],
        published_schema: schema.clone(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: storage::STATUS_IDLE,
            current_schema: schema.clone(),
            new_generation_created: schema.clone(),
            new_generation_dropped: schema,
        }],
    }
}

fn scalar_body(extension: &str, bytes: &[u8]) -> Vec<u8> {
    use ibcmd_compiler_families::compiler::families::template_payload;
    if extension == "txt" {
        template_payload::encode_text_source(bytes).unwrap()
    } else {
        template_payload::encode_binary_source(bytes).unwrap()
    }
}

fn scalar_first_stage_85() -> ConfigurationSnapshot {
    let mut blank = stage_profile(true);
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let source = fixtures.join("tiny-source");
    let path = source.join("Configuration.xml");
    let mut configuration = std::fs::read(&path).unwrap();
    let mut files = vec![(path, Arc::new(configuration.clone()))];
    for folder in ["Languages", "CommonModules"] {
        for item in std::fs::read_dir(source.join(folder)).unwrap() {
            let path = item.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "xml") {
                files.push((path.clone(), Arc::new(std::fs::read(path).unwrap())));
            }
        }
    }
    selected_scalar_templates::append(&fixtures, &source, true, &mut configuration, &mut files);
    let facts = root::configuration_facts(&configuration).unwrap();
    let context = DescriptorContext::with_files(&source, "2.21", &files).unwrap();
    blank
        .staged
        .retain(|row| row.name != facts.uuid && row.name != "versions");
    for entry in context
        .index
        .objects
        .values()
        .filter(|entry| entry.uuid == facts.uuid || entry.kind == "CommonTemplate")
    {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        blank.staged.push(stored(
            &entry.uuid,
            deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap()).unwrap(),
        ));
    }
    for (i, (_, _, extension, id)) in selected_scalar_templates::TEMPLATES.iter().enumerate() {
        blank.staged.push(stored(
            &format!("{}.0", Uuid::from_u128(*id)),
            scalar_body(extension, selected_scalar_templates::INITIAL[i]),
        ));
    }
    let names = blank
        .staged
        .iter()
        .map(|row| row.name.clone())
        .collect::<Vec<_>>();
    blank.staged.push(stored(
        "versions",
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    ));
    blank
}

fn text(s: impl Into<String>) -> SqlValue {
    SqlValue::Text(s.into())
}
fn integer(n: i64) -> SqlValue {
    SqlValue::Int(n)
}
fn timestamp(row: &StoredTimestamp) -> String {
    let StoredTimestamp::SqlServer(value) = row else {
        panic!("SQL Server fixture clock")
    };
    value.clone()
}
fn values(row: &StoredRow, meta: bool) -> Vec<SqlValue> {
    if meta {
        vec![
            text(&row.name),
            integer(i64::from(row.part)),
            integer(row.data_size as i64),
            integer(row.bytes.len() as i64),
            integer(i64::from(row.attributes)),
            text(timestamp(&row.creation).replace('T', " ")),
            text(timestamp(&row.modified).replace('T', " ")),
            text(model::hex_lower(&Sha256::digest(&row.bytes))),
        ]
    } else {
        vec![
            text(&row.name),
            integer(i64::from(row.part)),
            text(timestamp(&row.creation)),
            text(timestamp(&row.modified)),
            integer(i64::from(row.attributes)),
            integer(row.data_size as i64),
            SqlValue::Binary(row.bytes.clone()),
            integer(row.bytes.len() as i64),
        ]
    }
}

struct Mock {
    source: ConfigurationSnapshot,
    stage_drift: bool,
    fail_seed_receipt: bool,
    registration_pending: bool,
}
impl SqlClient for Mock {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, script: &str, _: ScriptVariables) -> Result<()> {
        if self.fail_seed_receipt {
            assert!(script.contains("IF @seed_count<>1 THROW"));
            if script.contains("INSERT INTO dbo._AccumRgOpt") {
                assert!(
                    script
                        .contains("_MinPeriod=CONVERT(datetime2(0),N''5999-11-01T00:00:00'',126)")
                );
            } else {
                assert!(script.contains("_RecordKey=0x31"));
            }
            assert!(script.contains("IF @@TRANCOUNT>0 ROLLBACK TRANSACTION;"));
            bail!("synthetic SQL Server initial records postcondition receipt failed");
        }
        bail!("dry-run fixture must not publish")
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        bail!("dry-run fixture must not mutate")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        bail!("first fixture must not use JSON query")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        bail!("dry-run fixture must not mutate")
    }
    fn read_rows(
        &self,
        query: &str,
        _: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        let mut emit = |values| {
            each(SqlRow {
                result_set: 0,
                values,
            })
        };
        if query.contains("N'IDENTITY|'") {
            emit(vec![text("IDENTITY|7|80313")])?;
            let columns = [
                "1|FileName|nvarchar|256|0|0|0",
                "2|Creation|datetime2|6|19|0|0",
                "3|Modified|datetime2|6|19|0|0",
                "4|Attributes|smallint|2|5|0|0",
                "5|DataSize|bigint|8|19|0|0",
                "6|BinaryData|varbinary|-1|0|0|0",
                "7|PartNo|int|4|10|0|0",
            ];
            for table in [
                "Config",
                "ConfigCAS",
                "ConfigCASSave",
                "ConfigSave",
                "Params",
            ] {
                for col in columns {
                    emit(vec![text(format!("COLUMN|{table}|{col}"))])?;
                }
            }
            return Ok(());
        }
        if query.ends_with(".dbo.ConfigSave ORDER BY FileName, PartNo")
            && query.contains("HASHBYTES")
        {
            for row in &self.source.staged {
                let mut meta = values(row, true);
                if self.stage_drift {
                    meta[7] = text("0".repeat(64));
                }
                emit(meta)?;
            }
            return Ok(());
        }
        if query.starts_with("SELECT COUNT_BIG(*) FROM ") && query.ends_with(".dbo.Config") {
            return emit(vec![integer(self.source.active.len() as i64)]);
        }
        if query.contains("OBJECT_ID")
            && query.contains("_ConfigChngR_ExtProps")
            && query.contains("_ConfigChngR")
        {
            return emit(vec![integer(i64::from(!self.registration_pending))]);
        }
        if query.contains(".dbo.Params WHERE FileName LIKE")
            || query.contains(".dbo.SchemaStorage WHERE Status <> 100")
        {
            return emit(vec![integer(0)]);
        }
        if query.starts_with("USE ") && query.ends_with("SELECT CAST(1 AS bigint);") {
            return emit(vec![integer(1)]);
        }
        if query.contains("AS service_column") {
            for header in [
                "DBSchema|1|SerializedData|varbinary|-1|0",
                "SchemaStorage|1|SchemaID|int|4|10",
                "SchemaStorage|2|Status|int|4|10",
                "SchemaStorage|3|CurrentSchema|varbinary|-1|0",
                "SchemaStorage|4|NewGenCreated|varbinary|-1|0",
                "SchemaStorage|5|NewGenDropped|varbinary|-1|0",
            ] {
                emit(vec![text(format!("{header}|0|0|0|0|0|0|0|0|0|0|0|1"))])?;
            }
            for table in ["_ExtensionsInfo", "_ExtensionsInfoNGS"] {
                for header in [
                    "1|_IDRRef|binary|16|0",
                    "2|_ExtensionOrder|numeric|5|9",
                    "3|_ExtName|nvarchar|510|0",
                    "4|_UpdateTime|datetime2|6|19",
                    "5|_ExtensionUsePurpose|numeric|5|2",
                    "6|_ExtensionScope|numeric|5|2",
                    "7|_ExtensionZippedInfo|varbinary|-1|0",
                    "8|_MasterNode|nvarchar|-1|0",
                    "9|_UsedInDistributedInfoBase|binary|1|0",
                    "10|_Version|timestamp|8|0",
                ] {
                    emit(vec![text(format!(
                        "{table}|{header}|0|0|0|0|0|0|0|0|0|0|0|1"
                    ))])?;
                }
            }
            for table in ["_ExtensionsRestruct", "_ExtensionsRestructNGS"] {
                for header in [
                    "1|_ExtDataID|binary|16|0",
                    "2|_RestructData|varbinary|-1|0",
                    "3|_RestructDataInt|numeric|5|9",
                    "4|_RestructDataType|numeric|5|9",
                ] {
                    emit(vec![text(format!(
                        "{table}|{header}|0|0|0|0|0|0|0|0|0|0|0|1"
                    ))])?;
                }
            }
            return Ok(());
        }
        if query.contains("AS service_key") {
            for (table, column) in [
                ("SchemaStorage", "SchemaID"),
                ("_ExtensionsInfo", "_IDRRef"),
                ("_ExtensionsInfoNGS", "_IDRRef"),
            ] {
                emit(vec![text(format!(
                    "{table}|PRIMARY|1|1|1|0|0|0|1|{column}|0|0"
                ))])?;
            }
            for table in ["_ExtensionsRestruct", "_ExtensionsRestructNGS"] {
                for (index, ordinal, column) in [
                    (1, 1, "_ExtDataID"),
                    (2, 1, "_ExtDataID"),
                    (2, 2, "_RestructDataType"),
                ] {
                    emit(vec![text(format!(
                        "{table}|{table}_{index}|2|0|0|0|0|0|{ordinal}|{column}|0|0"
                    ))])?;
                }
            }
            return Ok(());
        }
        if query.starts_with("SELECT FileName, PartNo, CONVERT(varchar(33), Creation, 126)") {
            for (name, rows) in [
                ("Config", &self.source.active),
                ("ConfigSave", &self.source.staged),
                ("Params", &self.source.params),
                ("Files", &self.source.files),
            ] {
                if query.ends_with(&format!(".dbo.{name} ORDER BY FileName, PartNo")) {
                    for row in rows {
                        emit(values(row, false))?;
                    }
                    return Ok(());
                }
            }
        }
        if query.starts_with("SELECT SerializedData FROM ") {
            return emit(vec![SqlValue::Binary(self.source.published_schema.clone())]);
        }
        if query.starts_with(
            "SELECT SchemaID, Status, CurrentSchema, NewGenCreated, NewGenDropped FROM ",
        ) {
            for state in &self.source.schema_storage {
                emit(vec![
                    integer(state.id),
                    integer(state.status),
                    SqlValue::Binary(state.current_schema.clone()),
                    SqlValue::Binary(state.new_generation_created.clone()),
                    SqlValue::Binary(state.new_generation_dropped.clone()),
                ])?;
            }
            return Ok(());
        }
        if query.contains(".dbo._YearOffset") && query.starts_with("SELECT Offset FROM ") {
            return emit(vec![integer(2000)]);
        }
        if query.contains("DATEADD(year,") && query.contains("SYSDATETIME()") {
            return emit(vec![text(CLOCK)]);
        }
        if query.contains("ROOT('storage')") {
            return emit(vec![
                text("0".repeat(64)),
                integer(1),
                integer(7),
                integer(80313),
            ]);
        }
        if query.contains("COUNT_BIG(*) FROM")
            && [
                ".dbo.ConfigCAS",
                ".dbo.ConfigCASSave",
                ".dbo._ExtensionsInfo",
                ".dbo._ExtensionsInfoNGS",
                ".dbo._ExtensionsRestruct",
                ".dbo._ExtensionsRestructNGS",
            ]
            .iter()
            .any(|name| query.ends_with(name))
        {
            return emit(vec![integer(0)]);
        }
        bail!("unexpected non-first planning read: {query}")
    }
}

fn mock(source: ConfigurationSnapshot) -> SqlExec {
    mock_registration(source, false)
}

fn mock_registration(source: ConfigurationSnapshot, registration_pending: bool) -> SqlExec {
    SqlExec::with_client(
        SqlTarget {
            server: "synthetic".into(),
            database: Some("synthetic".into()),
            login: SqlLogin::Integrated,
            trust_server_certificate: false,
        },
        Box::new(Mock {
            source,
            stage_drift: false,
            fail_seed_receipt: false,
            registration_pending,
        }),
    )
}

#[test]
fn first_route_uses_common_plan_instead_of_existing_change_gate() {
    let source = stage();
    let sql = mock(source);
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_3_27_2214,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let plan = plan_with_gate(&sql, &options, &NeverGate).unwrap();
    assert!(plan.report.new_generation.is_some());
    let script = plan.script.expect("common first-publication transaction");
    assert!(script.contains("BEGIN TRANSACTION"));
    assert!(script.contains("COMMIT TRANSACTION"));
    assert!(script.contains("DELETE FROM dbo.ConfigSave"));
    assert!(script.contains("snapshot guard requires a transaction"));
}

#[test]
fn first_enum_route_renders_exact_seed_dml_and_held_postimage_before_finish() {
    use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};

    for (is85, profile) in [
        (false, MssqlNativePlatformProfile::Platform8_3_27_2214),
        (true, MssqlNativePlatformProfile::Platform8_5_1_1529),
    ] {
        let source = enum_stage_profile(is85);
        let mut options = ConfigApplyOptions::new(
            "synthetic",
            profile,
            |_, _| bail!("unused adoption reader"),
            &UnusedActivation,
        );
        options.dry_run = true;
        for rehearse in [false, true] {
            options.rehearse = rehearse;
            let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
            let script = plan.script.expect("ordinary first seeded transaction");
            assert!(script.contains("create table dbo._Enum53"));
            assert!(script.contains("create table dbo._Enum54"));
            assert!(script.contains("_EnumOrder numeric(10, 0) not null"));
            assert!(!script.contains("INSERT INTO dbo._Enum53"));
            let seeds = [
                "INSERT INTO dbo._Enum54 (_IDRRef,_EnumOrder) VALUES(0x000000000000C0030000000000000000,0);",
                "INSERT INTO dbo._Enum54 (_IDRRef,_EnumOrder) VALUES(0x000000000000C0010000000000000000,1);",
                "INSERT INTO dbo._Enum54 (_IDRRef,_EnumOrder) VALUES(0x000000000000C0020000000000000000,2);",
            ];
            let positions =
                seeds.map(|seed| script.find(seed).expect("exact descriptor-ordered seed"));
            assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
            let proof = script.find("SELECT @seed_count=COUNT_BIG(*) FROM dbo._Enum54 WITH(TABLOCKX,HOLDLOCK) OPTION (EXPAND VIEWS)").unwrap();
            let end = script
                .find(if rehearse {
                    "ROLLBACK TRANSACTION;\nEND TRY"
                } else {
                    "COMMIT TRANSACTION;\nEND TRY"
                })
                .unwrap();
            assert!(positions[2] < proof && proof < end);
            assert!(script[proof..end].contains("IF @seed_count<>3 THROW"));
            for seed in [
                "0x000000000000C0030000000000000000 AND _EnumOrder=0",
                "0x000000000000C0010000000000000000 AND _EnumOrder=1",
                "0x000000000000C0020000000000000000 AND _EnumOrder=2",
            ] {
                assert!(script[proof..end].contains(seed));
            }
            assert!(script.contains("sys.security_predicates"));
            assert!(script.contains("IF @@TRANCOUNT>0 ROLLBACK TRANSACTION;"));
        }
        options.rehearse = false;
        let published = crate::portable::plan_first(
            &source,
            &BootstrapOptions {
                profile: if is85 {
                    BootstrapProfile::Platform85
                } else {
                    BootstrapProfile::Platform83
                },
                ..Default::default()
            },
            &StoredTimestamp::SqlServer(CLOCK.into()),
        )
        .unwrap();
        let repeat =
            plan_with_gate(&mock(published.output().clone()), &options, &NeverGate).unwrap();
        assert!(repeat.report.nothing_to_apply && repeat.script.is_none());
    }
}

#[test]
fn first_constant_route_renders_exact_typed_singletons_and_held_postimage() {
    use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
    let cells = [
        "0x00",
        "N''",
        "0",
        "CONVERT(datetime2(0),N'2001-01-01T00:00:00',126)",
        "N''",
        "N''",
        "0x00000000000000000000000000000000",
        "0x01010800000000000000EFBBBF7B2255227D",
    ];
    for (is85, profile) in [
        (false, MssqlNativePlatformProfile::Platform8_3_27_2214),
        (true, MssqlNativePlatformProfile::Platform8_5_1_1529),
    ] {
        let source = constant_stage_profile(is85);
        assert!(
            source
                .staged
                .iter()
                .any(|r| r.name == initial_constants::owner_id(0))
        );
        let mut options = ConfigApplyOptions::new(
            "synthetic",
            profile,
            |_, _| bail!("unused adoption reader"),
            &UnusedActivation,
        );
        options.dry_run = true;
        for rehearse in [false, true] {
            options.rehearse = rehearse;
            let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
            let script = plan.script.unwrap();
            let end = script
                .find(if rehearse {
                    "ROLLBACK TRANSACTION;\nEND TRY"
                } else {
                    "COMMIT TRANSACTION;\nEND TRY"
                })
                .unwrap();
            for (i, cell) in cells.iter().enumerate() {
                let n = 53 + 2 * i;
                let fld = n + 1;
                let seed = format!(
                    "INSERT INTO dbo._Const{n} (_Fld{fld},_RecordKey) VALUES({cell},0x31);"
                );
                let written = script
                    .find(&seed)
                    .unwrap_or_else(|| panic!("missing {seed}"));
                let lock = format!(
                    "SELECT @seed_count=COUNT_BIG(*) FROM dbo._Const{n} WITH(TABLOCKX,HOLDLOCK) OPTION (EXPAND VIEWS)"
                );
                let proof = script.find(&lock).unwrap();
                assert!(written < proof && proof < end);
                let proof_slice = &script[proof..end];
                assert!(proof_slice.contains("IF @seed_count<>1 THROW"));
                assert!(proof_slice.contains("_RecordKey=0x31"));
            }
            for predicate in [
                "_Fld54=0x00",
                "DATALENGTH(_Fld56)=0",
                "_Fld58=0",
                "_Fld60=CONVERT(datetime2(0),N''2001-01-01T00:00:00'',126)",
                "DATALENGTH(_Fld62)=10 AND CONVERT(varbinary(max),_Fld62)=CONVERT(varbinary(max),CONVERT(nchar(5),N''''))",
                "DATALENGTH(_Fld64)=0",
                "_Fld66=0x00000000000000000000000000000000",
                "DATALENGTH(_Fld68)=18 AND _Fld68=0x01010800000000000000EFBBBF7B2255227D",
            ] {
                assert!(
                    script.contains(predicate),
                    "missing exact held postimage {predicate}"
                );
            }
            assert!(
                script.contains("sys.security_predicates")
                    && script.contains("_YearOffset changed since the plan was made")
                    && script.contains("IF @@TRANCOUNT>0 ROLLBACK TRANSACTION;")
            );
        }
        options.rehearse = false;
        let published = crate::portable::plan_first(
            &source,
            &BootstrapOptions {
                profile: if is85 {
                    BootstrapProfile::Platform85
                } else {
                    BootstrapProfile::Platform83
                },
                ..Default::default()
            },
            &StoredTimestamp::SqlServer(CLOCK.into()),
        )
        .unwrap();
        let repeat =
            plan_with_gate(&mock(published.output().clone()), &options, &NeverGate).unwrap();
        assert!(repeat.report.nothing_to_apply && repeat.script.is_none());
        let sql = SqlExec::with_client(
            SqlTarget {
                server: "synthetic".into(),
                database: Some("synthetic".into()),
                login: SqlLogin::Integrated,
                trust_server_certificate: false,
            },
            Box::new(Mock {
                source,
                stage_drift: true,
                fail_seed_receipt: false,
                registration_pending: false,
            }),
        );
        assert!(plan_with_gate(&sql, &options, &NeverGate).is_err());
    }
}

#[test]
fn first_accumulation_option_renders_typed_seed_and_failed_receipt_preserves_recovery() {
    use crate::test_scratch::TestScratch;
    use accumulation_register_source::Case;
    use ibcmd_restructure::initial::InitialValue;
    use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
    for (is85, profile) in [
        (false, MssqlNativePlatformProfile::Platform8_3_27_2214),
        (true, MssqlNativePlatformProfile::Platform8_5_1_1529),
    ] {
        let bootstrap = BootstrapOptions {
            profile: if is85 {
                BootstrapProfile::Platform85
            } else {
                BootstrapProfile::Platform83
            },
            ..Default::default()
        };
        for case in accumulation_register_source::CONTROL_CASES
            .iter()
            .copied()
            .filter(|case| {
                matches!(
                    case,
                    Case::SplitMembers | Case::LobDimension | Case::MissingRecorder
                )
            })
        {
            let source = stage_profile_with_cohort(is85, false, false, Some(case));
            let mut options = ConfigApplyOptions::new(
                "synthetic",
                profile,
                |_, _| bail!("unused adoption reader"),
                &UnusedActivation,
            );
            options.dry_run = true;
            if case != Case::SplitMembers {
                assert!(plan_with_gate(&mock(source), &options, &NeverGate).is_err());
                continue;
            }
            let publication = crate::portable::plan_first(
                &source,
                &bootstrap,
                &StoredTimestamp::SqlServer(CLOCK.into()),
            )
            .unwrap();
            let [seed] = publication.initial_rows() else {
                panic!("one split option seed")
            };
            let InitialValue::Binary16(id) = &seed.rows()[0][0] else {
                panic!("expected GUID")
            };
            let guid = id
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<String>();
            let name = seed.table();
            for rehearse in [false, true] {
                options.rehearse = rehearse;
                let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
                let script = plan.script.unwrap();
                let insert = format!(
                    "INSERT INTO dbo.{name} (_RegID,_Period,_ActualPeriod,_Periodicity,_RepetitionFactor,_UseTotals,_MinPeriod,_UseSplitter,_MinCalculatedPeriod) VALUES(0x{guid},CONVERT(datetime2(0),N'2001-01-01T00:00:00',126),0x01,9,1,0,CONVERT(datetime2(0),N'5999-11-01T00:00:00',126),0x01,CONVERT(datetime2(0),N'2001-01-01T00:00:00',126));"
                );
                let insert = script
                    .find(&insert)
                    .expect("exact typed split option INSERT");
                let verify=script.find(&format!("SELECT @seed_count=COUNT_BIG(*) FROM dbo.{name} WITH(TABLOCKX,HOLDLOCK) OPTION (EXPAND VIEWS)")).unwrap();
                let end = script
                    .find(if rehearse {
                        "ROLLBACK TRANSACTION;\nEND TRY"
                    } else {
                        "COMMIT TRANSACTION;\nEND TRY"
                    })
                    .unwrap();
                assert!(insert < verify && verify < end);
                assert!(script[verify..end].contains("IF @seed_count<>1 THROW"));
                for predicate in [
                    format!("_RegID=0x{guid}"),
                    "_MinPeriod=CONVERT(datetime2(0),N''5999-11-01T00:00:00'',126)".into(),
                    "_UseSplitter=0x01".into(),
                ] {
                    assert!(script[verify..end].contains(&predicate), "{predicate}");
                }
                assert!(
                    script.contains("IF @@TRANCOUNT>0 ROLLBACK TRANSACTION;")
                        && script.contains("_YearOffset changed since the plan was made")
                );
            }
            options.rehearse = false;
            let repeat =
                plan_with_gate(&mock(publication.output().clone()), &options, &NeverGate).unwrap();
            assert!(repeat.report.nothing_to_apply && repeat.script.is_none());
            let fingerprint = model::hex_lower(&source.fingerprint().unwrap());
            let client = SqlExec::with_client(
                SqlTarget {
                    server: "synthetic".into(),
                    database: Some("synthetic".into()),
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                },
                Box::new(Mock {
                    source,
                    stage_drift: false,
                    fail_seed_receipt: true,
                    registration_pending: false,
                }),
            );
            let scratch = TestScratch::adopt(std::env::temp_dir().join(format!(
                "ibcmd-first-accumulation-receipt-{}",
                Uuid::new_v4().simple()
            )));
            let artifact = scratch.join("recovery");
            options.dry_run = false;
            options.exclusivity = Exclusivity::Assumed;
            options.backup = BackupPolicy::Acknowledged;
            options.recovery_dir = Some(artifact.clone());
            let err = apply_with_gate(&client, &options, &NeverGate).unwrap_err();
            assert!(
                format!("{err:#}")
                    .contains("synthetic SQL Server initial records postcondition receipt failed")
            );
            let manifest: serde_json::Value =
                serde_json::from_slice(&std::fs::read(artifact.join("manifest.json")).unwrap())
                    .unwrap();
            assert_eq!(manifest["source_sha256"], fingerprint);
            assert_eq!(
                manifest["initial_rows"],
                serde_json::to_value(publication.initial_rows()).unwrap()
            );
            assert!(artifact.join("changed-preimages.json").is_file());
            assert!(!artifact.join("restore.sql").exists());
        }
    }
}

#[test]
fn first_constant_route_propagates_failed_seed_receipt_and_retains_preimages() {
    use crate::test_scratch::TestScratch;
    for (is85, profile) in [
        (false, MssqlNativePlatformProfile::Platform8_3_27_2214),
        (true, MssqlNativePlatformProfile::Platform8_5_1_1529),
    ] {
        let source = constant_stage_profile(is85);
        let fingerprint = model::hex_lower(&source.fingerprint().unwrap());
        let client = SqlExec::with_client(
            SqlTarget {
                server: "synthetic".into(),
                database: Some("synthetic".into()),
                login: SqlLogin::Integrated,
                trust_server_certificate: false,
            },
            Box::new(Mock {
                source,
                stage_drift: false,
                fail_seed_receipt: true,
                registration_pending: false,
            }),
        );
        let scratch = TestScratch::adopt(std::env::temp_dir().join(format!(
            "ibcmd-first-constant-receipt-{}",
            Uuid::new_v4().simple()
        )));
        let mut options = ConfigApplyOptions::new(
            "synthetic",
            profile,
            |_, _| bail!("unused adoption reader"),
            &UnusedActivation,
        );
        options.exclusivity = Exclusivity::Assumed;
        options.backup = BackupPolicy::Acknowledged;
        let artifact = scratch.join("recovery");
        options.recovery_dir = Some(artifact.clone());
        let err = apply_with_gate(&client, &options, &NeverGate).unwrap_err();
        assert!(
            format!("{err:#}")
                .contains("synthetic SQL Server initial records postcondition receipt failed")
        );
        assert!(format!("{err:#}").contains("verify rollback or commit before retrying"));
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(artifact.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["source_sha256"], fingerprint);
        assert_eq!(manifest["initial_rows"].as_array().unwrap().len(), 8);
        assert_eq!(manifest["schema_version"], 2);
        assert!(artifact.join("changed-preimages.json").is_file());
        assert!(!artifact.join("restore.sql").exists());
    }
}

#[test]
fn exact_851529_allows_first_and_repeat_but_not_a_later_stage() {
    let mut source = stage_profile(true);
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
    assert!(plan.report.new_generation.is_some());
    assert!(plan.script.is_some());
    source.active = source.staged.clone();
    assert!(plan_with_gate(&mock(source.clone()), &options, &NeverGate).is_err());
    source.staged.clear();
    let repeat = plan_with_gate(&mock(source), &options, &NeverGate).unwrap();
    assert!(repeat.report.nothing_to_apply);
    assert!(repeat.script.is_none());
}

fn ordinary_existing_85() -> ConfigurationSnapshot {
    use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
    crate::portable::plan_first(
        &stage_profile(true),
        &BootstrapOptions {
            profile: BootstrapProfile::Platform85,
            ..Default::default()
        },
        &StoredTimestamp::SqlServer(CLOCK.into()),
    )
    .unwrap()
    .output()
    .clone()
}

fn ordinary_existing_module_stage_85() -> ConfigurationSnapshot {
    let mut source = ordinary_existing_85();
    let body_name = "6d1c2a0e-1cd0-4f00-9a00-000000000001.0";
    let active = |name: &str| {
        source
            .active
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .clone()
    };
    let mut body = active(body_name);
    let old = String::from_utf8(ibcmd_module_blob::unpack_module_blob_text(&body.bytes).unwrap())
        .unwrap();
    let edited = old.replace("Возврат 42;", "Возврат 43;");
    assert_ne!(old, edited);
    body.bytes =
        ibcmd_module_blob::pack_module_blob_bytes(edited.as_bytes(), Some(&body.bytes), None)
            .unwrap()
            .blob;
    body.data_size = body.bytes.len() as u64;
    let mut versions = active("versions");
    versions.bytes =
        ibcmd_module_blob::patch_versions_blob_bytes(&versions.bytes, &[body_name.into()], false)
            .unwrap()
            .blob;
    versions.data_size = versions.bytes.len() as u64;
    source.staged = vec![active("root"), active("version"), body, versions];
    source
}

#[test]
fn exact_851529_scalar_template_uses_portable_copy_and_retains_exact_preimages() {
    use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
    let mut source = crate::portable::plan_first(
        &scalar_first_stage_85(),
        &BootstrapOptions {
            profile: BootstrapProfile::Platform85,
            ..Default::default()
        },
        &StoredTimestamp::SqlServer(CLOCK.into()),
    )
    .unwrap()
    .output()
    .clone();
    let active = |name: &str| {
        source
            .active
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .clone()
    };
    let mut staged = vec![active("root"), active("version")];
    let mut changed = Vec::new();
    for (i, (_, _, extension, id)) in selected_scalar_templates::TEMPLATES.iter().enumerate() {
        let owner = Uuid::from_u128(*id).to_string();
        let body = format!("{owner}.0");
        let mut descriptor = active(&owner);
        descriptor.modified = StoredTimestamp::SqlServer("4026-12-02T00:00:00".into());
        staged.push(descriptor);
        staged.push(stored(
            &body,
            scalar_body(extension, selected_scalar_templates::CHANGED[i]),
        ));
        changed.extend([owner, body]);
    }
    staged.push(stored(
        "versions",
        ibcmd_module_blob::patch_versions_blob_bytes(&active("versions").bytes, &changed, true)
            .unwrap()
            .blob,
    ));
    source.staged = staged;
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
    let script = plan.script.as_deref().unwrap();
    assert_eq!(
        script
            .matches("snapshot guard requires a transaction")
            .count(),
        2
    );
    assert!(script.contains("INSERT INTO dbo.Config (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) SELECT FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo FROM dbo.ConfigSave"));
    assert!(
        script.contains("DELETE FROM dbo.ConfigSave;") && script.contains("COMMIT TRANSACTION;")
    );
    assert!(
        !script.contains("INSERT INTO dbo.Params (")
            && !script.contains("UPDATE dbo.SchemaStorage SET")
            && !script.to_ascii_lowercase().contains("create table dbo.")
    );
    let scratch = crate::test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
        "ibcmd-scalar-template-preimages-{}",
        Uuid::new_v4().simple()
    )));
    let recovery = scratch.join("receipt");
    plan.portable
        .as_ref()
        .unwrap()
        .write_recovery(&options, &recovery, "ordinary-scalar")
        .unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(recovery.join("manifest.json")).unwrap()).unwrap();
    for name in &changed {
        assert!(
            manifest["changed_active_config"]
                .as_array()
                .unwrap()
                .iter()
                .any(|value| value == name)
        );
    }
    let mut bad = source.clone();
    let name = format!(
        "{}.0",
        Uuid::from_u128(selected_scalar_templates::TEMPLATES[0].3)
    );
    let mut bytes = bad
        .active
        .iter()
        .find(|r| r.name == name)
        .unwrap()
        .bytes
        .clone();
    bytes.push(0);
    for record in bad
        .active
        .iter_mut()
        .chain(&mut bad.staged)
        .filter(|r| r.name == name)
    {
        record.bytes = bytes.clone();
        record.data_size = bytes.len() as u64;
    }
    assert!(plan_with_gate(&mock(bad), &options, &NeverGate).is_err());
}

#[test]
fn exact_851529_selected_module_flag_uses_ordinary_transaction() {
    use ibcmd_metadata_model::metadata_model::descriptor_patch::compile_common_module_descriptor_blob;
    use ibcmd_module_blob::patch_versions_blob_bytes;

    const MODULE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/file-infobase/tiny-source/CommonModules/ФайловаяБазаПроверка.xml"
    ));
    const IMPORT_TIME: &str = "4026-12-01T23:01:00";
    let owner = ibcmd_metadata_blob::parse_common_module_properties(MODULE.as_bytes())
        .unwrap()
        .uuid;
    let edited = MODULE.replace(
        "<ClientOrdinaryApplication>true</ClientOrdinaryApplication>",
        "<ClientOrdinaryApplication>false</ClientOrdinaryApplication>",
    );
    let stage_flag = |mut source: ConfigurationSnapshot| {
        let active = |name: &str| source.active.iter().find(|r| r.name == name).unwrap();
        let descriptor =
            compile_common_module_descriptor_blob(&active(&owner).bytes, edited.as_bytes())
                .unwrap();
        let versions = patch_versions_blob_bytes(
            &active("versions").bytes,
            std::slice::from_ref(&owner),
            true,
        )
        .unwrap();
        source.staged = vec![
            active("root").clone(),
            active("version").clone(),
            stored(&owner, descriptor.blob),
            stored("versions", versions.blob),
        ];
        for row in &mut source.staged {
            row.creation = StoredTimestamp::SqlServer(IMPORT_TIME.into());
            row.modified = row.creation.clone();
        }
        source
    };
    let source = stage_flag(ordinary_existing_85());

    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
    let staged = source.validate_for_publication().unwrap().staged.unwrap();
    assert_eq!(plan.report.new_generation, Some(staged.to_string()));
    let script = plan.script.as_deref().unwrap();
    let (_, after) = script.split_once("DELETE FROM dbo.ConfigSave;").unwrap();
    // The executor copies both timestamps for every staged row, even root and version.
    assert_eq!(after.matches(IMPORT_TIME).count(), 2 * source.staged.len());
    assert!(after.contains("portable existing module registration preimage changed"));
    assert!(!script.to_ascii_lowercase().contains("create table dbo."));
    assert!(
        plan.report
            .tables_touched
            .iter()
            .all(|table| matches!(table.as_str(), "Config" | "ConfigSave" | "Files"))
    );
    assert!(plan_with_gate(&mock_registration(source, true), &options, &NeverGate).is_err());

    // An exchange node in DBNames requires registration even without physical registration tables.
    let with_node = stage_flag(node_refresh_source(true, false));
    assert!(crate::portable::registration_work(&with_node).unwrap());
    let error = plan_with_gate(&mock(with_node), &options, &NeverGate)
        .err()
        .expect("module flag requires a registration transition");
    assert!(
        format!("{error:#}")
            .contains("existing application nodes require a shared change-registration transition")
    );
}

#[test]
fn exact_851529_existing_module_uses_complete_portable_transaction_not_generic_admission() {
    let source = ordinary_existing_module_stage_85();
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    assert!(
        options
            .platform_profile
            .require_config_apply_supported()
            .is_err()
    );
    assert!(
        options
            .platform_profile
            .require_config_apply_dynamic_supported()
            .is_err()
    );
    let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate)
        .expect("exact ordinary 1529 module stage should use the portable executor");
    let script = plan
        .script
        .as_deref()
        .expect("verified ordinary-module transaction");
    assert_eq!(
        script
            .matches("snapshot guard requires a transaction")
            .count(),
        2
    );
    assert!(script.contains("INSERT INTO dbo.Config (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) SELECT FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo FROM dbo.ConfigSave"));
    assert!(script.contains("DELETE FROM dbo.ConfigSave;"));
    assert!(script.contains("COMMIT TRANSACTION;\nEND TRY"));
    assert!(!script.contains("INSERT INTO dbo.Params ("));
    assert!(!script.contains("UPDATE dbo.SchemaStorage SET"));
    assert!(!script.contains("create table dbo._"));
    let first_write = script.find("DELETE FROM dbo.Config WHERE").unwrap();
    let registration_guard = script
        .find("portable existing module has registration relations")
        .unwrap();
    assert!(registration_guard < first_write);
    let post_registration = script
        .find("portable existing module registration preimage changed")
        .unwrap();
    assert!(
        first_write < post_registration
            && post_registration < script.find("COMMIT TRANSACTION;").unwrap()
    );
    let scratch = crate::test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
        "ibcmd-portable-existing-module-recovery-{}",
        Uuid::new_v4().simple()
    )));
    let recovery = scratch.join("receipt");
    plan.portable
        .as_ref()
        .unwrap()
        .write_recovery(&options, &recovery, "ordinary-module")
        .unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(recovery.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["kind"],
        "sqlserver_portable_existing_module_preimage"
    );
    assert!(
        manifest["changed_active_config"]
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
    );
    let preimages: serde_json::Value =
        serde_json::from_slice(&std::fs::read(recovery.join("changed-preimages.json")).unwrap())
            .unwrap();
    assert!(
        preimages["active_config"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "6d1c2a0e-1cd0-4f00-9a00-000000000001.0")
    );
    for case in ["opaque", "metadata", "unclassified"] {
        let mut bad = source.clone();
        match case {
            "opaque" => {
                let row = bad
                    .staged
                    .iter_mut()
                    .find(|row| row.name.ends_with(".0"))
                    .unwrap();
                row.bytes = vec![42];
                row.data_size = 1;
            }
            "metadata" => {
                let mut row = bad
                    .active
                    .iter()
                    .find(|row| row.name == "6d1c2a0e-1cd0-4f00-9a00-000000000001")
                    .unwrap()
                    .clone();
                row.bytes = deflate(b"{0}").unwrap();
                row.data_size = row.bytes.len() as u64;
                bad.staged.push(row);
            }
            _ => {
                bad.staged.push(stored("unclassified-stage", vec![1]));
            }
        }
        assert!(
            plan_with_gate(&mock(bad), &options, &NeverGate).is_err(),
            "unclassified {case} was admitted"
        );
    }
}

#[test]
fn first_route_refuses_staged_inventory_drift() {
    let target = SqlTarget {
        server: "synthetic".into(),
        database: Some("synthetic".into()),
        login: SqlLogin::Integrated,
        trust_server_certificate: false,
    };
    let sql = SqlExec::with_client(
        target,
        Box::new(Mock {
            source: stage(),
            stage_drift: true,
            fail_seed_receipt: false,
            registration_pending: false,
        }),
    );
    let options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_3_27_2214,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    let error = plan_with_gate(&sql, &options, &NeverGate)
        .err()
        .expect("drift must refuse");
    assert!(
        error.to_string().contains("stage changed since inventory"),
        "{error:#}"
    );
}

#[test]
fn combined_first_route_requires_original_stage_not_merely_generation() {
    use crate::snapshot::StageIdentity;
    for (modern, profile) in [
        (false, MssqlNativePlatformProfile::Platform8_3_27_2214),
        (true, MssqlNativePlatformProfile::Platform8_5_1_1529),
    ] {
        let source = stage_profile(modern);
        let mut options = ConfigApplyOptions::new(
            "synthetic",
            profile,
            |_, _| bail!("unused adoption reader"),
            &UnusedActivation,
        );
        options.dry_run = true;
        options.expected_stage = Some(StageIdentity::from_stored(&source.staged).unwrap());
        assert!(
            plan_with_gate(&mock(source.clone()), &options, &NeverGate)
                .unwrap()
                .script
                .is_some()
        );
        for fault in ["cleared", "replaced", "active"] {
            let mut drifted = source.clone();
            match fault {
                "cleared" => drifted.staged.clear(),
                "replaced" => drifted.staged[0].attributes ^= 1,
                "active" => drifted.active = source.staged.clone(),
                _ => unreachable!(),
            }
            let error = plan_with_gate(&mock(drifted), &options, &NeverGate)
                .err()
                .expect("expected stage mismatch");
            assert!(
                error.to_string().contains("created stage")
                    || error.to_string().contains("empty active configuration"),
                "{error:#}"
            );
        }
    }
}

fn ordinary_service_refresh_85() -> ConfigurationSnapshot {
    service_refresh(ordinary_existing_module_stage_85())
}

fn service_refresh(mut source: ConfigurationSnapshot) -> ConfigurationSnapshot {
    source.staged = source
        .active
        .iter()
        .filter(|row| matches!(row.name.as_str(), "root" | "version" | "versions"))
        .cloned()
        .collect();
    let versions = source
        .staged
        .iter_mut()
        .find(|r| r.name == "versions")
        .unwrap();
    versions.bytes = ibcmd_module_blob::patch_versions_blob_bytes(&versions.bytes, &[], true)
        .unwrap()
        .blob;
    versions.data_size = versions.bytes.len() as u64;
    source
}

#[test]
fn ordinary_service_refresh_uses_guarded_sql_without_ddl() {
    let source = ordinary_service_refresh_85();
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let plan = plan_with_gate(&mock(source), &options, &NeverGate).unwrap();
    let script = plan.script.as_deref().unwrap();
    assert!(plan.report.new_generation.is_some());
    assert!(script.contains("DELETE FROM dbo.ConfigSave;"));
    assert!(script.contains("COMMIT TRANSACTION;"));
    assert!(script.contains("portable existing module registration preimage changed"));
    assert!(!script.contains("INSERT INTO dbo.Params ("));
    assert!(!script.contains("UPDATE dbo.SchemaStorage SET"));
    assert!(!script.to_ascii_lowercase().contains("create table dbo."));
}

#[test]
fn ordinary_service_refresh_rejects_unaccounted_changes() {
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    for fault in [
        "missing",
        "extra",
        "flags",
        "version-flags",
        "object-id",
        "stale",
        "reuse",
    ] {
        let mut source = ordinary_service_refresh_85();
        match fault {
            "missing" => source.staged.retain(|r| r.name != "root"),
            "extra" => source.staged.push(
                source
                    .active
                    .iter()
                    .find(|r| r.name.ends_with(".0"))
                    .unwrap()
                    .clone(),
            ),
            "flags" => {
                source
                    .staged
                    .iter_mut()
                    .find(|r| r.name == "root")
                    .unwrap()
                    .attributes ^= 1
            }
            "version-flags" => {
                source
                    .staged
                    .iter_mut()
                    .find(|r| r.name == "versions")
                    .unwrap()
                    .attributes ^= 1
            }
            "object-id" | "stale" | "reuse" => {
                let active = &source
                    .active
                    .iter()
                    .find(|r| r.name == "versions")
                    .unwrap()
                    .bytes;
                let staged = source
                    .staged
                    .iter_mut()
                    .find(|r| r.name == "versions")
                    .unwrap();
                staged.bytes = if fault == "reuse" {
                    active.clone()
                } else {
                    let names = if fault == "object-id" {
                        vec![
                            source
                                .active
                                .iter()
                                .find(|r| r.name.ends_with(".0"))
                                .unwrap()
                                .name
                                .clone(),
                        ]
                    } else {
                        vec!["version".to_owned()]
                    };
                    ibcmd_module_blob::patch_versions_blob_bytes(
                        active,
                        &names,
                        fault == "object-id",
                    )
                    .unwrap()
                    .blob
                };
                staged.data_size = staged.bytes.len() as u64;
            }
            _ => unreachable!(),
        }
        assert!(
            plan_with_gate(&mock(source), &options, &NeverGate).is_err(),
            "{fault}"
        );
    }
}

#[test]
fn ordinary_service_refresh_recognizes_only_the_cf_placeholder_pair() {
    use ibcmd_restructure::configuration_service::{
        convert_cf_versions_for_database, parse_versions_plain,
    };
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    for fault in ["one-nil", "nil-map", "cf"] {
        let mut source = ordinary_service_refresh_85();
        let names = source
            .active
            .iter()
            .map(|r| r.name.clone())
            .collect::<BTreeSet<_>>();
        let regular = names
            .iter()
            .filter(|name| !matches!(name.as_str(), "root" | "version" | "versions"))
            .collect::<Vec<_>>();
        let mut archive = format!("{{1,{},\"\",{}", regular.len() + 1, Uuid::new_v4());
        for name in regular {
            archive.push_str(&format!(",\"{name}\",{}", Uuid::new_v4()));
        }
        archive.push('}');
        let converted = convert_cf_versions_for_database(
            archive.as_bytes(),
            &names,
            &Uuid::new_v4().to_string(),
        )
        .unwrap();
        let map = parse_versions_plain(&converted).unwrap();
        assert_eq!(map.entries["root"], Uuid::nil().to_string());
        assert_eq!(map.entries["version"], Uuid::nil().to_string());
        let active = source
            .active
            .iter_mut()
            .find(|r| r.name == "versions")
            .unwrap();
        let mut text = String::from_utf8(converted).unwrap();
        if fault == "nil-map" {
            text = text.replace(&map.entries["versions"], &Uuid::nil().to_string());
        } else if fault == "one-nil" {
            text = text.replacen(&Uuid::nil().to_string(), &Uuid::new_v4().to_string(), 1);
        }
        active.bytes = deflate(text.as_bytes()).unwrap();
        active.data_size = active.bytes.len() as u64;
        let next = source
            .staged
            .iter_mut()
            .find(|r| r.name == "versions")
            .unwrap();
        next.bytes = ibcmd_module_blob::patch_versions_blob_bytes(&active.bytes, &[], true)
            .unwrap()
            .blob;
        next.data_size = next.bytes.len() as u64;
        let result = plan_with_gate(&mock(source), &options, &NeverGate);
        if fault == "cf" {
            let plan = result.unwrap();
            assert!(plan.report.new_generation.is_some());
            assert!(plan.script.unwrap().contains("DELETE FROM dbo.ConfigSave;"));
        } else {
            assert!(result.is_err(), "{fault}");
        }
    }
}

#[test]
fn sql_2342_refresh_accepts_only_the_service_inventory() {
    use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_3_27_2342,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let ordinary = crate::portable::plan_first(
        &stage_profile(false),
        &BootstrapOptions {
            profile: BootstrapProfile::Platform83,
            ..Default::default()
        },
        &StoredTimestamp::SqlServer(CLOCK.into()),
    )
    .unwrap()
    .output()
    .clone();
    let source = service_refresh(ordinary);
    let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
    let script = plan.script.as_deref().unwrap();
    assert!(plan.report.new_generation.is_some());
    assert!(script.contains("DELETE FROM dbo.ConfigSave;"));
    assert!(script.contains("COMMIT TRANSACTION;"));
    assert!(!script.to_ascii_lowercase().contains("create table dbo."));
    assert!(!script.contains("UPDATE dbo.SchemaStorage SET"));
    assert!(!script.contains("INSERT INTO dbo.Params ("));
    let mut extra = source.clone();
    let descriptor = extra
        .active
        .iter()
        .find(|r| Uuid::parse_str(&r.name).is_ok())
        .unwrap()
        .clone();
    extra.staged.push(descriptor);
    assert!(plan_with_gate(&mock(extra), &options, &NeverGate).is_err());
    let mut invalid = source;
    invalid
        .staged
        .iter_mut()
        .find(|r| r.name == "version")
        .unwrap()
        .attributes = 1;
    assert!(plan_with_gate(&mock(invalid), &options, &NeverGate).is_err());
}

#[test]
fn sql_2342_distributed_refresh_checks_both_registration_tables_before_and_after_writing() {
    check_node_refresh(MssqlNativePlatformProfile::Platform8_3_27_2342, false, true);
}

#[test]
fn sql_1529_distributed_refresh_checks_both_registration_tables_before_and_after_writing() {
    check_node_refresh(MssqlNativePlatformProfile::Platform8_5_1_1529, true, true);
}

#[test]
fn sql_1529_ordinary_node_refresh_proves_both_registration_relations_absent() {
    check_node_refresh(MssqlNativePlatformProfile::Platform8_5_1_1529, true, false);
}

#[test]
fn sql_2342_ordinary_node_refresh_proves_both_registration_relations_absent() {
    check_node_refresh(
        MssqlNativePlatformProfile::Platform8_3_27_2342,
        false,
        false,
    );
}

fn node_refresh_source(modern: bool, distributed: bool) -> ConfigurationSnapshot {
    use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
    let plan_name = if distributed {
        "CovDistributedInfoBase_true"
    } else {
        "CovTemplate"
    };
    let stage = stage_profile_with_objects(modern, false, false, None, false, Some(plan_name));
    let publication = crate::portable::plan_first_mssql_exchange(
        &stage,
        &BootstrapOptions {
            profile: if modern {
                BootstrapProfile::Platform85
            } else {
                BootstrapProfile::Platform83
            },
            ..Default::default()
        },
        &StoredTimestamp::SqlServer(CLOCK.into()),
        ibcmd_restructure::initial::InitialDateTime::new([2026, 12, 3, 14, 30, 0]).unwrap(),
        modern,
    )
    .unwrap();
    service_refresh(publication.output().clone())
}

#[test]
fn sql_1529_node_refresh_rejects_a_missing_or_foreign_registration_identity() {
    use ibcmd_restructure::{names::DbNames, service_cache::DB_NAMES};
    use ibcmd_restructure_engine::restructure::bootstrap::DISTRIBUTED_REGISTER_KIND;
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_5_1_1529,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    for damage in [
        "missing-register",
        "orphan-register",
        "missing-node",
        "foreign-node",
    ] {
        let mut source = node_refresh_source(true, damage != "orphan-register");
        let row = source
            .params
            .iter_mut()
            .find(|r| r.name.eq_ignore_ascii_case(DB_NAMES))
            .unwrap();
        let mut names = DbNames::parse_row(&row.bytes).unwrap();
        match damage {
            "missing-register" => names
                .entries
                .retain(|entry| entry.kind != DISTRIBUTED_REGISTER_KIND),
            "orphan-register" => {
                let n = names.max + 1;
                names
                    .append(&uuid::Uuid::nil().to_string(), DISTRIBUTED_REGISTER_KIND, n)
                    .unwrap();
            }
            "missing-node" => names.entries.retain(|entry| entry.kind != "Node"),
            "foreign-node" => {
                names
                    .entries
                    .iter_mut()
                    .find(|entry| entry.kind == "Node")
                    .unwrap()
                    .uuid = uuid::Uuid::new_v4().to_string();
            }
            _ => unreachable!(),
        }
        row.bytes = names.to_row().unwrap();
        row.data_size = row.bytes.len() as u64;
        let failure = plan_with_gate(&mock(source), &options, &NeverGate)
            .err()
            .expect(damage);
        assert!(
            format!("{failure:#}").contains("exchange plan registration"),
            "{damage}: {failure:#}"
        );
    }
}

fn check_node_refresh(platform: MssqlNativePlatformProfile, modern: bool, distributed: bool) {
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        platform,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let source = node_refresh_source(modern, distributed);
    assert!(crate::portable::registration_work(&source).unwrap());
    let plan = plan_with_gate(&mock(source.clone()), &options, &NeverGate).unwrap();
    let sql = plan.script.as_deref().unwrap();
    let start = sql.find("DELETE FROM dbo.Config WHERE").unwrap();
    let end = sql.find("DELETE FROM dbo.ConfigSave;").unwrap();
    for table in ["_ConfigChngR", "_ConfigChngR_ExtProps"] {
        let held = if distributed {
            format!("FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK)")
        } else {
            assert!(!sql.contains(&format!("FROM dbo.{table} WITH")));
            format!("OBJECT_ID(N'dbo.{table}') IS NULL")
        };
        assert!(sql[..start].contains(&held));
        assert!(sql[end..].contains(&held));
        for op in ["DELETE FROM", "UPDATE", "INSERT INTO"] {
            assert!(!sql.contains(&format!("{op} dbo.{table}")));
        }
    }
    let pending = plan_with_gate(
        &mock_registration(source.clone(), true),
        &options,
        &NeverGate,
    )
    .err()
    .expect("pending changes must prevent planning");
    assert!(format!("{pending:#}").contains("unclassified registration relations"));
    let mut edited = source;
    edited
        .staged
        .iter_mut()
        .find(|r| r.name == "root")
        .unwrap()
        .attributes = 1;
    assert!(plan_with_gate(&mock(edited), &options, &NeverGate).is_err());
}

#[test]
fn first_route_checks_new_tables_together_after_taking_each_lock() {
    let sql = mock(repair_stage(false));
    let mut options = ConfigApplyOptions::new(
        "synthetic",
        MssqlNativePlatformProfile::Platform8_3_27_2214,
        |_, _| bail!("unused adoption reader"),
        &UnusedActivation,
    );
    options.dry_run = true;
    let plan = plan_with_gate(&sql, &options, &NeverGate).unwrap();
    let script = plan.script.unwrap();
    let locks = "WITH(TABLOCKX,HOLDLOCK) OPTION (EXPAND VIEWS)";
    assert!(script.matches(locks).count() >= 2);
    let post = &script[script.rfind(locks).unwrap()..];
    assert_eq!(post.matches("GROUP BY c.object_id").count(), 1);
    assert_eq!(post.matches("GROUP BY i.object_id, i.index_id").count(), 1);
    assert!(post.contains("ORDER BY c.column_id"));
    assert!(post.contains("ORDER BY ic.key_ordinal"));
    assert!(post.contains("i.is_primary_key"));
    assert!(post.contains("i.is_unique"));
    assert!(post.contains("i.type IN (1, 2)"));
    let commit = post.find("COMMIT TRANSACTION").unwrap();
    assert!(post[..commit].contains("THROW 57504"));
    assert!(post[..commit].contains("FROM @new_expected_keys EXCEPT"));
    assert!(post[..commit].contains("FROM @new_actual_keys EXCEPT"));
}
