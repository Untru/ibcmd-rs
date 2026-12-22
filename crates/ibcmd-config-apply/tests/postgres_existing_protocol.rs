//! Synthetic loopback proof of the existing module executor's complete
//! transaction and selected writes. No real database or native process.

use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use ibcmd_config_apply::{
    portable::plan_first,
    postgres_apply::{Options, apply},
    restructure::bootstrap::{BootstrapOptions, BootstrapProfile},
    snapshot::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp},
};
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure::{names::deflate, service_cache::MOBILE_VERSIONS};
use ibcmd_restructure_engine::restructure::storage;
use ibcmd_sql::sql::postgres::{PgClient, PgTarget};
use serde_json::{Value, json};
use uuid::Uuid;

#[path = "../../../tests/support/accumulation_register_source.rs"]
mod accumulation_register_source;
#[path = "../../../tests/common/initial_constants.rs"]
mod initial_constants;
#[path = "../../../tests/common/initial_enums.rs"]
mod initial_enums;
#[path = "postgres_existing_protocol/seeded.rs"]
mod seeded;
#[path = "../../../tests/common/selected_scalar_templates.rs"]
mod selected_scalar_templates;
#[path = "../src/test_scratch.rs"]
mod test_scratch;

const CLOCK: &str = "4026-01-01T00:00:00.000000 AD";
const PUBLISH_CLOCK: &str = "4026-01-02T00:00:00.000000 AD";
const RELATIONS: [&str; 15] = [
    "config",
    "configsave",
    "params",
    "files",
    "dbschema",
    "schemastorage",
    "configcas",
    "configcassave",
    "_extensionsinfo",
    "_extensionsinfongs",
    "_extensionsrestruct",
    "_extensionsrestructngs",
    "_configchngr",
    "_configchngr_extprops",
    "_MiXeDControl",
];

fn row(name: &str, bytes: Vec<u8>) -> StoredRow {
    StoredRow {
        name: name.into(),
        part: 0,
        creation: StoredTimestamp::PostgreSql(CLOCK.into()),
        modified: StoredTimestamp::PostgreSql(CLOCK.into()),
        attributes: 9,
        data_size: bytes.len() as u64,
        bytes,
    }
}

fn first_source(profile: BootstrapProfile, enums: bool) -> (ConfigurationSnapshot, String) {
    first_source_with_cohort(profile, enums, false, None)
}

fn first_source_with_cohort(
    profile: BootstrapProfile,
    enums: bool,
    constants: bool,
    accumulation: Option<accumulation_register_source::Case>,
) -> (ConfigurationSnapshot, String) {
    first_source_with_objects(profile, enums, constants, accumulation, None)
}

#[derive(Clone, Copy)]
enum TemplateSet {
    Scalar,
    Spreadsheet,
}

fn first_source_with_objects(
    profile: BootstrapProfile,
    enums: bool,
    constants: bool,
    accumulation: Option<accumulation_register_source::Case>,
    templates: Option<TemplateSet>,
) -> (ConfigurationSnapshot, String) {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let modern = profile == BootstrapProfile::Platform85;
    let source = fixtures.join(if modern {
        "tiny-source"
    } else {
        "empty-xml-8.3.27"
    });
    let module = fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка");
    let mut config = std::fs::read_to_string(source.join("Configuration.xml")).unwrap();
    let mut descriptor = std::fs::read_to_string(module.with_extension("xml")).unwrap();
    if !modern {
        config = config.replace(
            "</ChildObjects>",
            "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
        );
        descriptor = descriptor
            .replace("version=\"2.21\"", "version=\"2.20\"")
            .replace(
                " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                "",
            );
    }
    let mut files = vec![
        (
            source.join("Configuration.xml"),
            Arc::new(config.as_bytes().to_vec()),
        ),
        (
            source.join("CommonModules/ФайловаяБазаПроверка.xml"),
            Arc::new(descriptor.into_bytes()),
        ),
    ];
    for item in std::fs::read_dir(source.join("Languages")).unwrap() {
        let path = item.unwrap().path();
        files.push((path.clone(), Arc::new(std::fs::read(path).unwrap())));
    }
    if enums {
        let mut bytes = config.into_bytes();
        initial_enums::append(&fixtures, &source, modern, &mut bytes, &mut files);
        config = String::from_utf8(bytes).unwrap();
    }
    if constants {
        let mut bytes = config.into_bytes();
        initial_constants::append(&fixtures, &source, modern, false, &mut bytes, &mut files);
        config = String::from_utf8(bytes).unwrap();
    }
    if let Some(case) = accumulation {
        let mut bytes = config.into_bytes();
        accumulation_register_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            modern,
            &mut bytes,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(bytes.clone());
        config = String::from_utf8(bytes).unwrap();
    }
    if matches!(templates, Some(TemplateSet::Scalar)) {
        let mut bytes = config.into_bytes();
        selected_scalar_templates::append(&fixtures, &source, modern, &mut bytes, &mut files);
        config = String::from_utf8(bytes).unwrap();
    }
    if matches!(templates, Some(TemplateSet::Spreadsheet)) {
        let build = if modern { "8.5.1.1150" } else { "8.3.27.2214" };
        let path = "CommonTemplates/CovMxlFontValue00.xml";
        let bytes = std::fs::read(
            fixtures
                .join("../1c-fixtures/coverage")
                .join(build)
                .join("corpus-mxl-font-merge-values/native")
                .join(path),
        )
        .unwrap();
        config = config.replace(
            "</ChildObjects>",
            "<CommonTemplate>CovMxlFontValue00</CommonTemplate></ChildObjects>",
        );
        files[0].1 = Arc::new(config.as_bytes().to_vec());
        files.push((source.join(path), Arc::new(bytes)));
    }
    let context =
        DescriptorContext::with_files(&source, if modern { "2.21" } else { "2.20" }, &files)
            .unwrap();
    let facts = root::configuration_facts(config.as_bytes()).unwrap();
    let mut staged = vec![
        row("root", deflate(&root::root_row(&facts)).unwrap()),
        row(
            "version",
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ];
    let mut module_name = String::new();
    for entry in context.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        staged.push(row(
            &entry.uuid,
            deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap()).unwrap(),
        ));
        if entry.kind == "CommonTemplate" && matches!(templates, Some(TemplateSet::Spreadsheet)) {
            staged.push(row(
                &format!("{}.0", entry.uuid),
                sheet_payload(profile, "CovMxlFontValue00"),
            ));
        }
        if entry.kind == "CommonModule" {
            module_name = format!("{}.0", entry.uuid);
            let text = std::fs::read(module.join("Ext/Module.bsl")).unwrap();
            staged.push(row(
                &module_name,
                ibcmd_module_blob::pack_module_blob_bytes_base_free(&text, None)
                    .unwrap()
                    .blob,
            ));
        }
    }
    if matches!(templates, Some(TemplateSet::Scalar)) {
        for (i, (_, _, extension, identity)) in
            selected_scalar_templates::TEMPLATES.iter().enumerate()
        {
            staged.push(row(
                &format!("{}.0", Uuid::from_u128(*identity)),
                scalar_body(extension, selected_scalar_templates::INITIAL[i]),
            ));
        }
    }
    assert!(!module_name.is_empty());
    let names = staged.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    staged.push(row(
        "versions",
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    ));
    let schema = storage::EMPTY_GENERATION.to_vec();
    let blank = ConfigurationSnapshot {
        active: vec![],
        staged,
        params: vec![
            row("DBNames", deflate(b"{52,{0}}").unwrap()),
            row("unrelated-param", vec![17, 42]),
        ],
        files: vec![row("unrelated-file", vec![18, 43])],
        published_schema: schema.clone(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: storage::STATUS_IDLE,
            current_schema: schema.clone(),
            new_generation_created: schema.clone(),
            new_generation_dropped: schema,
        }],
    };
    (blank, module_name)
}

