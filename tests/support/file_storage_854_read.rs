//! Synthetic object generations assembled from the same rows as a classic base.
use std::collections::BTreeMap;
use std::io::Read;

use ibcmd_filedb::{ConfigHead, ObjectConfiguration};
use ibcmd_restructure::configuration_service::{
    inflate_complete_row, parse_native_database_versions_plain,
};

use super::super::{assert_same_tree, export_empty, packed_cf_rows, save};
use super::*;

type Values = BTreeMap<String, Vec<u8>>;

fn hex(id: &[u8]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

fn tiny(donor: &Path) -> Values {
    tiny_rows(donor, "CONFIG")
}

fn tiny_rows(donor: &Path, table: &str) -> Values {
    FileDb::open(donor)
        .unwrap()
        .config_rows(table)
        .unwrap()
        .into_iter()
        .map(|row| (row.file_name, inflate_complete_row(&row.binary).unwrap()))
        .collect()
}

fn modern() -> Values {
    modern_mode("Version8_5_4", 80504)
}

fn modern_mode(name: &str, mode: u32) -> Values {
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};

    let (_dir, xml) = export_empty("8.5.4", "en");
    let root_path = xml.join("Configuration.xml");
    let original = fs::read_to_string(&root_path).unwrap();
    let changed = original.replace(
        "<CompatibilityMode>Version8_5_4<",
        &format!("<CompatibilityMode>{name}<"),
    );
    fs::write(root_path, changed).unwrap();
    let context = DescriptorContext::new(&xml, "2.22").unwrap();
    let compile = |kind: &str, name: &str| {
        let path = xml.join(name);
        compile_descriptor(kind, &path, &fs::read(&path).unwrap(), &context).unwrap()
    };
    let descriptor = compile("Configuration", "Configuration.xml");
    let facts =
        root::configuration_facts(&fs::read(xml.join("Configuration.xml")).unwrap()).unwrap();
    assert_eq!(facts.compatibility, mode);
    let row = ibcmd_restructure::brace::parse_row_strict(&descriptor).unwrap();
    let children = root::export::top_level_objects(&row).unwrap();
    let [(kind, language)] = children.as_slice() else {
        panic!("expected only the default language")
    };
    assert_eq!(kind, "Language");
    Values::from([
        ("root".into(), root::root_row(&facts)),
        ("version".into(), root::version_row(&facts).unwrap()),
        (facts.uuid, descriptor),
        (
            language.clone(),
            compile("Language", "Languages/English.xml"),
        ),
    ])
}

fn link(tree: &mut Vec<u8>, mode: &str, name: &str, id: &[u8]) {
    tree.extend(format!("{mode} {name}\0").as_bytes());
    tree.extend(id);
}

struct Generation {
    commit: Vec<u8>,
    root: Vec<u8>,
    config: Vec<u8>,
    objects: Vec<u8>,
    module: Vec<u8>,
}

fn install(db: &Path, values: &Values, applied: bool, with_versions: bool) -> Generation {
    install_variant(db, values, applied, with_versions, |_, _| {})
}

fn install_variant(
    db: &Path,
    values: &Values,
    applied: bool,
    with_versions: bool,
    edit: impl Fn(&str, &mut Vec<u8>),
) -> Generation {
    let mut writer = open_for_write(db).unwrap();
    let mut blobs = writer.rows(BLOBS).unwrap();
    let mut generations = writer.rows(GENERATIONS).unwrap();
    let mut refs = writer.rows(REFS).unwrap();
    let parent = match &generations.last().unwrap()[0] {
        Cell::Binary(id) => id.clone(),
        _ => panic!(),
    };
    let versions = with_versions.then(|| {
        parse_native_database_versions_plain(&values["versions"])
            .unwrap()
            .entries
    });
    let mut objects = Vec::new();
    let mut externals = Vec::new();
    let mut ids = Vec::new();
    let mut module = Vec::new();
    for (name, value) in values {
        if matches!(name.as_str(), "root" | "version" | "versions") {
            continue;
        }
        let blob = object(&mut blobs, "blob", value);
        if name.contains('.') {
            module = blob.clone();
            link(&mut externals, "100600", name, &blob);
        } else {
            link(&mut objects, "100600", name, &blob);
        }
        if let Some(versions) = &versions {
            let mut id = uuid::Uuid::parse_str(&versions[name])
                .unwrap()
                .to_bytes_le()
                .to_vec();
            id.extend([0; 4]);
            link(&mut ids, "100600", name, &id);
        }
    }
    edit("objects", &mut objects);
    edit("versions", &mut ids);
    let objects = object(&mut blobs, "tree", &objects);
    let mut config = Vec::new();
    if !externals.is_empty() {
        link(
            &mut config,
            "40000",
            "externals",
            &object(&mut blobs, "tree", &externals),
        );
    }
    link(
        &mut config,
        "100600",
        "info",
        &object(&mut blobs, "blob", &values["root"]),
    );
    link(&mut config, "40000", "objects", &objects);
    link(
        &mut config,
        "100600",
        "version",
        &object(&mut blobs, "blob", &values["version"]),
    );
    if with_versions {
        link(
            &mut config,
            "40000",
            "versions",
            &object(&mut blobs, "tree", &ids),
        );
    }
    edit("config", &mut config);
    let config = object(&mut blobs, "tree", &config);
    let mut root = Vec::new();
    link(&mut root, "40000", "config", &config);
    if applied {
        let empty = object(&mut blobs, "tree", &[]);
        link(&mut root, "40000", "dbnames", &empty);
        link(&mut root, "40000", "dbschema", &empty);
    }
    let root = object(&mut blobs, "tree", &root);
    let message = format!(
        "tree {}\nparent {}\nauthor  <> 0 +0000\ncommitter  <> 0 +0000\nencoding utf-8\n\n",
        hex(&root),
        hex(&parent)
    );
    let mut message = message.into_bytes();
    edit("commit", &mut message);
    let commit = object(&mut blobs, "commit", &message);
    generations.push(vec![
        Cell::Binary(root.clone()),
        Cell::Binary(parent),
        Cell::Number((if applied { "3" } else { "1" }).into()),
        Cell::Binary(commit.clone()),
    ]);
    for row in &mut refs {
        if applied || row[0] == Cell::String("main:head".into()) {
            row[1] = Cell::Binary(commit.clone());
        }
    }
    let mut marker = version(MARKED);
    if applied {
        marker.binary = ibcmd_restructure::names::deflate(&values["version"]).unwrap();
        marker.data_size = marker.binary.len() as u64;
    }
    writer
        .mutate(&[
            Mutation::Rows {
                table: BLOBS,
                rows: &blobs,
            },
            Mutation::Rows {
                table: GENERATIONS,
                rows: &generations,
            },
            Mutation::Rows {
                table: REFS,
                rows: &refs,
            },
            Mutation::Config {
                table: if applied { "CONFIG" } else { "CONFIGSAVE" },
                rows: &[marker],
            },
        ])
        .unwrap();
    Generation {
        commit,
        root,
        config,
        objects,
        module,
    }
}