fn scalar_body(extension: &str, bytes: &[u8]) -> Vec<u8> {
    use ibcmd_compiler_families::compiler::families::template_payload;
    if extension == "txt" {
        template_payload::encode_text_source(bytes).unwrap()
    } else {
        template_payload::encode_binary_source(bytes).unwrap()
    }
}

fn scalar_fixture(profile: BootstrapProfile) -> ConfigurationSnapshot {
    let (blank, _) =
        first_source_with_objects(profile, false, false, None, Some(TemplateSet::Scalar));
    let mut source = plan_first(
        &blank,
        &BootstrapOptions {
            profile,
            ..Default::default()
        },
        &StoredTimestamp::PostgreSql(CLOCK.into()),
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
    let mut stage = vec![active("root"), active("version")];
    let mut changed = Vec::new();
    for (i, (_, _, extension, identity)) in selected_scalar_templates::TEMPLATES.iter().enumerate()
    {
        let owner = Uuid::from_u128(*identity).to_string();
        let body = format!("{owner}.0");
        stage.push(active(&owner));
        stage.push(row(
            &body,
            scalar_body(extension, selected_scalar_templates::CHANGED[i]),
        ));
        changed.extend([owner, body]);
    }
    stage.push(row(
        "versions",
        ibcmd_module_blob::patch_versions_blob_bytes(&active("versions").bytes, &changed, true)
            .unwrap()
            .blob,
    ));
    source.staged = stage;
    source.validate().unwrap();
    source
}

fn fixture(profile: BootstrapProfile) -> ConfigurationSnapshot {
    let (blank, module_name) = first_source(profile, false);
    module_stage(profile, blank, module_name)
}

fn module_stage(
    profile: BootstrapProfile,
    blank: ConfigurationSnapshot,
    module_name: String,
) -> ConfigurationSnapshot {
    let clock = StoredTimestamp::PostgreSql(CLOCK.into());
    let plan = plan_first(
        &blank,
        &BootstrapOptions {
            profile,
            ..Default::default()
        },
        &clock,
    )
    .unwrap();
    let mut source = plan.output().clone();
    let module = source
        .active
        .iter()
        .find(|r| r.name == module_name)
        .unwrap();
    let text =
        String::from_utf8(ibcmd_module_blob::unpack_module_blob_text(&module.bytes).unwrap())
            .unwrap();
    let changed = text.replace("Возврат 42;", "Возврат 43;");
    assert_ne!(text, changed);
    let mut edit = row(
        &module_name,
        ibcmd_module_blob::pack_module_blob_bytes(changed.as_bytes(), Some(&module.bytes), None)
            .unwrap()
            .blob,
    );
    edit.modified = StoredTimestamp::PostgreSql(PUBLISH_CLOCK.into());
    edit.attributes = 19;
    let versions = source.active.iter().find(|r| r.name == "versions").unwrap();
    let version = row(
        "versions",
        ibcmd_module_blob::patch_versions_blob_bytes(&versions.bytes, &[module_name], false)
            .unwrap()
            .blob,
    );
    source.staged = vec![edit, version];
    source.validate().unwrap();
    source
}

fn frame(socket: &mut TcpStream, tag: u8, body: &[u8]) {
    socket.write_all(&[tag]).unwrap();
    socket
        .write_all(&(4 + body.len() as u32).to_be_bytes())
        .unwrap();
    socket.write_all(body).unwrap();
}

fn body(socket: &mut TcpStream) -> Vec<u8> {
    let mut len = [0; 4];
    socket.read_exact(&mut len).unwrap();
    let mut bytes = vec![0; u32::from_be_bytes(len) as usize - 4];
    socket.read_exact(&mut bytes).unwrap();
    bytes
}

fn receive(socket: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut tag = [0];
    match socket.read_exact(&mut tag) {
        Ok(()) => Some((tag[0], body(socket))),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
            ) =>
        {
            None
        }
        Err(error) => panic!("synthetic session: {error}"),
    }
}

fn cstring(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.split(|byte| *byte == 0).next().unwrap()).unwrap()
}

fn bind_params(bytes: &[u8]) -> Vec<Vec<u8>> {
    assert_eq!(&bytes[..6], &[0, 0, 0, 1, 0, 1]);
    let count = u16::from_be_bytes(bytes[6..8].try_into().unwrap());
    let mut offset = 8;
    let mut params = Vec::new();
    for _ in 0..count {
        let size = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;
        params.push(bytes[offset..offset + size].to_vec());
        offset += size;
    }
    assert_eq!(&bytes[offset..], &[0, 0]);
    params
}

fn send_rows(socket: &mut TcpStream, oids: &[u32], rows: Vec<Vec<String>>) {
    let mut description = (oids.len() as u16).to_be_bytes().to_vec();
    for oid in oids {
        description.extend_from_slice(b"column\0");
        description.extend_from_slice(&0u32.to_be_bytes());
        description.extend_from_slice(&0u16.to_be_bytes());
        description.extend_from_slice(&oid.to_be_bytes());
        description.extend_from_slice(&(-1i16).to_be_bytes());
        description.extend_from_slice(&(-1i32).to_be_bytes());
        description.extend_from_slice(&0u16.to_be_bytes());
    }
    frame(socket, b'T', &description);
    for row in &rows {
        let mut bytes = (row.len() as u16).to_be_bytes().to_vec();
        for field in row {
            bytes.extend_from_slice(&(field.len() as u32).to_be_bytes());
            bytes.extend_from_slice(field.as_bytes());
        }
        frame(socket, b'D', &bytes);
    }
    frame(socket, b'C', format!("SELECT {}\0", rows.len()).as_bytes());
}

fn bytea(data: &[u8]) -> String {
    format!(
        "\\x{}",
        data.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

fn timestamp(value: &StoredTimestamp) -> &str {
    let StoredTimestamp::PostgreSql(text) = value else {
        panic!("only synthetic PostgreSQL timestamps")
    };
    text
}

fn row_values(row: &StoredRow) -> Vec<String> {
    vec![
        row.name.clone(),
        row.part.to_string(),
        timestamp(&row.creation).into(),
        timestamp(&row.modified).into(),
        i32::from_le_bytes(row.attributes.to_le_bytes()).to_string(),
        row.data_size.to_string(),
        bytea(&row.bytes),
        row.bytes.len().to_string(),
    ]
}

fn definition(table: &str) -> Value {
    let (columns, key) = match table {
        "config" | "configsave" | "params" | "files" => (
            vec![
                ("filename", "mvarchar(128)"),
                ("creation", "timestamp without time zone"),
                ("modified", "timestamp without time zone"),
                ("attributes", "integer"),
                ("datasize", "bigint"),
                ("binarydata", "bytea"),
                ("partno", "integer"),
            ],
            vec!["filename", "partno"],
        ),
        "dbschema" => (vec![("serializeddata", "bytea")], vec![]),
        "schemastorage" => (
            vec![
                ("schemaid", "integer"),
                ("status", "integer"),
                ("currentschema", "bytea"),
                ("newgencreated", "bytea"),
                ("newgendropped", "bytea"),
            ],
            vec!["schemaid"],
        ),
        _ => (vec![("id", "integer")], vec!["id"]),
    };
    let columns: Vec<_> = columns.into_iter().map(|(name, ty)| json!({"name":name,"ty":ty,"not_null":true,"default":null,"storage":"p","plain_storage":true,"identity":"","generated":""})).collect();
    let (indexes, constraints) = if key.is_empty() {
        (vec![], vec![])
    } else {
        (
            vec![
                json!({"name":format!("{table}_pkey"),"unique":true,"primary":true,"clustered":false,"valid":true,"predicate":false,"expression":false,"columns":key,"definition":"synthetic pk"}),
            ],
            vec![
                json!({"name":format!("{table}_pkey"),"definition":"synthetic pk","primary":true,"not_null":false,"validated":true}),
            ],
        )
    };
    json!({"columns":columns,"indexes":indexes,"triggers":0,"rules":0,"foreign_keys":0,"row_security":false,"permanent":true,"constraints":constraints,"extra":{"synthetic":table}})
}

fn table_name(sql: &str) -> &str {
    sql.split_once("\"public\".\"")
        .or_else(|| sql.split_once("public.\""))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

fn row_set<'a>(snapshot: &'a mut ConfigurationSnapshot, table: &str) -> &'a mut Vec<StoredRow> {
    match table {
        "config" => &mut snapshot.active,
        "configsave" => &mut snapshot.staged,
        "params" => &mut snapshot.params,
        "files" => &mut snapshot.files,
        _ => panic!("unexpected write {table}"),
    }
}

fn csv_row(bytes: &[u8]) -> StoredRow {
    // The compact synthetic fixture uses ASCII physical names/timestamps;
    // decode exactly the seven emitted COPY fields, including bytes/header.
    let text = std::str::from_utf8(bytes).unwrap().trim_end();
    let parts: Vec<_> = text.split(',').collect();
    let [name, creation, modified, attributes, size, data, part] = parts.as_slice() else {
        panic!("unexpected COPY row")
    };
    let quoted = |value: &str| {
        value
            .strip_prefix('"')
            .unwrap()
            .strip_suffix('"')
            .unwrap()
            .to_owned()
    };
    let hex = data.strip_prefix("\\x").unwrap().as_bytes();
    let bytes = hex
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(bytes.len(), size.parse::<usize>().unwrap());
    StoredRow {
        name: quoted(name),
        part: part.parse().unwrap(),
        creation: StoredTimestamp::PostgreSql(quoted(creation)),
        modified: StoredTimestamp::PostgreSql(quoted(modified)),
        attributes: u32::from_le_bytes(attributes.parse::<i32>().unwrap().to_le_bytes()),
        data_size: size.parse().unwrap(),
        bytes,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scenario {
    Success,
    NativePrefix,
    NativeBadCount,
    NativeUnboundTail,
    NativeCompatibilityMismatch,
    NativeRootMismatch,
    NativeDynamicAlias,
    Rehearsal,
    Registration,
    BadDelete,
    BadCopy,
    RetainedDrift,
    CommitRolledBack,
    DisconnectBeforeCommit,
    DisconnectAfterCommit,
}

impl Scenario {
    fn successful(self) -> bool {
        matches!(self, Self::Success | Self::NativePrefix)
    }

    fn native(self) -> bool {
        matches!(
            self,
            Self::NativePrefix
                | Self::NativeBadCount
                | Self::NativeUnboundTail
                | Self::NativeCompatibilityMismatch
                | Self::NativeRootMismatch
                | Self::NativeDynamicAlias
        )
    }
}

fn native_prefix(rows: &mut [StoredRow], deficit: usize, scenario: Scenario) {
    let row = rows.iter_mut().find(|row| row.name == "versions").unwrap();
    let plain = ibcmd_restructure::configuration_service::inflate_complete_row(&row.bytes).unwrap();
    let mut map = ibcmd_restructure::configuration_service::parse_versions_plain(&plain).unwrap();
    map.entries
        .retain(|name, _| !matches!(name.as_str(), "root" | "version" | "versions"));
    let count = if scenario == Scenario::NativeBadCount {
        map.entries.len() + 2
    } else {
        map.entries.len() + 1 - deficit
    };
    if scenario == Scenario::NativeUnboundTail {
        assert!(
            map.entries
                .insert(
                    "00000000-0000-4000-8000-000000000099".into(),
                    "00000000-0000-4000-8000-000000000098".into()
                )
                .is_none()
        );
    }
    let mut text = format!("\u{feff}{{1,{count},\"\",{}", map.generation);
    for (name, generation) in map.entries {
        text.push_str(&format!(",\"{name}\",{generation}"));
    }
    text.push('}');
    row.bytes = deflate(text.as_bytes()).unwrap();
    row.data_size = row.bytes.len() as u64;
}

fn serve(
    mut socket: TcpStream,
    durable: &mut ConfigurationSnapshot,
    scenario: Scenario,
) -> Vec<String> {
    socket
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    socket.set_nodelay(true).unwrap();
    body(&mut socket);
    frame(&mut socket, b'R', &[0; 4]);
    frame(&mut socket, b'Z', b"I");
    let mut working = durable.clone();
    let mut state = b'I';
    let mut log = Vec::new();
    let mut writes = false;
    while let Some((kind, message)) = receive(&mut socket) {
        if kind == b'X' {
            break;
        }
        let sql = cstring(if kind == b'P' {
            &message[1..]
        } else {
            &message
        });
        log.push(sql.to_owned());
        if kind == b'Q' {
            let tag = if sql.starts_with("BEGIN") {
                assert_eq!(state, b'I');
                working = durable.clone();
                state = b'T';
                "BEGIN".to_owned()
            } else if sql.starts_with("LOCK TABLE") {
                assert_eq!(state, b'T');
                for table in RELATIONS {
                    assert!(
                        sql.contains(&format!("ONLY public.\"{table}\"")),
                        "missing lock {table}"
                    );
                }
                "LOCK TABLE".to_owned()
            } else if sql.starts_with("SET LOCAL") {
                "SET".to_owned()
            } else if sql.starts_with("COPY ") {
                assert_eq!(state, b'T');
                let table = table_name(sql);
                assert!(matches!(table, "config" | "files"));
                writes = true;
                frame(&mut socket, b'G', &[0, 0, 0]);
                let mut count = 0;
                while let Some((tag, bytes)) = receive(&mut socket) {
                    if tag == b'c' {
                        break;
                    }
                    assert_eq!(tag, b'd');
                    let new = csv_row(&bytes);
                    let rows = row_set(&mut working, table);
                    assert!(
                        !rows
                            .iter()
                            .any(|row| row.name == new.name && row.part == new.part)
                    );
                    rows.push(new);
                    count += 1;
                }
                format!(
                    "COPY {}",
                    if scenario == Scenario::BadCopy {
                        count + 1
                    } else {
                        count
                    }
                )
            } else if sql == "COMMIT" {
                assert_eq!(state, b'T');
                if scenario == Scenario::DisconnectBeforeCommit {
                    return log;
                }
                state = b'I';
                if scenario == Scenario::CommitRolledBack {
                    "ROLLBACK".to_owned()
                } else {
                    *durable = working.clone();
                    if scenario == Scenario::DisconnectAfterCommit {
                        return log;
                    }
                    "COMMIT".to_owned()
                }
            } else if sql == "ROLLBACK" {
                assert_eq!(state, b'T');
                state = b'I';
                "ROLLBACK".to_owned()
            } else {
                panic!("unexpected synthetic command {sql}")
            };
            frame(&mut socket, b'C', format!("{tag}\0").as_bytes());
            frame(&mut socket, b'Z', &[state]);
            continue;
        }
        assert_eq!(kind, b'P');
        let (tag, bind) = receive(&mut socket).unwrap();
        assert_eq!(tag, b'B');
        let params = bind_params(&bind);
        for expected in b"DEH" {
            assert_eq!(receive(&mut socket).unwrap().0, *expected);
        }
        let one = |value: String| vec![vec![value]];
        if sql.starts_with("DELETE FROM") {
            assert_eq!(state, b'T');
            writes = true;
            let table = table_name(sql);
            assert!(matches!(table, "config" | "configsave" | "files"));
            let rows = row_set(&mut working, table);
            let before = rows.len();
            if params.is_empty() {
                assert_eq!(table, "configsave");
                rows.clear();
            } else {
                let name = std::str::from_utf8(&params[0]).unwrap();
                let part =
                    u32::try_from(i32::from_be_bytes(params[1].as_slice().try_into().unwrap()))
                        .unwrap();
                rows.retain(|row| row.name != name || row.part != part);
            }
            let count = before - rows.len();
            frame(
                &mut socket,
                b'C',
                format!(
                    "DELETE {}\0",
                    if scenario == Scenario::BadDelete {
                        count + 1
                    } else {
                        count
                    }
                )
                .as_bytes(),
            );
        } else {
            let (oids, rows): (&[u32], Vec<Vec<String>>) = if sql
                .contains("current_setting('max_identifier_length')")
            {
                (&[25], one("63".into()))
            } else if sql.contains("c.oid::pg_catalog.text") {
                (
                    &[25, 25, 16],
                    RELATIONS
                        .iter()
                        .enumerate()
                        .map(|(i, name)| vec![name.to_string(), (101 + i).to_string(), "t".into()])
                        .collect(),
                )
            } else if sql.contains("ORDER BY c.relname") {
                (
                    &[25],
                    RELATIONS
                        .iter()
                        .map(|name| vec![name.to_string()])
                        .collect(),
                )
            } else if sql.contains("pg_inherits") {
                (
                    &[25, 16, 16, 16],
                    RELATIONS
                        .iter()
                        .map(|name| vec![name.to_string(), "t".into(), "t".into(), "f".into()])
                        .collect(),
                )
            } else if sql.contains("json_build_object") {
                let binding = std::str::from_utf8(&params[0]).unwrap();
                let table = table_name(binding);
                (&[25], one(definition(table).to_string()))
            } else if sql.contains("pg_catalog.starts_with(nspname::text") {
                assert_eq!(state, b'T');
                assert_eq!(
                    params,
                    vec![
                        b"ibcmd_recovery_".to_vec(),
                        b"ibcmd-postgres-retained-generation-v1:".to_vec()
                    ]
                );
                (&[25], vec![])
            } else if sql.contains("FROM pg_catalog.pg_database") {
                (
                    &[25, 20, 25, 23],
                    vec![vec![
                        "synthetic".into(),
                        "42".into(),
                        "127.0.0.1/32".into(),
                        "5432".into(),
                    ]],
                )
            } else if sql.contains("SELECT count(*) FROM") {
                let table = table_name(sql);
                let count =
                    usize::from(table == "_configchngr" && scenario == Scenario::Registration);
                (&[20], one(count.to_string()))
            } else if sql.contains("SELECT row_to_json(t)::text") {
                let table = table_name(sql);
                if table == "_MiXeDControl" {
                    let value = if writes && scenario == Scenario::RetainedDrift {
                        18
                    } else {
                        17
                    };
                    (&[25], one(json!({"id":value}).to_string()))
                } else if table == "_configchngr" && scenario == Scenario::Registration {
                    (&[25], one(json!({"id":1}).to_string()))
                } else {
                    (&[25], vec![])
                }
            } else if sql.contains("LOCALTIMESTAMP") {
                (&[25], one(PUBLISH_CLOCK.into()))
            } else if sql.contains("FROM public.dbschema") {
                (&[17], one(bytea(&working.published_schema)))
            } else if sql.contains("FROM public.schemastorage") {
                (
                    &[23, 23, 17, 17, 17],
                    working
                        .schema_storage
                        .iter()
                        .map(|row| {
                            vec![
                                row.id.to_string(),
                                row.status.to_string(),
                                bytea(&row.current_schema),
                                bytea(&row.new_generation_created),
                                bytea(&row.new_generation_dropped),
                            ]
                        })
                        .collect(),
                )
            } else if sql.contains("octet_length(binarydata)") {
                let table = sql
                    .split_once("FROM public.")
                    .unwrap()
                    .1
                    .split_whitespace()
                    .next()
                    .unwrap();
                (
                    &[25, 23, 25, 25, 23, 20, 17, 23],
                    row_set(&mut working, table)
                        .iter()
                        .map(row_values)
                        .collect(),
                )
            } else {
                panic!("unexpected synthetic SELECT {sql}")
            };
            send_rows(&mut socket, oids, rows);
        }
        assert_eq!(receive(&mut socket).unwrap().0, b'S');
        frame(&mut socket, b'Z', &[state]);
    }
    log
}

fn keyed(rows: &[StoredRow]) -> BTreeMap<(&str, u32), &StoredRow> {
    rows.iter()
        .map(|row| ((row.name.as_str(), row.part), row))
        .collect()
}

fn sheet_payload(profile: BootstrapProfile, template: &str) -> Vec<u8> {
    let build = if profile == BootstrapProfile::Platform85 {
        "8.5.1.1150"
    } else {
        "8.3.27.2214"
    };
    let xml = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(build)
            .join("corpus-mxl-font-merge-values/native/CommonTemplates")
            .join(template)
            .join("Ext/Template.xml"),
    )
    .unwrap();
    ibcmd_compiler::compiler::bodies::mxl_native::pack_moxel_spreadsheet_blob_from_xml(&xml)
        .unwrap()
        .blob
}

#[test]
fn spreadsheet_copy_with_unrelated_module_edit_requires_stable_owner_and_body() {
    let _engine = ibcmd_cancel::engine();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let (blank, module) =
            first_source_with_objects(profile, false, false, None, Some(TemplateSet::Spreadsheet));
        let mut source = module_stage(profile, blank, module);
        let original = sheet_payload(profile, "CovMxlFontValue00");
        let sheet = source.active.iter().find(|r| r.bytes == original).unwrap();
        let body = sheet.name.clone();
        let owner = body.strip_suffix(".0").unwrap().to_owned();
        for name in ["root", "version", &owner, &body] {
            source.staged.push(
                source
                    .active
                    .iter()
                    .find(|r| r.name == name)
                    .unwrap()
                    .clone(),
            );
        }
        for variant in [
            "copy",
            "owner-version",
            "body-version",
            "changed-body",
            "attributes",
        ] {
            let mut before = source.clone();
            let staged = before.staged.iter_mut().find(|r| r.name == body).unwrap();
            match variant {
                "changed-body" => {
                    staged.bytes = sheet_payload(profile, "CovMxlFontValue01");
                    assert_ne!(staged.bytes, original);
                    staged.data_size = staged.bytes.len() as u64;
                }
                "attributes" => staged.attributes ^= 1,
                "owner-version" | "body-version" => {
                    let name = if variant == "owner-version" {
                        &owner
                    } else {
                        &body
                    };
                    let versions = before
                        .staged
                        .iter_mut()
                        .find(|r| r.name == "versions")
                        .unwrap();
                    versions.bytes = ibcmd_module_blob::patch_versions_blob_bytes(
                        &versions.bytes,
                        std::slice::from_ref(name),
                        false,
                    )
                    .unwrap()
                    .blob;
                    versions.data_size = versions.bytes.len() as u64;
                }
                _ => {}
            }
            before.validate().unwrap();
            let mut durable = before.clone();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let target = PgTarget::new(
                &listener.local_addr().unwrap().to_string(),
                "synthetic",
                None,
                None,
            )
            .unwrap();
            let worker = std::thread::spawn(move || {
                let log = serve(
                    listener.accept().unwrap().0,
                    &mut durable,
                    Scenario::Success,
                );
                (durable, log)
            });
            let scratch = test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
                "ibcmd-pg-existing-sheet-{}",
                Uuid::new_v4().simple()
            )));
            let result = apply(
                &PgClient::new(target),
                &Options {
                    bootstrap: Some(BootstrapOptions {
                        profile,
                        ..Default::default()
                    }),
                    recovery_root: scratch.join("preimages"),
                    rehearse: false,
                },
            );
            let (after, log) = worker.join().unwrap();
            if variant == "copy" {
                result.unwrap();
                let mut expected = keyed(&before.active);
                expected.extend(keyed(&before.staged));
                assert_eq!(keyed(&after.active), expected);
                assert!(after.staged.is_empty());
                assert_eq!(after.published_schema, before.published_schema);
                assert_eq!(after.schema_storage, before.schema_storage);
            } else {
                assert!(result.is_err(), "{profile:?}/{variant}");
                assert_eq!(before, after);
                assert_eq!(log.last().map(String::as_str), Some("ROLLBACK"));
                assert!(
                    log.iter()
                        .all(|q| !q.starts_with("DELETE") && !q.starts_with("COPY"))
                );
            }
        }
    }
}