pub(super) fn prepare_tiny(db: &Path, donor: &Path) {
    install(db, &tiny(donor), false, true);
}

fn read(db: &Path, head: ConfigHead) -> ObjectConfiguration {
    FileDb::open(db)
        .unwrap()
        .object_configuration(head)
        .unwrap()
        .unwrap()
}

fn command(db: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    cmd.args(["infobase", "config"]).args(args).arg(db_path(db));
    cmd
}

fn assert_generation(db: &Path, id: &[u8]) {
    let result = command(db, &["generation-id"]).output().unwrap();
    ok(&result);
    assert_eq!(String::from_utf8(result.stdout).unwrap().trim(), hex(id));
}

fn assert_editor_view(db: &Path, platform: &str, staged: usize) {
    use ibcmd_rs::server::rpc::{read_frame, write_frame};
    use serde_json::{Value, json};
    use std::io::BufReader;
    use std::process::Stdio;

    let mut server = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["serve", "--stdio"])
        .current_dir(db.parent().unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    let mut call = |id: u32, method: &str, params: Value| {
        write_frame(
            &mut input,
            &json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}),
        )
        .unwrap();
        loop {
            let bytes = read_frame(&mut output).unwrap().unwrap();
            let reply: Value = serde_json::from_slice(&bytes).unwrap();
            if reply["id"] == id {
                assert!(reply.get("error").is_none(), "{method}: {reply}");
                break reply["result"].clone();
            }
        }
    };
    call(
        1,
        "initialize",
        json!({
            "protocolVersion":"1.0",
            "workspaceFolder":db.parent().unwrap(),
            "infobases":[{"name":"demo", "dbPath":db, "platform":platform}]
        }),
    );
    let params = json!({"infobase":"demo"});
    call(2, "infobases/connect", params.clone());
    let status = call(3, "config/pending", params.clone());
    let tree = call(4, "tree/children", params);
    call(5, "shutdown", Value::Null);
    drop(input);
    assert!(server.wait().unwrap().success());
    assert_eq!(status["pending"], staged != 0);
    assert_eq!(status["stagedRows"], staged);
    assert!(!tree["nodes"].as_array().unwrap().is_empty());
}

fn assert_values(expected: &Values, actual: &Values) {
    assert_eq!(
        actual.len(),
        expected.len() + usize::from(!expected.contains_key("versions"))
    );
    for (name, bytes) in expected {
        if name != "versions" {
            assert_eq!(
                inflate_complete_row(&actual[name]).unwrap(),
                *bytes,
                "{name}"
            );
        }
    }
}

#[test]
fn prepared_export_matches_classic_rows_including_versions() {
    let dir = common::temp_dir("storage-854-read");
    let donor = infobase(&dir, "tiny");
    let db = empty(&dir, "en");
    let initial = command(&db, &["generation-id"]).output().unwrap();
    ok(&initial);
    assert_eq!(
        String::from_utf8(initial.stdout).unwrap().trim(),
        "2af84151e959af78eab1cb38d137eedf33543af5"
    );
    let values = tiny(&donor);
    let generation = install(&db, &values, false, true);
    let before = common::files(&db);
    let main = read(&db, ConfigHead::Main);
    assert!(main.pending);
    assert_values(&values, &main.rows);
    assert_editor_view(&db, "8.5.1", main.rows.len());
    let file_versions = |bytes: &[u8]| parse_native_database_versions_plain(bytes).unwrap().entries;
    assert_eq!(
        file_versions(&inflate_complete_row(&main.rows["versions"]).unwrap()),
        file_versions(&values["versions"])
    );
    assert!(read(&db, ConfigHead::Database).rows.is_empty());
    assert_generation(&db, &generation.config);
    ok(&command(&db, &["check"]).output().unwrap());
    let out = dir.join("xml");
    let classic = dir.join("classic");
    ok(&export(&donor, &classic));
    ok(&command(&db, &["export"])
        .arg("--report")
        .arg(dir.join("report.json"))
        .arg(&out)
        .output()
        .unwrap());
    assert_same_tree(&classic, &out, &[]);
    assert!(dir.join("report.json").is_file());
    ok(&command(&db, &["export", "info"]).output().unwrap());
    let selected = dir.canonicalize().unwrap().join("selected");
    ok(&command(&db, &["export", "objects"])
        .arg("--out")
        .arg(&selected)
        .arg("CommonModule.ФайловаяБазаПроверка")
        .output()
        .unwrap());
    assert!(
        selected
            .join("CommonModules/ФайловаяБазаПроверка.xml")
            .is_file()
    );
    let archive = dir.canonicalize().unwrap().join("main.zip");
    ok(&command(&db, &["export", "--archive"])
        .arg(&archive)
        .output()
        .unwrap());
    assert!(archive.is_file());
    let archive = dir.canonicalize().unwrap().join("selected.zip");
    ok(&command(&db, &["export", "objects", "--archive"])
        .arg("--out")
        .arg(&archive)
        .arg("CommonModule.ФайловаяБазаПроверка")
        .output()
        .unwrap());
    assert!(archive.is_file());
    ok(&command(&db, &["export"])
        .arg("--base")
        .arg(classic.join("ConfigDumpInfo.xml"))
        .arg(dir.join("delta"))
        .output()
        .unwrap());
    assert!(!dir.join("delta").exists());
    assert!(before == common::files(&db));
}

#[test]
fn export_uses_full_blob_ids_but_saved_rows_use_uuids() {
    let dir = common::temp_dir("storage-854-versions");
    let db = empty(&dir, "en");
    let values = tiny(&infobase(&dir, "tiny"));
    install(&db, &values, false, false);
    let out = dir.join("full");
    ok(&export(&db, &out));
    let manifest = out.join("ConfigDumpInfo.xml");
    let xml = fs::read_to_string(&manifest).unwrap();
    // A UUID projection would mark the unchanged root as changed.
    let root = out.join("Configuration.xml");
    fs::write(&root, b"local edit").unwrap();
    ok(&command(&db, &["export", "--sync"])
        .arg(&out)
        .output()
        .unwrap());
    assert_eq!(fs::read(root).unwrap(), b"local edit");
    assert_eq!(fs::read_to_string(&manifest).unwrap(), xml);
    let cf = dir.join("saved.cf");
    ok(&save(&db, &cf, false));
    let rows = packed_cf_rows(&cf).1;
    let saved =
        parse_native_database_versions_plain(&inflate_complete_row(&rows["versions"]).unwrap())
            .unwrap();
    for (name, bytes) in &values {
        if matches!(name.as_str(), "root" | "version" | "versions") {
            continue;
        }
        let mut hash = Sha1::new();
        hash.update(format!("blob {}\0", bytes.len()));
        hash.update(bytes);
        let id = hash.finalize();
        let version = hex(&id);
        assert!(xml.contains(&format!(r#"id="{name}" configVersion="{version}""#)));
        assert_eq!(
            uuid::Uuid::parse_str(&saved.entries[name])
                .unwrap()
                .to_bytes_le(),
            id[..16]
        );
    }
    ok(&command(&db, &["export"])
        .arg("--base")
        .arg(manifest)
        .arg(dir.join("delta"))
        .output()
        .unwrap());
    assert!(!dir.join("delta").exists());
}

#[test]
fn converted_versions_keep_only_live_files() {
    let dir = common::temp_dir("storage-854-retired");
    let db = empty(&dir, "en");
    let values = tiny(&infobase(&dir, "tiny"));
    install_variant(&db, &values, false, true, |part, entries| {
        if part == "versions" {
            let mut id = [0; 20];
            id[..16].fill(7);
            let retired = "ffffffff-ffff-ffff-ffff-ffffffffffff";
            link(entries, "100600", retired, &id);
            link(entries, "100600", &format!("{retired}.0"), &id);
        }
    });
    let main = read(&db, ConfigHead::Main);
    assert_values(&values, &main.rows);
    let versions = parse_native_database_versions_plain(
        &inflate_complete_row(&main.rows["versions"]).unwrap(),
    )
    .unwrap();
    assert_eq!(
        versions.entries,
        parse_native_database_versions_plain(&values["versions"])
            .unwrap()
            .entries
    );
}

#[test]
fn unchecked_xml_import_still_requires_native_apply_for_object_schema() {
    let dir = common::temp_dir("storage-854-first-object-schema");
    let db = empty(&dir, "en");
    let (_source, tree) = export_empty("8.5.4", "en");
    let imported = command(&db, &["import", "--platform=8.5.4", "--no-verify"])
        .arg(&tree)
        .output()
        .unwrap();
    ok(&imported);
    assert!(String::from_utf8_lossy(&imported.stderr).contains("штатный ibcmd"));
    let main = read(&db, ConfigHead::Main);
    assert!(main.pending && main.blob_versions.is_some());
    assert!(read(&db, ConfigHead::Database).rows.is_empty());
    check_native_apply_refusal(&db, &tree, &dir.join("prepared"));
}

#[test]
fn import_over_applied_objects_preserves_db_and_requires_native_apply() {
    let dir = common::temp_dir("storage-854-replace-applied");
    let db = empty(&dir, "en");
    let applied = install(&db, &modern(), true, false);
    let (_source, tree) = export_empty("8.5.4", "en");
    let root = tree.join("Configuration.xml");
    let xml = fs::read_to_string(&root).unwrap();
    fs::write(
        root,
        xml.replace("<Comment/>", "<Comment>prepared</Comment>"),
    )
    .unwrap();
    let imported = command(&db, &["import", "--platform=8.5.4"])
        .arg(&tree)
        .output()
        .unwrap();
    ok(&imported);
    assert!(String::from_utf8_lossy(&imported.stderr).contains("штатный ibcmd"));
    let main = read(&db, ConfigHead::Main);
    assert!(main.pending && main.blob_versions.is_some());
    assert_eq!(
        read(&db, ConfigHead::Database).generation,
        hex(&applied.config)
    );
    check_native_apply_refusal(&db, &tree, &dir.join("prepared"));
    assert_generation(&db, &applied.config);
}

fn check_native_apply_refusal(db: &Path, tree: &Path, out: &Path) {
    ok(&command(db, &["export", "--platform=8.5.4"])
        .arg(out)
        .output()
        .unwrap());
    assert_same_tree(tree, out, &["ConfigDumpInfo.xml"]);
    let before = common::files(db);
    refused(
        command(db, &["apply", "--force", "--platform=8.5.4"])
            .output()
            .unwrap(),
    );
    assert!(before == common::files(db));
    check_object_reset(db);
}

fn check_object_reset(db: &Path) {
    let retained = || {
        let mut reader = FileDb::open(db).unwrap();
        (
            reader.rows(BLOBS).unwrap(),
            reader.rows(GENERATIONS).unwrap(),
            reader.config_rows("CONFIG").unwrap(),
            reader.config_rows("CONFIGSAVE").unwrap(),
        )
    };
    let before = retained();
    assert_eq!(before.3.len(), 1);
    let active = read(db, ConfigHead::Database);
    assert!(active.pending);
    let original = fs::read(db.join("1Cv8.1CD")).unwrap();
    ok(&command(db, &["reset"]).output().unwrap());
    assert!(fs::read(ibcmd_filedb::backup_file(db)).unwrap() == original);
    assert!(retained() == before);
    let refs = FileDb::open(db).unwrap().rows(REFS).unwrap();
    assert_eq!(refs.len(), 2);
    assert_eq!(refs[0][1], refs[1][1]);
    let main = read(db, ConfigHead::Main);
    assert!(!main.pending);
    assert_eq!(main.generation, active.generation);
    let settled = common::files(db);
    ok(&command(db, &["reset"]).output().unwrap());
    ok(&command(db, &["apply", "--force", "--platform=8.5.4"])
        .output()
        .unwrap());
    assert!(settled == common::files(db));
}

#[test]
fn reset_on_a_new_base_keeps_the_marker_without_reapplying_it() {
    let dir = common::temp_dir("storage-854-reset");
    let db = empty(&dir, "ru");
    ok(&command(&db, &["import", "--platform=8.5.1"])
        .arg(fixtures().join("tiny-xml"))
        .output()
        .unwrap());
    check_object_reset(&db);
    assert!(read(&db, ConfigHead::Main).rows.is_empty());
    let settled = common::files(&db);
    ok(&command(&db, &["apply", "--force", "--platform=8.5.4"])
        .output()
        .unwrap());
    assert!(settled == common::files(&db));
}

#[test]
fn applied_then_prepared_selects_the_requested_head() {
    let dir = common::temp_dir("storage-854-heads");
    let db = empty(&dir, "ru");
    let applied = modern();
    let generation = install(&db, &applied, true, false);
    assert_generation(&db, &generation.config);
    assert_values(&applied, &read(&db, ConfigHead::Database).rows);
    assert_eq!(
        FileDb::open(&db).unwrap().object_pending().unwrap(),
        Some((false, 0))
    );
    ok(&command(&db, &["check"]).output().unwrap());
    ok(&command(&db, &["data-separation", "list"]).output().unwrap());

    // Different commits can have exactly the same config tree, as after
    // native apply. CONFIGSAVE still contains a service row.
    let same = install(&db, &applied, false, false);
    assert_ne!(same.commit, generation.commit);
    assert_eq!(same.config, generation.config);
    assert!(!read(&db, ConfigHead::Main).pending);
    ok(&command(&db, &["data-separation", "list"]).output().unwrap());

    let prepared = tiny(&infobase(&dir, "tiny"));
    let next = install(&db, &prepared, false, false);
    assert_generation(&db, &next.config);
    let main = read(&db, ConfigHead::Main);
    assert!(main.pending);
    assert_values(&prepared, &main.rows);
    let versions = parse_native_database_versions_plain(
        &inflate_complete_row(&main.rows["versions"]).unwrap(),
    )
    .unwrap();
    let name = prepared.keys().find(|name| name.contains('.')).unwrap();
    assert_eq!(
        uuid::Uuid::parse_str(&versions.entries[name])
            .unwrap()
            .to_bytes_le(),
        next.module[..16]
    );
    let mut reader = FileDb::open(&db).unwrap();
    assert_eq!(
        reader.object_pending().unwrap(),
        Some((true, main.rows.len()))
    );
    let base = reader.object_base_descriptors().unwrap().unwrap();
    assert_eq!(base.generation, hex(&generation.config));
    assert_values(&applied, &base.rows);
    let provider =
        ibcmd_dump::mssql_dump::extension::file_active_extension_base_provider(&mut reader)
            .unwrap();
    assert!(provider().is_some());
    drop(reader);
    assert!(
        !command(&db, &["data-separation", "list"])
            .output()
            .unwrap()
            .status
            .success()
    );
    for (database, expected) in [(false, &prepared), (true, &applied)] {
        let path = dir.join(format!("head-{database}.cf"));
        ok(&save(&db, &path, database));
        assert_values(expected, &packed_cf_rows(&path).1);
    }
}

#[test]
fn applied_queue_feature_is_read_and_an_unknown_peer_feature_is_named() {
    let dir = common::temp_dir("storage-854-features");
    let db = empty(&dir, "en");
    let mut values = modern();
    let queue = "d9a36878-00ca-4552-aca4-ca39ced07242";
    let row = "{{217,0,{80504,2,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed},{d9a36878-00ca-4552-aca4-ca39ced07242}}}}";
    values.insert("version".into(), row.as_bytes().to_vec());
    install(&db, &values, true, false);
    assert_values(&values, &read(&db, ConfigHead::Database).rows);
    ok(&command(&db, &["check"]).output().unwrap());

    let unknown = "00000000-0000-0000-0000-000000000001";
    values.insert("version".into(), row.replace(queue, unknown).into_bytes());
    install(&db, &values, false, false);
    let error = FileDb::open(&db)
        .unwrap()
        .object_configuration(ConfigHead::Database)
        .unwrap_err();
    assert!(error.to_string().contains(unknown), "{error}");
}

#[test]
fn applied_object_switch_keeps_selector_but_reads_the_database_blob() {
    let marker = "\u{feff}{\r\n{217,0,\r\n{80504,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}";
    for (old, new, name) in [
        (80503, 80503, "Version8_5_3"),
        (80503, 80504, "Version8_5_4"),
        (80504, 80503, "Version8_5_3"),
    ] {
        let dir = common::temp_dir("storage-854-switched");
        let db = empty(&dir, "en");
        let applied = modern_mode(name, new);
        install(&db, &applied, true, false);
        let selector = version(&marker.replace("80504", &old.to_string()));
        open_for_write(&db)
            .unwrap()
            .replace("CONFIG", std::slice::from_ref(&selector))
            .unwrap();
        let expected = marker.replace("80504", &new.to_string());
        let session = open_for_write(&db).unwrap();
        let current = session
            .object_configuration(ConfigHead::Database)
            .unwrap()
            .unwrap();
        assert_eq!(
            inflate_complete_row(&current.rows["version"]).unwrap(),
            expected.as_bytes()
        );
        assert!(!current.pending);
        drop(session);
        ok(&command(&db, &["check"]).output().unwrap());

        let before = common::files(&db);
        let report = dir.join("settled.json");
        ok(&command(&db, &["apply", "--force", "--platform=8.5.4"])
            .arg("--report")
            .arg(&report)
            .output()
            .unwrap());
        let result: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(result["nothing_to_apply"], true);
        assert_eq!(result["generation"], current.generation);
        assert!(result["backup"].is_null());
        assert!(before == common::files(&db));

        // A complete replacement must not read stale CONFIG rows as the
        // active inventory, nor use the selector for the new marker.
        let (_source, tree) = export_empty("8.5.4", "en");
        let root = tree.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        fs::write(
            root,
            xml.replace(
                "<CompatibilityMode>Version8_5_4<",
                "<CompatibilityMode>Version8_3_24<",
            ),
        )
        .unwrap();
        ok(&command(&db, &["import", "--platform=8.5.4"])
            .arg(&tree)
            .output()
            .unwrap());
        let mut reader = FileDb::open(&db).unwrap();
        assert_eq!(reader.config_rows("CONFIG").unwrap(), vec![selector]);
        let saved = reader.config_rows("CONFIGSAVE").unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(
            inflate_complete_row(&saved[0].binary).unwrap(),
            marker.replace("80504", "80324").as_bytes()
        );
        drop(reader);
        assert_values(&applied, &read(&db, ConfigHead::Database).rows);
        let archive = dir.join("prepared.cf");
        ok(&save(&db, &archive, false));
        check_object_reset(&db);
        let before = common::files(&db);
        refused(
            command(&db, &["load", "--platform=8.5.4"])
                .arg(&archive)
                .output()
                .unwrap(),
        );
        assert!(before == common::files(&db));
        assert_values(&applied, &read(&db, ConfigHead::Database).rows);
        assert_eq!(
            FileDb::open(&db)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap(),
            saved
        );
        assert!(!read(&db, ConfigHead::Main).pending);
    }
}

#[test]
fn unmeasured_create_apply_refuses_before_creation_and_reset_clears_a_classic_stage() {
    let dir = common::temp_dir("storage-854-create-stage");
    let db = dir.join("ib");
    let (_source, tree) = export_empty("8.5.4", "en");
    let root = tree.join("Configuration.xml");
    let xml = fs::read_to_string(&root).unwrap();
    fs::write(
        root,
        xml.replace(
            "<CompatibilityMode>Version8_5_4<",
            "<CompatibilityMode>Version8_3_24<",
        ),
    )
    .unwrap();
    let create = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "create", "--platform=8.5.4", "--no-prompt"])
            .arg(db_path(&db))
            .arg(format!("--import={}", tree.display()))
            .args(extra)
            .output()
            .unwrap()
    };
    let denied = create(&["--apply", "--force"]);
    assert!(String::from_utf8_lossy(&denied.stderr).contains("80324"));
    refused(denied);
    assert!(!db.exists());
    ok(&create(&[]));
    let before = common::files(&db);
    let import = || {
        command(&db, &["import", "--platform=8.5.4"])
            .arg(&tree)
            .output()
            .unwrap()
    };
    let failure = import();
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("config reset"));
    refused(
        command(&db, &["apply", "--force", "--platform=8.5.4"])
            .output()
            .unwrap(),
    );
    assert!(before == common::files(&db));
    ok(&command(&db, &["reset"]).output().unwrap());
    assert!(
        FileDb::open(&db)
            .unwrap()
            .config_rows("CONFIGSAVE")
            .unwrap()
            .is_empty()
    );
    ok(&import());
    assert!(read(&db, ConfigHead::Main).pending);
}