#[test]
fn scalar_template_commit_repeat_and_refusals_keep_complete_postimages() {
    let _engine = ibcmd_cancel::engine();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (scenario, invalid) in [
            (Scenario::Success, None),
            (Scenario::BadCopy, None),
            (Scenario::RetainedDrift, None),
            (Scenario::CommitRolledBack, None),
            (Scenario::Success, Some("prior")),
            (Scenario::Success, Some("next")),
            (Scenario::Success, Some("identical-bad")),
            (Scenario::Success, Some("identical-good")),
            (Scenario::Success, Some("reimport-bad")),
            (Scenario::Success, Some("reimport-good")),
            (Scenario::Success, Some("unknown-suffix")),
            (Scenario::Success, Some("owner")),
            (Scenario::Success, Some("version")),
        ] {
            let mut before = scalar_fixture(profile);
            let owner = Uuid::from_u128(selected_scalar_templates::TEMPLATES[0].3).to_string();
            let body = format!("{owner}.0");
            match invalid {
                Some("prior") => {
                    let record = before.active.iter_mut().find(|r| r.name == body).unwrap();
                    record.bytes.push(0);
                    record.data_size = record.bytes.len() as u64;
                }
                Some("next") => {
                    let record = before.staged.iter_mut().find(|r| r.name == body).unwrap();
                    record.bytes.pop();
                    record.data_size = record.bytes.len() as u64;
                }
                Some("reimport-bad" | "reimport-good") => {
                    if invalid == Some("reimport-bad") {
                        let record = before.active.iter_mut().find(|r| r.name == body).unwrap();
                        record.bytes.push(0);
                        record.data_size = record.bytes.len() as u64;
                    }
                    before.staged.clone_from(&before.active);
                    let mut marker = before
                        .active
                        .iter()
                        .find(|r| r.name == "root")
                        .unwrap()
                        .clone();
                    marker.name = "deleted".into();
                    marker.attributes = 0;
                    marker.bytes = ibcmd_module_blob::deleted_row(&[]).unwrap();
                    marker.data_size = marker.bytes.len() as u64;
                    before.staged.push(marker);
                }
                Some("identical-bad") => {
                    // A different selected template really changes. This one
                    // is byte-identical across generations but invalid in
                    // both; identity alone cannot admit its typed copy.
                    let mut bytes = before
                        .active
                        .iter()
                        .find(|r| r.name == body)
                        .unwrap()
                        .bytes
                        .clone();
                    bytes.push(0);
                    for record in before
                        .active
                        .iter_mut()
                        .chain(&mut before.staged)
                        .filter(|r| r.name == body)
                    {
                        record.bytes = bytes.clone();
                        record.data_size = bytes.len() as u64;
                    }
                }
                Some("identical-good") => {
                    let bytes = before
                        .active
                        .iter()
                        .find(|r| r.name == body)
                        .unwrap()
                        .bytes
                        .clone();
                    let record = before.staged.iter_mut().find(|r| r.name == body).unwrap();
                    record.bytes = bytes;
                    record.data_size = record.bytes.len() as u64;
                }
                Some("unknown-suffix") => {
                    let mut extra = before
                        .active
                        .iter()
                        .find(|r| r.name == body)
                        .unwrap()
                        .clone();
                    extra.name = format!("{owner}.99");
                    for rows in [&mut before.active, &mut before.staged] {
                        rows.push(extra.clone());
                        let version = rows.iter_mut().find(|r| r.name == "versions").unwrap();
                        version.bytes =
                            ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
                                &version.bytes,
                                std::slice::from_ref(&extra.name),
                                true,
                            )
                            .unwrap()
                            .blob;
                        version.data_size = version.bytes.len() as u64;
                    }
                }
                Some("owner") => before.staged.retain(|r| r.name != owner),
                Some("version") => {
                    let changed: Vec<_> = before
                        .staged
                        .iter()
                        .filter(|r| {
                            r.name != body
                                && !matches!(r.name.as_str(), "root" | "version" | "versions")
                        })
                        .map(|r| r.name.clone())
                        .collect();
                    let active = &before
                        .active
                        .iter()
                        .find(|r| r.name == "versions")
                        .unwrap()
                        .bytes;
                    let next = ibcmd_module_blob::patch_versions_blob_bytes(active, &changed, true)
                        .unwrap()
                        .blob;
                    let version = before
                        .staged
                        .iter_mut()
                        .find(|r| r.name == "versions")
                        .unwrap();
                    version.bytes = next;
                    version.data_size = version.bytes.len() as u64;
                }
                _ => {}
            }
            let successful = scenario == Scenario::Success
                && matches!(invalid, None | Some("identical-good" | "reimport-good"));
            let initial = before.clone();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let target = PgTarget::new(
                &listener.local_addr().unwrap().to_string(),
                "synthetic",
                None,
                None,
            )
            .unwrap();
            let worker = std::thread::spawn(move || {
                let mut durable = initial;
                let log = serve(listener.accept().unwrap().0, &mut durable, scenario);
                let first = durable.clone();
                let repeat = if successful {
                    serve(
                        listener.accept().unwrap().0,
                        &mut durable,
                        Scenario::Success,
                    )
                } else {
                    vec![]
                };
                (first, durable, log, repeat)
            });
            let scratch = test_scratch::TestScratch::adopt(std::env::temp_dir().join(format!(
                "ibcmd-pg-existing-scalar-{}",
                Uuid::new_v4().simple()
            )));
            let options = Options {
                bootstrap: Some(BootstrapOptions {
                    profile,
                    ..Default::default()
                }),
                recovery_root: scratch.join("preimages"),
                rehearse: false,
            };
            let client = PgClient::new(target);
            let result = apply(&client, &options);
            let repeat = if successful {
                Some(apply(&client, &options))
            } else {
                None
            };
            let (published, repeated, log, repeat_log) = worker.join().unwrap();
            if successful {
                let report = result.unwrap();
                assert!(report.executed && report.created_tables == 0);
                assert!(
                    report
                        .recovery_dir
                        .unwrap()
                        .join("postimage.json")
                        .is_file()
                );
                assert!(published.staged.is_empty());
                let mut expected = keyed(&before.active);
                expected.extend(keyed(&before.staged));
                if invalid == Some("reimport-good") {
                    assert!(expected.remove(&("deleted", 0)).is_some());
                }
                assert_eq!(keyed(&published.active), expected);
                assert_eq!(published.params, before.params);
                assert_eq!(published.published_schema, before.published_schema);
                assert_eq!(published.schema_storage, before.schema_storage);
                assert_eq!(published, repeated);
                assert!(repeat.unwrap().unwrap().nothing_to_apply);
                assert!(
                    repeat_log
                        .iter()
                        .all(|q| !q.starts_with("DELETE") && !q.starts_with("COPY"))
                );
            } else {
                assert!(result.is_err(), "{profile:?}/{scenario:?}/{invalid:?}");
                assert_eq!(published, before);
                if invalid.is_some() {
                    assert!(
                        log.iter()
                            .all(|q| !q.starts_with("DELETE") && !q.starts_with("COPY"))
                    );
                }
                assert_eq!(
                    log.last().map(String::as_str),
                    Some(if scenario == Scenario::CommitRolledBack {
                        "COMMIT"
                    } else {
                        "ROLLBACK"
                    })
                );
            }
            assert!(log.iter().all(|q| !q.starts_with("CREATE")
                && !q.starts_with("ALTER")
                && !q.starts_with("UPDATE")));
        }
    }
}