fn create_classic_854(db: &Path, tree: &Path) {
    ok(&Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "infobase",
            "create",
            "--platform=8.5.4",
            "--locale=en_US",
            "--no-prompt",
        ])
        .arg(db_path(db))
        .arg(format!("--import={}", tree.display()))
        .args(["--apply", "--force"])
        .output()
        .unwrap());
}

#[test]
fn classic_80501_create_and_module_edit_apply_with_the_same_version() {
    use ibcmd_metadata_model::metadata_model::root::export::stored_shape_and_v79;
    use ibcmd_restructure::{brace::parse_row_strict, configuration_service::parse_root_plain};

    let dir = common::temp_dir("storage-854-classic-edit");
    let db = dir.join("ib");
    let tree = dir.join("source");
    for (name, bytes) in common::files(&fixtures().join("tiny-xml")) {
        let path = tree.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    create_classic_854(&db, &tree);
    let applied = tiny(&db);
    let owner = parse_root_plain(&applied["root"])
        .unwrap()
        .configuration_uuid;
    let descriptor = parse_row_strict(&applied[&owner]).unwrap();
    assert!(stored_shape_and_v79(&descriptor).unwrap().1);
    assert_eq!(
        applied["version"],
        b"\xef\xbb\xbf{\r\n{216,0,\r\n{80501,0}\r\n}\r\n}"
    );
    let module = tree.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
    let text = fs::read_to_string(&module).unwrap();
    assert!(text.contains("Возврат 42;"));
    fs::write(module, text.replace("Возврат 42;", "Возврат 43;")).unwrap();
    let report = dir.canonicalize().unwrap().join("import.json");
    ok(&command(&db, &["import", "--platform=8.5.4"])
        .arg("--report")
        .arg(&report)
        .arg(&tree)
        .output()
        .unwrap());
    let import: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(import["stage_mode"], "patch");
    assert_eq!(import["source_version"], "2.21");
    ok(&command(&db, &["apply", "--force", "--platform=8.5.4"])
        .output()
        .unwrap());
    let updated = tiny(&db);
    assert_eq!(updated[&owner], applied[&owner]);
    assert_eq!(updated["version"], applied["version"]);
    assert_ne!(updated["versions"], applied["versions"]);
}

#[test]
fn selected_older_owner_names_the_file_and_both_dialects_before_staging() {
    let dir = common::temp_dir("storage-854-selected-dialect");
    let db = dir.join("ib");
    let tree = fixtures().join("tiny-xml");
    create_classic_854(&db, &tree);
    let before = common::files(&db);
    let result = command(&db, &["import", "files", "--platform=8.5.4"])
        .arg("--base-dir")
        .arg(&tree)
        .arg("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl")
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    for expected in ["ФайловаяБазаПроверка.xml", "2.21", "2.22", "--platform"] {
        assert!(error.contains(expected), "{error}");
    }
    assert!(before == common::files(&db));
}

#[test]
fn earlier_configuration_version_edits_patch_the_v79_descriptor() {
    use ibcmd_metadata_model::metadata_model::root::export::{
        configuration_version_and_comment, stored_shape_and_v79,
    };
    use ibcmd_restructure::{brace::parse_row_strict, configuration_service::parse_root_plain};

    for (platform, dialect) in [("8.3.27", "2.20"), ("8.5.1", "2.21")] {
        let dir = common::temp_dir("storage-854-root-edit");
        let db = dir.join("ib");
        let (_source, tree) = export_empty(platform, "en");
        create_classic_854(&db, &tree);
        let before = tiny(&db);
        let owner = parse_root_plain(&before["root"])
            .unwrap()
            .configuration_uuid;
        let descriptor_version = |rows: &Values| {
            let descriptor = parse_row_strict(&rows[&owner]).unwrap();
            assert!(
                stored_shape_and_v79(&descriptor).unwrap().1,
                "XML {dialect}"
            );
            configuration_version_and_comment(&descriptor).unwrap().0
        };
        assert_eq!(descriptor_version(&before), "", "XML {dialect}");
        let root = tree.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        assert!(xml.contains("<Version/>"));
        fs::write(
            root,
            xml.replace("<Version/>", "<Version>1.2.3.4</Version>"),
        )
        .unwrap();
        let report = dir.canonicalize().unwrap().join("patch.json");
        ok(&command(&db, &["import", "--platform=8.5.4"])
            .arg("--report")
            .arg(&report)
            .arg(&tree)
            .output()
            .unwrap());
        let import: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(import["stage_mode"], "patch");
        assert_eq!(import["source_version"], dialect);
        // Export reads a complete CONFIGSAVE stage. Applying a changed descriptor
        // to an existing 8.5.4 base requires a separate structural publication.
        let staged = tiny_rows(&db, "CONFIGSAVE");
        assert_eq!(descriptor_version(&staged), "1.2.3.4", "XML {dialect}");
        assert_eq!(staged["version"], before["version"], "XML {dialect}");
        assert_eq!(tiny(&db), before, "XML {dialect}");
        let out = dir.join("export");
        ok(&command(&db, &["export", "--platform=8.5.4"])
            .arg(&out)
            .output()
            .unwrap());
        let exported = fs::read_to_string(out.join("Configuration.xml")).unwrap();
        assert!(
            exported.contains("<Version>1.2.3.4</Version>"),
            "XML {dialect}"
        );
    }
}

#[test]
fn repeated_import_keeps_the_first_marker_and_cf_replacement_is_refused() {
    let dir = common::temp_dir("storage-854-chain");
    let db = empty(&dir, "en");
    let (_source, tree) = export_empty("8.5.4", "en");
    let root = tree.join("Configuration.xml");
    let original = fs::read_to_string(&root).unwrap();
    let import = |name: &str| {
        let xml = original.replace(
            "<CompatibilityMode>Version8_5_4<",
            &format!("<CompatibilityMode>{name}<"),
        );
        fs::write(&root, xml).unwrap();
        ok(&command(&db, &["import", "--platform=8.5.4"])
            .arg(&tree)
            .output()
            .unwrap());
    };
    let saved = || {
        FileDb::open(&db)
            .unwrap()
            .config_rows("CONFIGSAVE")
            .unwrap()
    };
    let blob = || inflate_complete_row(&read(&db, ConfigHead::Main).rows["version"]).unwrap();
    let before = common::files(&db);
    fs::write(
        &root,
        original.replace(
            "<CompatibilityMode>Version8_5_4<",
            "<CompatibilityMode>Version8_1<",
        ),
    )
    .unwrap();
    let managed = command(&db, &["import", "--platform=8.5.4"])
        .arg(&tree)
        .output()
        .unwrap();
    assert!(!managed.status.success());
    assert!(String::from_utf8_lossy(&managed.stderr).contains("OrdinaryApplication"));
    assert!(before == common::files(&db));

    import("Version8_3_24");
    let first = saved();
    assert_eq!(first.len(), 1);
    assert_eq!(inflate_complete_row(&first[0].binary).unwrap(), b"\xef\xbb\xbf{\r\n{217,0,\r\n{80324,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}");
    assert_eq!(blob(), b"\xef\xbb\xbf{\r\n{216,0,\r\n{80324,0}\r\n}\r\n}");
    import("Version8_5_4");
    assert_eq!(saved(), first);
    let second = blob();
    assert_eq!(second, b"\xef\xbb\xbf{\r\n{217,0,\r\n{80504,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}");
    let archive = dir.join("current.cf");
    ok(&save(&db, &archive, false));
    import("Version8_5_2");
    assert_eq!(blob(), b"\xef\xbb\xbf{\r\n{216,0,\r\n{80502,0}\r\n}\r\n}");
    let before = common::files(&db);
    refused(
        command(&db, &["load", "--platform=8.5.4"])
            .arg(&archive)
            .output()
            .unwrap(),
    );
    assert!(before == common::files(&db));
    assert_eq!(saved(), first);
    assert_eq!(blob(), b"\xef\xbb\xbf{\r\n{216,0,\r\n{80502,0}\r\n}\r\n}");
    check_object_reset(&db);

    // A reset keeps the first marker. First apply must publish the current
    // blob and clear the retained marker in the same transaction.
    for name in ["DontUse", "Version8_3_24", "Version8_5_2"] {
        import(name);
        assert_eq!(saved(), first);
        let before = common::files(&db);
        refused(
            command(&db, &["apply", "--force", "--platform=8.5.4"])
                .output()
                .unwrap(),
        );
        assert!(before == common::files(&db));
    }
    import("Version8_5_1");
    assert_eq!(saved(), first);
    ok(&command(&db, &["apply", "--force", "--platform=8.5.4"])
        .output()
        .unwrap());
    let mut reader = FileDb::open(&db).unwrap();
    assert_eq!(
        reader.configuration_storage().unwrap(),
        ConfigStorage::Classic
    );
    assert!(reader.config_rows("CONFIGSAVE").unwrap().is_empty());
    let applied = reader.config_rows("CONFIG").unwrap();
    let version = applied
        .iter()
        .find(|row| row.file_name == "version")
        .unwrap();
    assert_eq!(
        inflate_complete_row(&version.binary).unwrap(),
        b"\xef\xbb\xbf{\r\n{216,0,\r\n{80501,0}\r\n}\r\n}"
    );
    let refs = reader.rows(REFS).unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0][0], Cell::String("main:head".into()));
}

#[test]
fn mode_change_ignores_complete_obsolete_tables() {
    let dir = common::temp_dir("storage-854-migration");
    let db = empty(&dir, "en");
    let applied = modern();
    let generation = install(&db, &applied, true, false);
    let export_modern = |name: &str| {
        let out = dir.join(name);
        ok(&command(&db, &["export", "--platform=8.5.4"])
            .arg(&out)
            .output()
            .unwrap());
        out
    };
    let clean = export_modern("clean");
    let donor = infobase(&dir, "tiny");
    let stale = FileDb::open(&donor).unwrap().config_rows("CONFIG").unwrap();
    let mut config = stale.clone();
    let marker = FileDb::open(&db)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap()
        .remove(0);
    *config
        .iter_mut()
        .find(|r| r.file_name == "version")
        .unwrap() = marker;
    open_for_write(&db)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "CONFIG",
                rows: &config,
            },
            Mutation::Config {
                table: "CONFIGSAVE",
                rows: &stale,
            },
        ])
        .unwrap();
    assert_generation(&db, &generation.config);
    assert!(!read(&db, ConfigHead::Main).pending);
    assert_values(&applied, &read(&db, ConfigHead::Main).rows);
    assert_editor_view(&db, "8.5.4", 0);
    assert_same_tree(&clean, &export_modern("migrated"), &[]);

    // A missing object must never cause a retry against a complete stale copy.
    let mut writer = open_for_write(&db).unwrap();
    let mut blobs = writer.rows(BLOBS).unwrap();
    blobs.retain(|row| row[0] != Cell::Binary(generation.objects.clone()));
    writer
        .mutate(&[Mutation::Rows {
            table: BLOBS,
            rows: &blobs,
        }])
        .unwrap();
    let rejected = dir.join("rejected");
    assert!(!export(&db, &rejected).status.success());
    assert!(!rejected.exists());
}