fn assert_module_publication(before: &ConfigurationSnapshot, published: &ConfigurationSnapshot) {
    assert!(published.staged.is_empty());
    assert_eq!(published.params, before.params);
    assert_eq!(published.published_schema, before.published_schema);
    assert_eq!(published.schema_storage, before.schema_storage);
    let mut expected = keyed(&before.active);
    expected.extend(keyed(&before.staged));
    assert_eq!(keyed(&published.active), expected);
    let old_mobile = before
        .files
        .iter()
        .find(|row| row.name == MOBILE_VERSIONS)
        .unwrap();
    let next_mobile = published
        .files
        .iter()
        .find(|row| row.name == MOBILE_VERSIONS)
        .unwrap();
    assert_ne!(next_mobile.bytes, old_mobile.bytes);
    assert_eq!(
        before
            .files
            .iter()
            .filter(|row| row.name != MOBILE_VERSIONS)
            .collect::<Vec<_>>(),
        published
            .files
            .iter()
            .filter(|row| row.name != MOBILE_VERSIONS)
            .collect::<Vec<_>>()
    );
}

#[test]
fn existing_module_lost_commit_receipt_preserves_evidence_and_retry_uses_durable_state() {
    let _engine = ibcmd_cancel::engine();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let before = fixture(profile);
        let mut durable = before.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = PgTarget::new(
            &listener.local_addr().unwrap().to_string(),
            "synthetic",
            None,
            None,
        )
        .unwrap();
        let worker = std::thread::spawn(move || {
            let mut session = |scenario| {
                let log = serve(listener.accept().unwrap().0, &mut durable, scenario);
                (durable.clone(), log)
            };
            [
                session(Scenario::DisconnectBeforeCommit),
                session(Scenario::DisconnectAfterCommit),
                session(Scenario::Success),
            ]
        });
        let scratch = test_scratch::TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-pg-retry-{}", Uuid::new_v4().simple())),
        );
        let options = Options {
            bootstrap: Some(BootstrapOptions {
                profile,
                ..Default::default()
            }),
            recovery_root: scratch.join("preimages"),
            rehearse: false,
        };
        let client = PgClient::new(target);
        // Both outcomes look identical to the client. Preserve each attempt's
        // preimages before retrying through a fresh connection.
        let mut evidence = BTreeMap::new();
        for _ in 0..2 {
            let error = apply(&client, &options).unwrap_err();
            let dir = std::fs::read_dir(&options.recovery_root)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| !evidence.contains_key(path))
                .unwrap();
            assert!(format!("{error:#}").contains(&dir.display().to_string()));
            let files = ["manifest.json", "rows.pack", "postimage.json"]
                .map(|name| (name, std::fs::read(dir.join(name)).unwrap()));
            evidence.insert(dir, files);
        }
        assert!(apply(&client, &options).unwrap().nothing_to_apply);
        let [(aborted, first), (published, second), (repeated, last)] = worker.join().unwrap();
        for log in [first, second] {
            assert_eq!(log.last().unwrap(), "COMMIT");
            assert!(log.iter().any(|query| query.starts_with("COPY")));
        }
        assert_eq!(aborted, before);
        assert_module_publication(&before, &published);
        assert_eq!(published, repeated);
        assert_eq!(last.last().unwrap(), "COMMIT");
        assert_eq!(
            std::fs::read_dir(&options.recovery_root).unwrap().count(),
            evidence.len()
        );
        assert!(
            last.iter()
                .all(|q| !q.starts_with("DELETE") && !q.starts_with("COPY"))
        );
        for (dir, files) in evidence {
            for (name, bytes) in files {
                assert!(!bytes.is_empty());
                assert_eq!(std::fs::read(dir.join(name)).unwrap(), bytes);
            }
        }
    }
}