fn damage_blob(row: &mut Row, fault: &str) {
    match fault {
        "TYPE" => row[1] = Cell::Number("2".into()),
        "UNPACKED" => row[2] = Cell::Number("5".into()),
        "PACKED" => row[3] = Cell::Number("5".into()),
        "NULL" => row[4] = Cell::Null,
        _ => {
            let Cell::Binary(data) = &mut row[4] else {
                panic!()
            };
            match fault {
                "truncated" => {
                    data.pop();
                }
                "trailing" => data.push(0),
                "zlib" => data[0] = 0,
                "SHA-1" | "header" => {
                    let mut raw = Vec::new();
                    flate2::read::ZlibDecoder::new(data.as_slice())
                        .read_to_end(&mut raw)
                        .unwrap();
                    if fault == "SHA-1" {
                        *raw.last_mut().unwrap() ^= 1;
                    } else {
                        raw[0] = b'x';
                    }
                    let mut writer = ZlibEncoder::new(Vec::new(), Compression::default());
                    writer.write_all(&raw).unwrap();
                    *data = writer.finish().unwrap();
                }
                _ => panic!("unexpected fault {fault}"),
            }
            let length = data.len().to_string();
            row[3] = Cell::Number(length);
        }
    }
}

#[test]
fn malformed_trees_and_commit_fail_even_with_correct_object_hashes() {
    let dir = common::temp_dir("storage-854-layout");
    let values = tiny(&infobase(&dir, "tiny"));
    for (part, fault, expected) in [
        ("versions", "padding", "invalid version"),
        ("versions", "invalid retired name", "invalid version"),
        ("versions", "missing", "missing version"),
        ("objects", "mode", "invalid tree mode"),
        ("objects", "duplicate", "duplicate tree entry"),
        ("config", "unknown", "unrecognized config"),
        ("commit", "trailer", "commit trailer"),
    ] {
        let case = common::temp_dir("storage-854-layout-fault");
        let db = empty(&case, "en");
        install_variant(&db, &values, false, true, |name, bytes| {
            if name == part {
                match fault {
                    "padding" => *bytes.last_mut().unwrap() = 1,
                    "invalid retired name" => link(bytes, "100600", "unknown", &[0; 20]),
                    "missing" => bytes.clear(),
                    "mode" => bytes[0] = b'9',
                    "duplicate" => bytes.extend_from_within(..),
                    "unknown" => link(bytes, "40000", "unknown", &[1; 20]),
                    "trailer" => bytes.push(b'x'),
                    _ => unreachable!(),
                }
            }
        });
        let error = FileDb::open(&db)
            .unwrap()
            .object_configuration(ConfigHead::Main)
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{fault}: {error}");
    }
}

#[test]
fn complete_multi_page_external_is_checked_even_when_discarded() {
    let dir = common::temp_dir("storage-854-pages");
    let mut values = tiny(&infobase(&dir, "tiny"));
    let name = values.keys().find(|n| n.contains('.')).unwrap().clone();
    let mut body = Vec::new();
    for n in 0..8192u32 {
        body.extend_from_slice(&Sha1::digest(n.to_le_bytes()));
    }
    values.insert(name, body);
    let db = empty(&dir, "en");
    let generation = install(&db, &values, false, true);
    assert_values(&values, &read(&db, ConfigHead::Main).rows);
    let mut writer = open_for_write(&db).unwrap();
    let mut blobs = writer.rows(BLOBS).unwrap();
    let row = blobs
        .iter_mut()
        .find(|row| row[0] == Cell::Binary(generation.module.clone()))
        .unwrap();
    damage_blob(row, "truncated");
    writer
        .mutate(&[Mutation::Rows {
            table: BLOBS,
            rows: &blobs,
        }])
        .unwrap();
    let mut db = FileDb::open(&db).unwrap();
    // Status counts names without opening the damaged external file.
    assert_eq!(db.object_pending().unwrap(), Some((true, values.len())));
    assert!(db.object_configuration(ConfigHead::Main).is_err());
    assert!(db.object_configuration(ConfigHead::Database).is_err());
}