#[test]
fn existing_module_commit_repeat_and_failure_keep_complete_postimages() {
    let _engine = ibcmd_cancel::engine();
    for (profile, scenario) in [
        (BootstrapProfile::Platform83, Scenario::Success),
        (BootstrapProfile::Platform85, Scenario::Success),
        (BootstrapProfile::Platform83, Scenario::NativePrefix),
        (BootstrapProfile::Platform85, Scenario::NativePrefix),
        (BootstrapProfile::Platform83, Scenario::NativeBadCount),
        (BootstrapProfile::Platform85, Scenario::NativeUnboundTail),
        (
            BootstrapProfile::Platform85,
            Scenario::NativeCompatibilityMismatch,
        ),
        (BootstrapProfile::Platform83, Scenario::NativeRootMismatch),
        (BootstrapProfile::Platform85, Scenario::NativeDynamicAlias),
        (BootstrapProfile::Platform85, Scenario::Rehearsal),
        (BootstrapProfile::Platform85, Scenario::Registration),
        (BootstrapProfile::Platform85, Scenario::BadDelete),
        (BootstrapProfile::Platform85, Scenario::BadCopy),
        (BootstrapProfile::Platform85, Scenario::RetainedDrift),
        (BootstrapProfile::Platform85, Scenario::CommitRolledBack),
    ] {
        let mut before = fixture(profile);
        if scenario.native() {
            native_prefix(&mut before.active, 1, Scenario::NativePrefix);
            native_prefix(&mut before.staged, 2, scenario);
            if scenario == Scenario::NativeCompatibilityMismatch {
                let version = before
                    .active
                    .iter_mut()
                    .find(|row| row.name == "version")
                    .unwrap();
                // Valid 8.3 service envelope, but it is not the stored 8.5
                // descriptor's actual compatibility. No staged version is
                // needed to expose this mismatch in the effective state.
                version.bytes = deflate(b"{{216,0,{80327,0}}}").unwrap();
                version.data_size = version.bytes.len() as u64;
            }
            if scenario == Scenario::NativeRootMismatch {
                // A real listed CommonModule descriptor is not the root
                // Configuration descriptor, even if every pair is bound.
                let owner = before
                    .active
                    .iter()
                    .find_map(|row| row.name.strip_suffix(".0"))
                    .unwrap()
                    .to_owned();
                let root = before
                    .active
                    .iter_mut()
                    .find(|row| row.name == "root")
                    .unwrap();
                root.bytes = deflate(format!("\u{feff}{{2,{owner},}}").as_bytes()).unwrap();
                root.data_size = root.bytes.len() as u64;
            }
            if scenario == Scenario::NativeDynamicAlias {
                // An ordinary native count-prefix fallback must never
                // reinterpret a dynamic physical alias as a plain row.
                let mut alias = before
                    .active
                    .iter()
                    .find(|row| row.name.ends_with(".0"))
                    .unwrap()
                    .clone();
                let owner = alias.name.strip_suffix(".0").unwrap();
                alias.name = format!("{owner}_dynupdate_00000000-0000-4000-8000-000000000099.0");
                before.active.push(alias);
            }
        }
        let initial = before.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = PgTarget::new(
            &listener.local_addr().unwrap().to_string(),
            "synthetic",
            None,
            None,
        )
        .unwrap();
        let worker = std::thread::spawn(move || {
            let mut durable = initial;
            let log = serve(listener.accept().unwrap().0, &mut durable, scenario);
            let first = durable.clone();
            let repeat = if scenario.successful() {
                serve(
                    listener.accept().unwrap().0,
                    &mut durable,
                    Scenario::Success,
                )
            } else {
                vec![]
            };
            (first, durable, log, repeat)
        });
        let scratch = test_scratch::TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-pg-existing-{}", Uuid::new_v4().simple())),
        );
        let options = Options {
            bootstrap: Some(BootstrapOptions {
                profile,
                ..Default::default()
            }),
            recovery_root: scratch.join("preimages"),
            rehearse: scenario == Scenario::Rehearsal,
        };
        let client = PgClient::new(target);
        let result = apply(&client, &options);
        let repeat_result = if scenario.successful() {
            let mut repeat_options = options.clone();
            if scenario == Scenario::NativePrefix {
                repeat_options.bootstrap = None;
            }
            Some(apply(&client, &repeat_options))
        } else {
            None
        };
        let (published, repeated, log, repeat) = worker.join().unwrap();
        if scenario.successful() {
            let report = result.unwrap();
            assert_eq!(report.backend, "postgres-own-change-apply");
            assert!(report.executed && report.created_tables == 0);
            let artifact = report.recovery_dir.unwrap();
            assert!(artifact.join("postimage.json").is_file());
            let manifest: Value =
                serde_json::from_slice(&std::fs::read(artifact.join("manifest.json")).unwrap())
                    .unwrap();
            assert_eq!(
                manifest["format"],
                "ibcmd-postgres-existing-module-preimages-v1"
            );
            assert!(
                manifest["physical_binding"]
                    .as_str()
                    .is_some_and(|value| value.len() == 64)
            );
            assert_module_publication(&before, &published);
            assert_eq!(published, repeated);
            assert!(repeat_result.unwrap().unwrap().nothing_to_apply);
            assert_eq!(log.last().unwrap(), "COMMIT");
            assert!(
                repeat
                    .iter()
                    .all(|query| !query.starts_with("DELETE") && !query.starts_with("COPY"))
            );
        } else {
            if scenario == Scenario::Rehearsal {
                let report = result.unwrap();
                assert!(report.rehearsal && !report.executed && report.recovery_dir.is_none());
                assert!(log.iter().any(|query| query.starts_with("COPY")));
            } else {
                assert!(result.is_err());
            }
            assert_eq!(published, before, "transaction retained its full preimage");
            if scenario == Scenario::Registration || scenario.native() {
                assert!(
                    log.iter()
                        .all(|query| !query.starts_with("DELETE") && !query.starts_with("COPY"))
                );
            }
            if scenario == Scenario::CommitRolledBack {
                assert_eq!(log.last().unwrap(), "COMMIT");
                // A commit attempt is not reported as success on a rollback
                // receipt, but complete immutable evidence is retained.
                let artifacts = std::fs::read_dir(scratch.join("preimages"))
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .collect::<Vec<_>>();
                assert_eq!(artifacts.len(), 1);
                for name in ["manifest.json", "rows.pack", "postimage.json"] {
                    assert!(artifacts[0].join(name).is_file());
                }
            } else {
                assert_eq!(log.last().unwrap(), "ROLLBACK");
            }
            if scenario != Scenario::CommitRolledBack && scratch.join("preimages").exists() {
                assert!(
                    std::fs::read_dir(scratch.join("preimages"))
                        .unwrap()
                        .next()
                        .is_none()
                );
            }
        }
        assert!(log.iter().all(|query| !query.starts_with("UPDATE")
            && !query.starts_with("CREATE")
            && !query.starts_with("ALTER")));
    }
}