#[test]
fn corrupt_generation_fails_before_publication() {
    let dir = common::temp_dir("storage-854-damage");
    let values = tiny(&infobase(&dir, "tiny"));
    for (table, fault, expected) in [
        (BLOBS, "missing module", "config/externals/"),
        (BLOBS, "missing objects", "config/objects"),
        (BLOBS, "missing config", "config"),
        (BLOBS, "missing root", "main:head"),
        (BLOBS, "missing commit", "main:head"),
        (BLOBS, "SHA-1", "SHA-1"),
        (BLOBS, "TYPE", "TYPE"),
        (BLOBS, "PACKED", "PACKED"),
        (BLOBS, "UNPACKED", "UNPACKED"),
        (BLOBS, "NULL", "NULL"),
        (BLOBS, "zlib", "zlib"),
        (BLOBS, "truncated", "zlib"),
        (BLOBS, "trailing", "trailing"),
        (BLOBS, "header", "header"),
        (REFS, "main:head", "main:head"),
        (REFS, "db:head", "db:head"),
        (REFS, "unknown", "main:head"),
        (GENERATIONS, "missing", GENERATIONS),
        (GENERATIONS, "GENID", "GENID"),
        (GENERATIONS, "PARENTID", "PARENTID"),
        (
            GENERATIONS,
            "zero parent",
            "commit parent with zero PARENTID",
        ),
        (GENERATIONS, "missing prior", "missing row for PARENTID"),
        (GENERATIONS, "KIND", "KIND"),
    ] {
        let case = common::temp_dir("storage-854-fault");
        let db = empty(&case, "en");
        let generation = if fault == "zero parent" {
            install(&db, &modern(), true, false)
        } else {
            install(&db, &values, false, true)
        };
        let mut writer = open_for_write(&db).unwrap();
        let mut rows = writer.rows(table).unwrap();
        match table {
            BLOBS => {
                let oid = match fault {
                    "missing objects" => generation.objects,
                    "missing config" => generation.config,
                    "missing root" => generation.root,
                    "missing commit" => generation.commit,
                    _ => generation.module,
                };
                let index = rows
                    .iter()
                    .position(|row| row[0] == Cell::Binary(oid.clone()))
                    .unwrap();
                if fault.starts_with("missing") {
                    rows.remove(index);
                } else {
                    damage_blob(&mut rows[index], fault);
                }
            }
            REFS if fault == "unknown" => {
                rows.iter_mut()
                    .find(|r| r[0] == Cell::String("main:head".into()))
                    .unwrap()[1] = Cell::Binary(vec![9; 20]);
            }
            REFS => rows.retain(|row| row[0] != Cell::String(fault.into())),
            GENERATIONS => {
                let index = rows
                    .iter()
                    .position(|r| r[3] == Cell::Binary(generation.commit.clone()))
                    .unwrap();
                match fault {
                    "missing" => {
                        rows.remove(index);
                    }
                    "zero parent" => rows[index][1] = Cell::Binary(vec![0; 20]),
                    "missing prior" => {
                        let parent = rows[index][1].clone();
                        rows.retain(|row| row[0] != parent);
                    }
                    "GENID" => rows[index][0] = Cell::Binary(vec![9; 20]),
                    "PARENTID" => rows[index][1] = Cell::Binary(vec![9; 20]),
                    "KIND" => rows[index][2] = Cell::Number("3".into()),
                    _ => unreachable!(),
                }
            }
            _ => unreachable!(),
        }
        writer
            .mutate(&[Mutation::Rows { table, rows: &rows }])
            .unwrap();
        let error = FileDb::open(&db)
            .unwrap()
            .object_configuration(ConfigHead::Main)
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{fault}: {error}");
        if table == BLOBS {
            let detail = error.to_string();
            assert!(detail.contains(BLOBS), "{fault}: {detail}");
            if fault == "NULL" {
                assert!(detail.contains("row "), "{detail}");
            } else {
                assert!(detail.contains("OID "), "{detail}");
            }
        }
        let out = case.join("xml");
        assert!(!export(&db, &out).status.success(), "{fault}");
        assert!(!out.exists(), "{fault}");
        if fault == "SHA-1" || fault == "missing module" {
            assert!(!command(&db, &["check"]).output().unwrap().status.success());
            assert!(
                !command(&db, &["generation-id"])
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        }
    }
}
