//! `--base` and `--sync` of the configuration export (Untru/ibcmd-rs#362),
//! offline: the rows of a fixture's `.cf` are laid out as the Config table's
//! `<FileName>__part0.bin` files and exported by `mssql-dump-config
//! --rows-dir`, the export path `infobase config export` takes.
//!
//! The acceptance check is always a full export of the same rows: what an
//! incremental export writes is byte for byte what the full export writes,
//! and a folder updated with `--sync` ends as the full export.

use crate::common;

mod locking;
pub(super) mod properties;

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::Value;

/// Files no comparison looks at: `manifest.json` is the research command's
/// own report of the rows it converted, beside the tree.
const NOT_THE_TREE: &[&str] = &["manifest.json"];

/// Standard Base64 (the `.cf.b64` fixtures of `tests/fixtures/native-evidence`).
fn decode_base64(text: &str) -> Vec<u8> {
    let mut output = Vec::new();
    let (mut buffer, mut bits) = (0_u32, 0_u8);
    for byte in text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace() && *byte != b'=')
    {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("invalid Base64 byte 0x{byte:02x}"),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    output
}

/// The rows of a `.cf` (or a `.cf.b64`) as `mssql-dump-config --rows-dir`
/// reads them: a CF entry's payload is the row's BinaryData (raw deflate).
pub(super) fn rows_of(cf: &Path, dir: &Path) {
    let bytes = if cf.extension().is_some_and(|extension| extension == "b64") {
        decode_base64(&fs::read_to_string(cf).unwrap())
    } else {
        fs::read(cf).unwrap()
    };
    let length = bytes.len() as u64;
    let archive = ibcmd_cf::archive::decode_packed_archive(
        std::io::Cursor::new(bytes),
        ibcmd_core::limits::ResourceLimits::for_input_bytes(length),
        ibcmd_core::artifact::StorageProfileId::parse("storage:cf-cli").unwrap(),
    )
    .unwrap();
    fs::create_dir_all(dir).unwrap();
    for entry in archive.entries() {
        fs::write(
            dir.join(format!("{}__part0.bin", entry.name())),
            entry.payload(),
        )
        .unwrap();
    }
}

pub(super) fn run_dump(rows: &Path, out: &Path, extra: &[&OsStr]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["mssql-dump-config", "--rows-dir"])
        .arg(rows)
        .args([
            "--extract-metadata-xml",
            "--extract-module-text",
            "--no-binary-rows",
            "--platform",
            "8.3.27",
            "-o",
        ])
        .arg(out)
        .args(extra)
        .output()
        .unwrap()
}

/// `mssql-dump-config --rows-dir <rows> -o <out> <extra>`: its report.
fn dump(rows: &Path, out: &Path, extra: &[&OsStr]) -> Value {
    let output = run_dump(rows, out, extra);
    assert!(
        output.status.success(),
        "{extra:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn streamed_and_sync_exports_warn_about_unknown_uncounted_rows() {
    use ibcmd_cf::payload::{PayloadEncoding, decode_payload, encode_payload};
    use ibcmd_core::limits::ResourceLimits;

    let temp = common::temp_dir("streamed-unknown");
    let rows = temp.join("rows");
    rows_of(&fixture(HOME_PAGE), &rows);
    let id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.0";
    dump(&rows, &temp.join("sync"), &[]);
    let versions = rows.join("versions__part0.bin");
    let encoding = PayloadEncoding::RawDeflate;
    let pack = |bytes: &[u8]| encode_payload(encoding, bytes, ResourceLimits::default()).unwrap();
    let data = decode_payload(
        encoding,
        &fs::read(&versions).unwrap(),
        ResourceLimits::default(),
    )
    .unwrap();
    // A native uncounted tail is checked for membership but has no XML name.
    let prefix = std::str::from_utf8(data.bytes())
        .unwrap()
        .trim_end()
        .strip_suffix('}')
        .unwrap();
    let text = format!(r#"{prefix},"{id}",11111111-1111-4111-8111-111111111111}}"#);
    fs::write(versions, pack(text.as_bytes())).unwrap();
    fs::write(rows.join(format!("{id}__part0.bin")), pack(b"unknown")).unwrap();

    let base = temp.join("sync/ConfigDumpInfo.xml");
    for (name, flags) in [
        ("full", vec![]),
        (
            "sync",
            vec![OsStr::new("--base"), base.as_os_str(), OsStr::new("--sync")],
        ),
    ] {
        let tree = temp.join(name);
        let output = run_dump(&rows, &tree, &flags);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() && stderr.contains(id), "{stderr}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            report["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|warning| {
                    let warning = warning.as_str().unwrap();
                    warning.contains(id) && warning.contains("unknown_storage_row")
                })
        );
        assert!(tree.join("Configuration.xml").is_file());
        assert!(!config_dump_info(&tree).contains(id));
    }
}

#[test]
fn a_missing_subsystem_interface_blocks_streamed_overwrite_and_sync() -> anyhow::Result<()> {
    use ibcmd_metadata_model::metadata_model::root::versions_row;
    use ibcmd_module_blob::deflate_raw;

    let temp = common::temp_dir("streamed-missing-body");
    reference_archives(&temp)?;
    let rows = temp.join("rows");
    rows_of(&temp.join("initial.cf"), &rows);
    let out = temp.join("tree");
    dump(&rows, &out, &[]);
    let before = common::files(&out);
    let owner = entries(&config_dump_info(&out))
        .into_iter()
        .find(|(name, _)| name == "Subsystem.Section")
        .unwrap()
        .1;
    let id = format!("{owner}.1");
    let help = format!("{owner}.0");
    for body in [&id, &help] {
        fs::write(
            rows.join(format!("{body}__part0.bin")),
            deflate_raw(b"{8,0}")?,
        )?;
    }
    let names = common::files(&rows)
        .into_keys()
        .filter_map(|path| path.strip_suffix("__part0.bin").map(str::to_owned))
        .filter(|name| name != "versions")
        .collect::<Vec<_>>();
    let versions = versions_row(&names, || uuid::Uuid::new_v4().to_string());
    fs::write(rows.join("versions__part0.bin"), deflate_raw(&versions)?)?;
    let base = out.join("ConfigDumpInfo.xml");
    for flags in [
        vec![OsStr::new("--overwrite")],
        vec![OsStr::new("--base"), base.as_os_str(), OsStr::new("--sync")],
    ] {
        let output = run_dump(&rows, &out, &flags);
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{flags:?}");
        for token in [
            id.as_str(),
            "Ext/CommandInterface.xml",
            help.as_str(),
            "Ext/Help.xml",
            "kind=Subsystem",
        ] {
            assert!(error.contains(token), "{error}");
        }
        assert_eq!(common::files(&out), before);
    }
    // Missing files remain fatal even without an optional strict gate.
    let fresh = temp.join("diagnostics");
    let output = run_dump(
        &rows,
        &fresh,
        &["--collect-all-source-asset-diagnostics".as_ref()],
    );
    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&fs::read(fresh.join("manifest.json"))?)?;
    let failed = report["tables"][0]["failed_rows"].as_array().unwrap();
    for body in [&id, &help] {
        assert!(failed.iter().any(|row| row["file_name"] == body.as_str()));
    }

    // The same routes with the two native stubs can advance the checkpoint.
    for (body, text) in [(&id, "\u{feff}{7,0,0,0,0,0,0}"), (&help, "\u{feff}{5,0,0}")] {
        fs::write(
            rows.join(format!("{body}__part0.bin")),
            deflate_raw(text.as_bytes())?,
        )?;
    }
    dump(
        &rows,
        &out,
        &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    );
    let info = config_dump_info(&out);
    for role in ["Help", "CommandInterface"] {
        assert!(
            info.contains(&format!("Subsystem.Section.{role}")),
            "{info}"
        );
        assert!(
            !out.join(format!("Subsystems/Section/Ext/{role}.xml"))
                .exists()
        );
    }
    Ok(())
}

fn candidate_manifest(dir: &Path, output: &std::process::Output) -> Value {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let candidate = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".ibcmd-diagnostics-")
        })
        .unwrap_or_else(|| panic!("missing candidate manifest: {stderr}"))
        .join("manifest.json");
    assert!(stderr.contains("Candidate manifest"), "{stderr}");
    serde_json::from_slice(&fs::read(candidate).unwrap()).unwrap()
}

#[test]
fn incremental_diagnostics_report_withheld_xml_and_preserve_the_previous_tree() {
    let temp = common::temp_dir("incremental-diagnostics");
    let rows = temp.join("rows");
    rows_of(&fixture("external/export_notes/withheld_form.cf"), &rows);
    let previous = exported(HOME_PAGE, "diagnostic-base");
    let base = previous.full.join("ConfigDumpInfo.xml");
    let collect = OsStr::new("--collect-all-source-asset-diagnostics");
    for (name, flags) in [
        (
            "patch",
            vec![collect, OsStr::new("--base"), base.as_os_str()],
        ),
        ("sync", vec![collect, OsStr::new("--sync")]),
        (
            "both",
            vec![
                collect,
                OsStr::new("--base"),
                base.as_os_str(),
                OsStr::new("--sync"),
            ],
        ),
    ] {
        let dir = temp.join(name);
        let out = dir.join("tree");
        fs::create_dir_all(&out).unwrap();
        if name != "patch" {
            copy_tree(&previous.full, &out);
            put(&out, "manifest.json", "previous manifest");
        }
        let before = common::files(&out);
        let output = run_dump(&rows, &out, &flags);
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{name}");
        assert!(error.contains("Form.xml withheld"), "{name}: {error}");
        let report = if name == "patch" {
            assert_eq!(common::files(&out).len(), 1);
            serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap()
        } else {
            assert_eq!(common::files(&out), before);
            candidate_manifest(&dir, &output)
        };
        let failures = report["tables"][0]["failed_rows"].as_array().unwrap();
        assert!(failures.iter().any(|row| {
            row["file_name"] == "5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21.0"
                && row["message"].as_str().unwrap().contains("choice_list")
        }));
    }
}

#[test]
fn collect_all_reports_the_withheld_form_before_refusing_publication() {
    let temp = common::temp_dir("streamed-collect-all");
    let rows = temp.join("rows");
    rows_of(&fixture("external/export_notes/withheld_form.cf"), &rows);
    for existing in [false, true] {
        let out = temp.join(if existing { "previous" } else { "fresh" });
        if existing {
            put(&out, "manifest.json", "previous manifest");
            put(&out, "Configuration.xml", "previous tree");
        }
        let before = common::files(&out);
        let output = run_dump(
            &rows,
            &out,
            &[
                "--overwrite".as_ref(),
                "--inflate".as_ref(),
                "--require-complete-source-assets".as_ref(),
                "--collect-all-source-asset-diagnostics".as_ref(),
            ],
        );
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(
            error.contains("strict full source asset check failed"),
            "{error}"
        );
        assert!(error.contains("Form.xml withheld"), "{error}");
        let report = if existing {
            assert_eq!(common::files(&out), before);
            candidate_manifest(&temp, &output)
        } else {
            serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap()
        };
        let table = &report["tables"][0];
        assert!(table["metadata_root_inventory"]["entries"].is_array());
        let failures = table["failed_rows"].as_array().unwrap();
        assert!(failures.iter().any(|row| {
            let message = row["message"].as_str().unwrap();
            message.contains("Form.xml withheld") && message.contains("choice_list")
        }));
        assert!(
            report["source_assets"]["affected_assets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["code"].as_str().unwrap().contains("choice_list"))
        );
    }
}

#[test]
fn unreadable_form_cannot_seed_a_sync_inventory() {
    let temp = common::temp_dir("unreadable-form");
    let rows = temp.join("rows");
    rows_of(&fixture("external/export_notes/wrong_kind.cf"), &rows);
    let out = temp.join("tree");
    let output = run_dump(&rows, &out, &[]);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        error.contains("kind=CommonForm") && error.contains("not written"),
        "{error}"
    );
    assert!(!out.join("ConfigDumpInfo.xml").exists());
}

#[test]
fn withheld_xml_blocks_publication_even_when_the_module_was_written() {
    let temp = common::temp_dir("streamed-withheld-xml");
    let rows = temp.join("rows");
    rows_of(&fixture("external/export_notes/withheld_form.cf"), &rows);
    let out = temp.join("tree");
    put(&out, "keep", "original");
    let before = common::files(&out);
    let output = run_dump(&rows, &out, &[OsStr::new("--overwrite")]);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        error.contains("Form.xml withheld") && error.contains("choice_list"),
        "{error}"
    );
    assert_eq!(common::files(&out), before);
}

#[test]
fn eds_inline_children_have_native_config_dump_info_names() {
    let temp = common::temp_dir("eds-config-dump-info");
    let rows = temp.join("rows");
    let out = temp.join("out");
    rows_of(&fixture("eds-matrix/configuration.cf"), &rows);
    dump(&rows, &out, &[]);
    let xml = config_dump_info(&out);
    assert!(!xml.contains("02e16f33-60de-4fa4-a0a0-9550743d13ee"));
    assert!(!xml.contains("38445275-c44f-4653-85a0-c7488ac3c6bd"));
    for name in [
        "Function.Функция1",
        "DimensionTable.ТаблицаИзмерения1.Field.Поле1",
        "Table.Таблица1.Field.Поле1",
    ] {
        assert!(xml.contains(&format!("{name}\" id=")), "missing {name}");
    }
}

#[test]
fn strict_model_export_reports_http_service_fallback() {
    let temp = common::temp_dir("strict-model-fallback");
    let rows = temp.join("rows");
    rows_of(&fixture("eds-matrix/configuration.cf"), &rows);
    let out = temp.join("strict");
    assert_service_refused(&rows, &out, &[]);
    assert!(common::files(&out).is_empty());
}

fn assert_service_refused(rows: &Path, out: &Path, extra: &[&str]) {
    let row = rows.join("839141d0-9eb6-4c48-a445-9d5a2d58f77e__part0.bin");
    let mut decoded = String::new();
    std::io::Read::read_to_string(
        &mut flate2::read::DeflateDecoder::new(fs::File::open(&row).unwrap()),
        &mut decoded,
    )
    .unwrap();
    let invalid = decoded.replacen(",1000,", ",1001,", 1);
    assert_ne!(invalid, decoded);
    let mut encoded =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoded, invalid.as_bytes()).unwrap();
    fs::write(row, encoded.finish().unwrap()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("IBCMD_RS_FAIL_ON_MODEL_FALLBACK", "1")
        .env_remove("IBCMD_RS_LEGACY_EXPORT")
        .env_remove("IBCMD_RS_MODEL_EXPORT")
        .args(["mssql-dump-config", "--rows-dir"])
        .arg(rows)
        .args(extra)
        .args([
            "--model-export",
            "--extract-metadata-xml",
            "--no-binary-rows",
            "--source-version",
            "2.21",
            "-o",
        ])
        .arg(out)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    // The invalid row cannot supply a child name. Root preflight must
    // retain the model's row diagnostic even though no batches run.
    assert!(stderr.contains("Configuration.xml not written"), "{stderr}");
    assert!(stderr.contains("metadata model refused"), "{stderr}");
    assert!(
        stderr.contains("839141d0-9eb6-4c48-a445-9d5a2d58f77e: code 1001 is not mapped"),
        "{stderr}"
    );
    assert!(
        !stderr.contains("the legacy converter writes it"),
        "{stderr}"
    );
}

#[test]
fn streamed_overwrite_names_a_file_in_place_of_the_output_directory() {
    let temp = common::temp_dir("streamed-output-file");
    let rows = temp.join("rows");
    fs::create_dir_all(&rows).unwrap();
    let file = temp.join("previous.xml");
    fs::write(&file, b"previous").unwrap();
    let run = run_dump(&rows, &file, &[OsStr::new("--overwrite")]);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success(), "{stderr}");
    assert!(stderr.contains("not a directory"), "{stderr}");
    assert!(stderr.contains(&file.display().to_string()), "{stderr}");
    assert_eq!(fs::read(file).unwrap(), b"previous");
}

#[test]
fn a_late_flowchart_failure_preserves_streamed_and_cf_overwrites() {
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};

    let Exported { rows, full } = exported("v010_scheme/flowchart-filled-control.cf", "late-row");
    fs::write(full.join("notes.bin"), [0, 255, 42]).unwrap();
    let before = common::files(&full);
    // Flowchart values are decoded by the asset writer after root preflight.
    let id = "ae5d11d4-ed34-4889-9052-f5f181d2b13a.7";
    replace_in_row(&rows, id, r#"{"S","CHECK_4827"}"#, r#"{"X","BAD"}"#);
    let streamed = run_dump(&rows, &full, &[OsStr::new("--overwrite")]);
    let stderr = String::from_utf8_lossy(&streamed.stderr);
    assert!(!streamed.status.success(), "{stderr}");
    assert!(stderr.contains("Flowchart.xml"), "{stderr}");
    assert!(stderr.contains(id), "{stderr}");
    assert!(stderr.contains("previous export was kept"), "{stderr}");
    assert!(stderr.contains("empty directory"), "{stderr}");
    assert_eq!(common::files(&full), before);

    let input = common::temp_file("late-row", "cf");
    let entries = common::files(&rows)
        .into_iter()
        .map(|(name, data)| {
            Format15Element::named(name.strip_suffix("__part0.bin").unwrap(), Some(data))
        })
        .collect();
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    let run = common::export(&input, &full);
    assert_eq!(run.status.code(), Some(2), "{run:?}");
    assert_eq!(common::files(&full), before);
    let report: Value = serde_json::from_slice(&run.stderr).unwrap();
    assert_eq!(report["errors"][0]["code"], "entry_export_failed");
    let message = report["errors"][0]["message"].as_str().unwrap();
    assert!(message.contains(id), "{message}");

    // A different set of object IDs forces a full update. Only the body
    // fails, so the update must keep its own error code and the old index.
    let scratch = common::Scratch::new("late-row-update");
    let base = scratch.join("base.cf");
    let tree = scratch.join("tree");
    let bytes = decode_base64(&fs::read_to_string(fixture(COMMAND_FIXTURE)).unwrap());
    fs::write(&base, bytes).unwrap();
    let export = |source: &Path, flag: &str| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(source)
            .arg(&tree)
            .args(["--source-version", "2.20", flag])
            .output()
            .unwrap()
    };
    let initial = export(&base, "--index");
    assert!(initial.status.success(), "{initial:?}");
    let indexed = common::files(&tree);
    assert!(indexed.contains_key(".ibcmd/index.tsv"));
    let refused = export(&input, "--update");
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    let report: Value = serde_json::from_slice(&refused.stderr).unwrap();
    assert_eq!(report["update"]["mode"], "full", "{report}");
    assert_eq!(report["errors"][0]["code"], "update_failed", "{report}");
    let reason = report["errors"][0]["message"].as_str().unwrap();
    assert!(reason.contains(id), "{reason}");
    assert_eq!(common::files(&tree), indexed);

    replace_in_row(&rows, id, r#"{"X","BAD"}"#, r#"{"S","CHECK_4827"}"#);
    dump(&rows, &full, &[OsStr::new("--overwrite")]);
    assert!(!full.join("notes.bin").exists());
    assert!(full.join("Configuration.xml").is_file());
    assert!(full.join("manifest.json").is_file());
}

#[test]
fn refused_sync_preserves_the_inventory_and_all_data_files() {
    let temp = common::temp_dir("sync-refused-service");
    let rows = temp.join("rows");
    let out = temp.join("tree");
    rows_of(&fixture("eds-matrix/configuration.cf"), &rows);
    dump(&rows, &out, &[]);
    assert!(out.join("ConfigDumpInfo.xml").is_file());
    fs::write(out.join("Configuration.xml"), b"local edit").unwrap();
    let before = common::files(&out);
    assert_service_refused(&rows, &out, &["--extract-module-text", "--sync"]);
    assert_eq!(common::files(&out), before);
}

fn base_arg(path: &Path) -> Vec<&OsStr> {
    vec!["--base".as_ref(), path.as_os_str()]
}

/// The tree's files, `manifest.json` aside.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = common::files(root);
    files.retain(|path, _| !NOT_THE_TREE.contains(&path.as_str()));
    files
}

fn copy_tree(from: &Path, to: &Path) {
    for (path, bytes) in common::files(from) {
        let target = to.join(&path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
}

fn put(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A fixture's rows and their full export.
struct Exported {
    rows: common::Scratch,
    full: common::Scratch,
}

/// A fixture by its path under `tests/fixtures`.
fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(path)
}

fn exported(path: &str, tag: &str) -> Exported {
    let rows = common::temp_dir(&format!("{tag}-rows"));
    rows_of(&fixture(path), &rows);
    let full = common::temp_dir(&format!("{tag}-full"));
    let report = dump(&rows, &full, &[]);
    assert!(report.get("incremental").is_none(), "{report}");
    assert!(full.join("ConfigDumpInfo.xml").is_file(), "{path}");
    Exported { rows, full }
}

fn config_dump_info(root: &Path) -> String {
    String::from_utf8(fs::read(root.join("ConfigDumpInfo.xml")).unwrap()).unwrap()
}

/// `(name, id)` of every row of a ConfigDumpInfo.xml (its top-level entries:
/// the lines with a configVersion).
fn entries(text: &str) -> Vec<(String, String)> {
    let attribute = |line: &str, name: &str| {
        let marker = format!(" {name}=\"");
        let start = line.find(&marker)? + marker.len();
        let end = start + line[start..].find('"')?;
        Some(line[start..end].to_owned())
    };
    text.lines()
        .filter(|line| line.contains(" configVersion=\""))
        .map(|line| {
            (
                attribute(line, "name").unwrap(),
                attribute(line, "id").unwrap(),
            )
        })
        .collect()
}

/// The ConfigDumpInfo.xml `text` with the configVersion of the row `id`
/// moved: the base of a configuration where that row changed.
fn with_version_moved(text: &str, id: &str) -> String {
    text.lines()
        .map(|line| {
            if line.contains(&format!(" id=\"{id}\" ")) {
                let at = line.find(" configVersion=\"").unwrap() + " configVersion=\"".len();
                let mut line = line.to_owned();
                let moved = if &line[at..at + 1] == "0" { "1" } else { "0" };
                line.replace_range(at..at + 1, moved);
                line
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Configurations of the fixtures (paths under `tests/fixtures`).
const FIXTURES: &[&str] = &[
    // two common forms with modules, the home page, the interface
    "external/home_page/two_equal/input.cf",
    // a constant, a defined type, an exchange plan, a session parameter
    "external/upgrade/exchange_plan/current.cf",
    // a role and its rights
    "external/role_rights/new_true_emt_false/input.cf",
    // the platform's own .cf: catalogs with object modules and list forms, a
    // report with its modules and a data composition schema template
    "native-evidence/8.3.27.2214/dcs-form-list-settings-server-state/configuration.cf.b64",
    // the platform's own .cf: a task
    "native-evidence/8.3.27.2214/task-basic/configuration.cf.b64",
];

/// The fixture most cases below update.
const HOME_PAGE: &str = "external/home_page/two_equal/input.cf";

#[test]
fn nothing_changed_writes_config_dump_info_alone() {
    for (index, fixture) in FIXTURES.iter().enumerate() {
        let tag = format!("base-sync-same-{index}");
        let exported = exported(fixture, &tag);
        let base = common::temp_file(&format!("{tag}-base"), "xml");
        fs::copy(exported.full.join("ConfigDumpInfo.xml"), &base).unwrap();

        // into an empty folder: ConfigDumpInfo.xml alone, the full export's
        let out = common::temp_dir(&format!("{tag}-out"));
        let report = dump(&exported.rows, &out, &base_arg(&base));
        let incremental = &report["incremental"];
        assert_eq!(incremental["mode"], "incremental", "{fixture}: {report}");
        assert_eq!(incremental["changed_entries"], 0, "{fixture}: {report}");
        assert_eq!(
            incremental["unchanged_entries"].as_u64().unwrap() as usize,
            entries(&config_dump_info(&exported.full)).len(),
            "{fixture}: {report}"
        );
        assert_eq!(incremental["written_files"], 1, "{fixture}: {report}");
        assert_eq!(
            tree(&out).keys().collect::<Vec<_>>(),
            vec!["ConfigDumpInfo.xml"],
            "{fixture}"
        );
        assert_eq!(
            fs::read(out.join("ConfigDumpInfo.xml")).unwrap(),
            fs::read(exported.full.join("ConfigDumpInfo.xml")).unwrap(),
            "{fixture}"
        );

        // over the full export itself, with --sync: nothing moves
        let again = common::temp_dir(&format!("{tag}-again"));
        copy_tree(&exported.full, &again);
        let report = dump(
            &exported.rows,
            &again,
            &[
                "--base".as_ref(),
                again.join("ConfigDumpInfo.xml").as_os_str(),
                "--sync".as_ref(),
            ],
        );
        assert_eq!(
            report["incremental"]["removed_files"],
            serde_json::json!([]),
            "{fixture}: {report}"
        );
        assert_eq!(tree(&again), tree(&exported.full), "{fixture}");
    }
}

#[test]
fn a_changed_row_writes_its_own_files_and_no_other() {
    for (index, fixture) in FIXTURES.iter().enumerate() {
        let tag = format!("base-sync-row-{index}");
        let exported = exported(fixture, &tag);
        let full = tree(&exported.full);
        let info = config_dump_info(&exported.full);
        let mut owners = BTreeMap::<String, String>::new();
        let mut written_by = BTreeMap::<String, BTreeSet<String>>::new();
        for (name, id) in entries(&info) {
            let base = common::temp_file(&format!("{tag}-base"), "xml");
            fs::write(&base, with_version_moved(&info, &id)).unwrap();
            let out = common::temp_dir(&format!("{tag}-out"));
            let report = dump(&exported.rows, &out, &base_arg(&base));
            assert_eq!(
                report["incremental"]["changed_entries"], 1,
                "{fixture} {name}: {report}"
            );
            let written = tree(&out);
            // the full export's bytes, its ConfigDumpInfo.xml among them
            for (path, bytes) in &written {
                assert_eq!(Some(bytes), full.get(path), "{fixture} {name}: {path}");
            }
            assert!(written.contains_key("ConfigDumpInfo.xml"));
            let own = written
                .into_keys()
                .filter(|path| path != "ConfigDumpInfo.xml")
                .collect::<BTreeSet<_>>();
            for path in &own {
                if let Some(other) = owners.insert(path.clone(), name.clone()) {
                    panic!("{fixture}: {path} is written by {other} and by {name}");
                }
            }
            written_by.insert(name, own);
        }
        // every file of the full export is written by exactly one row
        let every = full
            .keys()
            .filter(|path| *path != "ConfigDumpInfo.xml")
            .cloned()
            .collect::<BTreeSet<_>>();
        assert_eq!(
            owners.keys().cloned().collect::<BTreeSet<_>>(),
            every,
            "{fixture}: {written_by:?}"
        );
        // and the row is the entry the file's path names
        for (name, expected) in [
            ("Configuration.БазаТест", vec!["Configuration.xml"]),
            ("Language.Русский", vec!["Languages/Русский.xml"]),
            (
                "Configuration.БазаТест.ClientApplicationInterface",
                vec!["Ext/ClientApplicationInterface.xml"],
            ),
            (
                "CommonForm.ФормаСлева.Form",
                vec![
                    "CommonForms/ФормаСлева/Ext/Form.xml",
                    "CommonForms/ФормаСлева/Ext/Form/Module.bsl",
                ],
            ),
            (
                "Role.РольПроверка.Rights",
                vec!["Roles/РольПроверка/Ext/Rights.xml"],
            ),
        ] {
            if let Some(own) = written_by.get(name) {
                let expected: BTreeSet<String> = expected.into_iter().map(str::to_owned).collect();
                assert_eq!(own, &expected, "{fixture} {name}");
            }
        }
    }
}

#[test]
fn sync_removes_what_the_configuration_no_longer_has() {
    let tag = "base-sync-removed";
    let exported = exported(HOME_PAGE, tag);
    let info = config_dump_info(&exported.full);
    // The base lists a catalog the configuration no longer has, and the
    // folder holds its files, a stray file and the user's own.
    let removed = "\t\t<Metadata name=\"Catalog.Удалённый\" id=\"0f0f0f0f-0000-4000-8000-000000000001\" \
configVersion=\"0123456789abcdef0123456789abcdef00000000\"/>\r\n\
\t\t<Metadata name=\"Catalog.Удалённый.ObjectModule\" id=\"0f0f0f0f-0000-4000-8000-000000000001.0\" \
configVersion=\"0123456789abcdef0123456789abcdef00000000\"/>\r\n";
    let base_text = info.replacen(
        "\t\t<Metadata name=\"CommonForm.",
        &format!("{removed}\t\t<Metadata name=\"CommonForm."),
        1,
    );
    assert_ne!(base_text, info);
    let base = common::temp_file(&format!("{tag}-base"), "xml");
    fs::write(&base, &base_text).unwrap();
    let make_folder = |name: &str| {
        let folder = common::temp_dir(&format!("{tag}-{name}"));
        copy_tree(&exported.full, &folder);
        put(&folder, "Catalogs/Удалённый.xml", "old");
        put(&folder, "Catalogs/Удалённый/Ext/ObjectModule.bsl", "old");
        put(&folder, "CommonForms/Лишняя.xml", "stray");
        put(&folder, "README.md", "mine");
        put(&folder, ".git/HEAD", "ref: refs/heads/master");
        folder
    };

    // --base alone writes what changed and removes nothing
    let kept = make_folder("kept");
    let before = common::files(&kept);
    let report = dump(&exported.rows, &kept, &base_arg(&base));
    assert_eq!(report["incremental"]["removed_entries"], 2, "{report}");
    assert_eq!(report["incremental"]["changed_entries"], 0, "{report}");
    let mut after = common::files(&kept);
    let mut before = before;
    after.remove("manifest.json");
    before.remove("manifest.json");
    assert_eq!(after, before);

    // --base --sync: the folder ends as the full export, the user's files stay
    let synced = make_folder("synced");
    fs::write(synced.join("ConfigDumpInfo.xml"), &base_text).unwrap();
    let report = dump(
        &exported.rows,
        &synced,
        &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    );
    assert_eq!(
        report["incremental"]["removed_files"],
        serde_json::json!([
            "Catalogs/Удалённый.xml",
            "Catalogs/Удалённый/Ext/ObjectModule.bsl",
        ]),
        "{report}"
    );
    let mut ours = tree(&synced);
    assert_eq!(ours.remove("CommonForms/Лишняя.xml").unwrap(), b"stray");
    assert_eq!(ours.remove("README.md").as_deref(), Some(&b"mine"[..]));
    assert_eq!(
        ours.remove(".git/HEAD").as_deref(),
        Some(&b"ref: refs/heads/master"[..])
    );
    assert_eq!(ours, tree(&exported.full));
    assert!(!synced.join("Catalogs").exists());
}

#[test]
fn sync_without_a_base_keeps_unlisted_files() {
    let tag = "base-sync-full";
    let exported = exported(HOME_PAGE, tag);
    let folder = common::temp_dir(&format!("{tag}-folder"));
    copy_tree(&exported.full, &folder);
    // Neither the inventory nor any old object names these files.
    put(&folder, "CommonForms/Старая.xml", "old");
    put(&folder, "CommonForms/Старая/Ext/Form.xml", "old");
    put(&folder, "Ext/Splash.xml", "old");
    put(&folder, "CommonForms/ФормаСлева.xml", "edited");
    put(&folder, "notes.txt", "mine");
    put(&folder, ".ibcmd/index.tsv", "mine");
    let report = dump(&exported.rows, &folder, &["--sync".as_ref()]);
    let incremental = &report["incremental"];
    assert_eq!(incremental["mode"], "full", "{report}");
    assert_eq!(incremental["unchanged_entries"], 0, "{report}");
    assert_eq!(incremental["removed_files"], serde_json::json!([]));
    let mut ours = tree(&folder);
    for path in [
        "CommonForms/Старая.xml",
        "CommonForms/Старая/Ext/Form.xml",
        "Ext/Splash.xml",
    ] {
        assert_eq!(ours.remove(path).unwrap(), b"old");
    }
    assert!(ours.remove("notes.txt").is_some());
    assert!(ours.remove(".ibcmd/index.tsv").is_some());
    // every file written again, the edited one too
    assert_eq!(ours, tree(&exported.full));
}

#[test]
fn a_rename_rewrites_every_file_that_names_the_object() {
    // The base and the folder are an export from before the common form
    // `ФормаСтарая` was renamed `ФормаСлева`: its rows kept their versions, as
    // the rows that name it do (Configuration.xml lists it, the home page
    // places it), since 1C keeps a reference as an id.
    let tag = "base-sync-renamed";
    let exported = exported(HOME_PAGE, tag);
    let info = config_dump_info(&exported.full);
    let base_text = info.replace("CommonForm.ФормаСлева", "CommonForm.ФормаСтарая");
    let base = common::temp_file(&format!("{tag}-base"), "xml");
    fs::write(&base, &base_text).unwrap();
    let folder = common::temp_dir(&format!("{tag}-folder"));
    copy_tree(&exported.full, &folder);
    fs::rename(
        folder.join("CommonForms/ФормаСлева.xml"),
        folder.join("CommonForms/ФормаСтарая.xml"),
    )
    .unwrap();
    fs::rename(
        folder.join("CommonForms/ФормаСлева"),
        folder.join("CommonForms/ФормаСтарая"),
    )
    .unwrap();
    let mut named_elsewhere = 0;
    for (path, bytes) in common::files(&folder) {
        let text = String::from_utf8_lossy(&bytes);
        if path.starts_with("CommonForms/") || !text.contains("ФормаСлева") {
            continue;
        }
        named_elsewhere += 1;
        fs::write(
            folder.join(&path),
            text.replace("ФормаСлева", "ФормаСтарая"),
        )
        .unwrap();
    }
    assert!(named_elsewhere > 0, "the fixture names the form elsewhere");
    let report = dump(
        &exported.rows,
        &folder,
        &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    );
    let incremental = &report["incremental"];
    assert_eq!(incremental["mode"], "full", "{report}");
    assert!(
        incremental["reason"]
            .as_str()
            .unwrap()
            .contains("CommonForm.ФормаСтарая -> CommonForm.ФормаСлева"),
        "{report}"
    );
    assert_eq!(
        incremental["changed_entries"].as_u64().unwrap() as usize,
        entries(&info).len(),
        "{report}"
    );
    assert_eq!(
        incremental["removed_files"],
        serde_json::json!([
            "CommonForms/ФормаСтарая.xml",
            "CommonForms/ФормаСтарая/Ext/Form.xml",
            "CommonForms/ФормаСтарая/Ext/Form/Module.bsl",
        ]),
        "{report}"
    );
    assert_eq!(tree(&folder), tree(&exported.full));
}

#[test]
fn a_base_of_another_xml_version_exports_every_row() {
    let tag = "base-sync-dialect";
    let exported = exported(HOME_PAGE, tag);
    let info = config_dump_info(&exported.full);
    let base = common::temp_file(&format!("{tag}-base"), "xml");
    fs::write(&base, info.replace("version=\"2.20\"", "version=\"2.21\"")).unwrap();
    let out = common::temp_dir(&format!("{tag}-out"));
    let report = dump(&exported.rows, &out, &base_arg(&base));
    assert_eq!(report["incremental"]["mode"], "full", "{report}");
    assert_eq!(tree(&out), tree(&exported.full));
}

#[test]
fn a_base_that_is_no_config_dump_info_is_refused() {
    let tag = "base-sync-bad";
    let rows = common::temp_dir(&format!("{tag}-rows"));
    rows_of(&fixture("external/choice_list_dates/input.cf"), &rows);
    let base = common::temp_file(&format!("{tag}-base"), "xml");
    fs::write(&base, "<MetaDataObject/>").unwrap();
    let out = common::temp_dir(&format!("{tag}-out"));
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["mssql-dump-config", "--rows-dir"])
        .arg(&rows)
        .args([
            "--extract-metadata-xml",
            "--extract-module-text",
            "--no-binary-rows",
            "--platform",
            "8.3.27",
            "-o",
        ])
        .arg(&out)
        .arg("--base")
        .arg(&base)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("is not a ConfigDumpInfo.xml"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!out.exists(), "nothing is written before the base is read");
}

/// A newer version of the `.cf` at `base`: `edit` applied to its export,
/// loaded back with `cf load` (as `tests/cf_update.rs` builds one).
fn newer(base: &Path, tag: &str, edit: impl FnOnce(&Path)) -> common::Scratch {
    let tree = common::temp_dir(&format!("{tag}-edit"));
    assert!(common::export(base, &tree).status.success());
    edit(&tree);
    let output = common::temp_file(&format!("{tag}-newer"), "cf");
    let out = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "load"])
        .arg(&tree)
        .arg(&output)
        .arg("--base")
        .arg(base)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    output
}

#[test]
fn an_edited_configuration_updates_the_export_by_its_versions() {
    // The common form had no module; the newer configuration gives it one,
    // which changes the form body row alone.
    let tag = "base-sync-edited";
    let base_cf = common::fixture("choice_list_dates").join("input.cf");
    let newer_cf = newer(&base_cf, tag, |tree| {
        let module = tree.join("CommonForms/ФормаДаты/Ext/Form/Module.bsl");
        fs::create_dir_all(module.parent().unwrap()).unwrap();
        fs::write(
            &module,
            "\u{feff}&НаКлиенте\r\nПроцедура Проверка()\r\nКонецПроцедуры\r\n",
        )
        .unwrap();
    });
    let old_rows = common::temp_dir(&format!("{tag}-old-rows"));
    rows_of(&base_cf, &old_rows);
    let new_rows = common::temp_dir(&format!("{tag}-new-rows"));
    rows_of(&newer_cf, &new_rows);
    let expected = common::temp_dir(&format!("{tag}-expected"));
    dump(&new_rows, &expected, &[]);

    // the export of the older configuration, brought up to the newer one
    let folder = common::temp_dir(&format!("{tag}-folder"));
    dump(&old_rows, &folder, &[]);
    let base = common::temp_file(&format!("{tag}-base"), "xml");
    fs::copy(folder.join("ConfigDumpInfo.xml"), &base).unwrap();
    let report = dump(
        &new_rows,
        &folder,
        &[
            "--base".as_ref(),
            folder.join("ConfigDumpInfo.xml").as_os_str(),
            "--sync".as_ref(),
        ],
    );
    assert_eq!(report["incremental"]["mode"], "incremental", "{report}");
    assert_eq!(tree(&folder), tree(&expected));

    // what that update wrote: the form body's files and ConfigDumpInfo.xml
    let out = common::temp_dir(&format!("{tag}-out"));
    let report = dump(&new_rows, &out, &base_arg(&base));
    assert_eq!(report["incremental"]["changed_entries"], 1, "{report}");
    assert_eq!(
        tree(&out).keys().collect::<Vec<_>>(),
        vec![
            "CommonForms/ФормаДаты/Ext/Form.xml",
            "CommonForms/ФормаДаты/Ext/Form/Module.bsl",
            "ConfigDumpInfo.xml",
        ]
    );
    let expected = tree(&expected);
    for (path, bytes) in tree(&out) {
        assert_eq!(Some(&bytes), expected.get(&path), "{path}");
    }
}

#[test]
fn the_options_need_a_source_export_of_the_whole_configuration() {
    let tag = "base-sync-options";
    let rows = common::temp_dir(&format!("{tag}-rows"));
    rows_of(&fixture("external/choice_list_dates/input.cf"), &rows);
    let out = common::temp_dir(&format!("{tag}-out"));
    for extra in [
        vec!["--sync", "--file-name", "versions"],
        vec!["--sync", "--overwrite"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["mssql-dump-config", "--rows-dir"])
            .arg(&rows)
            .args([
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--platform",
                "8.3.27",
                "-o",
            ])
            .arg(&out)
            .args(&extra)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{extra:?}");
        assert!(!out.exists(), "{extra:?} created the destination");
    }
    // without the source flags
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["mssql-dump-config", "--rows-dir"])
        .arg(&rows)
        .args(["--platform", "8.3.27", "--sync", "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!out.exists());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("--no-binary-rows"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

const COMMAND_ID: &str = "1fcf0022-79f4-5912-8092-3cef95d5ab37";
const COMMAND_FIXTURE: &str =
    "1c-fixtures/coverage/8.3.27.2342/commoncommands/configuration.cf.b64";
const COMMAND_XML: &str = "CommonCommands/CovGroup_ActionsPanelCreate.xml";
const REPORTS_COMMAND_ID: &str = "b07800fc-4f5f-5a8f-9404-a60cf2b940bc";
const MISSING_GROUP: &str = "11111111-2222-4333-8444-555555555555";

fn replace_in_row(rows: &Path, id: &str, old: &str, new: &str) {
    use std::io::{Read, Write};

    let row = rows.join(format!("{id}__part0.bin"));
    let mut decoded = String::new();
    flate2::read::DeflateDecoder::new(fs::File::open(&row).unwrap())
        .read_to_string(&mut decoded)
        .unwrap();
    let invalid = decoded.replacen(old, new, 1);
    assert_ne!(invalid, decoded);
    let mut encoded =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoded.write_all(invalid.as_bytes()).unwrap();
    fs::write(row, encoded.finish().unwrap()).unwrap();
}

fn replace_group(rows: &Path, value: &str) {
    let group = ibcmd_format_schema::form_commands::common_command_group_uuid("ActionsPanelCreate")
        .unwrap();
    replace_in_row(rows, COMMAND_ID, group, value);
}

#[path = "common/owner_members.rs"]
#[expect(
    dead_code,
    reason = "only the catalog attribute helpers are needed here"
)]
mod owner_members;

fn catalog_without_list_form(name: &str) -> anyhow::Result<String> {
    let seed =
        fixture("native-evidence/8.3.27.2214/dcs-form-list-settings-server-state/seed/Catalogs");
    Ok(fs::read_to_string(seed.join(format!("{name}.xml")))?
        .replace("<Form>ListForm</Form>", "")
        .replace(&format!("Catalog.{name}.Form.ListForm"), ""))
}

// A catalog with a reference to one of its own predefined items. Its
// descriptor stays byte-identical when the list changes.
fn reference_catalog(dir: &Path) -> anyhow::Result<(String, Vec<u8>, Vec<u8>)> {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_descriptor, xml::MetadataXml,
    };

    let xml = catalog_without_list_form("CorpusList")?;
    let path = dir.join("Catalogs/CorpusList.xml");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, &xml)?;
    let context = DescriptorContext::new(dir, "2.20")?;
    let id = MetadataXml::parse(xml.as_bytes())?
        .object()?
        .attr("uuid")
        .unwrap()
        .to_owned();
    let ty = context
        .index
        .generated_type_id("CatalogRef.CorpusList")
        .unwrap();
    let mut attr =
        owner_members::attribute_xml("50000000-0000-4000-8000-000000000001", "Related", true)
            .replace(
                r#"<FillValue xsi:type="xs:string"/>"#,
                &format!(r#"<FillValue xsi:type="xr:DesignTimeRef">{ty}.{ITEM}</FillValue>"#),
            );
    let start = attr.find("<Type>").unwrap();
    let end = attr.find("</Type>").unwrap() + "</Type>".len();
    attr.replace_range(
        start..end,
        "<Type><v8:Type>cfg:CatalogRef.CorpusList</v8:Type></Type>",
    );
    let original = owner_members::append_children(&xml, &attr);
    let extra = owner_members::attribute_xml("50000000-0000-4000-8000-000000000002", "Extra", true);
    let extended = owner_members::append_children(&original, &extra);
    let compile = |xml: &str| compile_descriptor("Catalog", &path, xml.as_bytes(), &context);
    Ok((id, compile(&original)?, compile(&extended)?))
}

const ITEM: &str = "60000000-0000-4000-8000-000000000001";

fn reference_list(dir: &Path, id: &str) -> anyhow::Result<Vec<u8>> {
    reference_list_with_code(dir, id, None)
}

fn reference_list_with_code(dir: &Path, id: &str, code: Option<&str>) -> anyhow::Result<Vec<u8>> {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, bodies_predefined, brace::serialize_row, xml::MetadataXml,
    };
    let path = dir.join("Catalogs/CorpusList.xml");
    let list = bodies_predefined::predefined_path(&path);
    fs::create_dir_all(list.parent().unwrap())?;
    let code = code
        .map(|value| format!("<Code>{value}</Code>"))
        .unwrap_or_default();
    fs::write(
        list,
        format!(
            r#"<PredefinedData><Item id="{id}"><Name>First</Name>{code}</Item></PredefinedData>"#
        ),
    )?;
    let owner = MetadataXml::parse(&fs::read(&path)?)?;
    let body = bodies_predefined::predefined_row(
        "Catalog",
        owner.object()?,
        &path,
        &DescriptorContext::standalone("2.20"),
    )?
    .unwrap();
    Ok(serialize_row(&body))
}

// The streamed and indexed CF tests use identical states. In each
// transition only the edited rows get a new version.
pub(super) fn reference_archives(dir: &Path) -> anyhow::Result<()> {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_descriptor, index::ObjectEntry, root,
    };
    use ibcmd_module_blob::{deflate_raw, pack_module_blob_bytes_base_free};
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};

    const CONFIG: &str = "10000000-0000-4000-8000-000000000001";
    const MODULE: &str = "20000000-0000-4000-8000-000000000001";
    const OWNER: &str = "30000000-0000-4000-8000-000000000001";
    const GONE: &str = "40000000-0000-4000-8000-000000000001";
    let seed = dir.join("seed");
    let (catalog, original, extended) = reference_catalog(&seed)?;
    let list = format!("{catalog}.1c");
    let mut context = DescriptorContext::standalone("2.20");
    for (kind, name, id) in [
        ("CommonModule", "Portable", MODULE),
        ("Subsystem", "Section", OWNER),
        ("Catalog", "CorpusList", catalog.as_str()),
    ] {
        let full_name = format!("{kind}.{name}");
        context
            .index
            .objects_by_uuid
            .insert(id.into(), full_name.clone());
        context.index.objects.insert(
            full_name.clone(),
            ObjectEntry {
                kind: kind.into(),
                name: name.into(),
                uuid: id.into(),
                full_name,
                path: PathBuf::from(format!("{kind}s/{name}.xml")),
            },
        );
    }
    let subsystem = |comment: &str| {
        let xml = format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">
            <Subsystem uuid="{OWNER}"><Properties><Name>Section</Name><Synonym/><Comment>{comment}</Comment>
            <IncludeHelpInContents>false</IncludeHelpInContents><IncludeInCommandInterface>true</IncludeInCommandInterface>
            <UseOneCommand>false</UseOneCommand><Explanation/><Picture/><Content>
            <xr:Item xsi:type="xr:MDObjectRef">CommonModule.Portable</xr:Item>
            <xr:Item xsi:type="xr:MDObjectRef">{GONE}</xr:Item></Content></Properties>
            <ChildObjects/></Subsystem></MetaDataObject>"#
        );
        compile_descriptor(
            "Subsystem",
            Path::new("Subsystems/Section.xml"),
            xml.as_bytes(),
            &context,
        )
    };
    let initial = subsystem("initial")?;
    let edited = subsystem("edited")?;
    let module = compile_descriptor(
        "CommonModule",
        Path::new("CommonModules/Portable.xml"),
        include_bytes!(
            "fixtures/bootstrap/8.3.27.1989/xcf-2.20/minimal/CommonModules/Portable.xml"
        ),
        &context,
    )?;
    let configuration = crate::cf_ordinary_empty_families::configuration_record(
        CONFIG,
        "Example",
        "<CommonModule>Portable</CommonModule><Subsystem>Section</Subsystem><Catalog>CorpusList</Catalog>",
        context.index,
    );
    let facts = root::ConfigurationFacts {
        uuid: CONFIG.into(),
        compatibility: 80327,
        shape: root::ConfigurationShape::V68,
        features: Vec::new(),
    };
    let body = format!("{MODULE}.0");
    let mut rows = BTreeMap::from([
        ("root".to_owned(), deflate_raw(&root::root_row(&facts))?),
        (
            "version".to_owned(),
            deflate_raw(&root::version_row(&facts)?)?,
        ),
        (CONFIG.to_owned(), deflate_raw(&configuration)?),
        (OWNER.to_owned(), deflate_raw(&initial)?),
        (MODULE.to_owned(), deflate_raw(&module)?),
        (catalog.clone(), deflate_raw(&original)?),
        (list.clone(), deflate_raw(&reference_list(&seed, ITEM)?)?),
        (
            body.clone(),
            pack_module_blob_bytes_base_free(b"// before\r\n", None)?.blob,
        ),
    ]);
    fs::create_dir_all(dir)?;
    let fresh = || uuid::Uuid::new_v4().to_string();
    let mut versions = BTreeMap::new();
    for step in [
        "initial",
        "descriptor",
        "body",
        "deletion",
        "attribute",
        "list",
    ] {
        match step {
            "descriptor" => {
                rows.insert(OWNER.into(), deflate_raw(&edited)?);
            }
            "body" => {
                let changed = pack_module_blob_bytes_base_free(b"// after\r\n", None)?;
                rows.insert(body.clone(), changed.blob);
            }
            "deletion" => {
                let root = root::export::patch_root_collections(
                    &configuration,
                    &BTreeMap::from([("CommonModule".into(), Vec::new())]),
                )?;
                rows.insert(CONFIG.into(), deflate_raw(&root)?);
                rows.remove(MODULE);
                rows.remove(&body);
            }
            "attribute" => {
                rows.insert(catalog.clone(), deflate_raw(&extended)?);
            }
            "list" => {
                let replacement = reference_list(&seed, "60000000-0000-4000-8000-000000000002")?;
                rows.insert(list.clone(), deflate_raw(&replacement)?);
            }
            _ => {}
        }
        let mut entries = rows.clone();
        let names = entries.keys().cloned().collect::<Vec<_>>();
        // versions_row puts the generation first, then the sorted names
        // (including root and version), then the versions row itself.
        let row_ids = entries
            .values()
            .map(|bytes| versions.entry(bytes.clone()).or_insert_with(fresh).clone());
        let mut ids = std::iter::once(fresh())
            .chain(row_ids)
            .chain(std::iter::once(fresh()));
        let inventory = root::versions_row(&names, || ids.next().unwrap());
        entries.insert("versions".into(), deflate_raw(&inventory)?);
        let elements = entries
            .into_iter()
            .map(|(name, bytes)| Format15Element::named(&name, Some(bytes)))
            .collect();
        let cf = dir.join(format!("{step}.cf"));
        fs::write(
            &cf,
            write_format15_to_vec(&Format15Document::new(7, elements))?,
        )?;
    }
    Ok(())
}

#[test]
fn sync_matches_full_after_edits_deletions_and_restorations() -> anyhow::Result<()> {
    let dir = common::temp_dir("sync-deleted-references");
    reference_archives(&dir)?;
    let synced = dir.join("synced");
    let initial = dir.join("initial");
    rows_of(&dir.join("initial.cf"), &initial);
    dump(&initial, &synced, &[]);
    let path = synced.join("Subsystems/Section.xml");
    let live = ">CommonModule.Portable</xr:Item>";
    assert!(fs::read_to_string(&path)?.contains(live));
    for (step, converted) in [
        ("descriptor", 1),
        ("body", 1),
        ("deletion", 2), // configuration roster and the unchanged subsystem
        ("attribute", 1),
        ("list", 2), // list and unchanged catalog
        ("restore_item", 2),
        ("remove_attribute", 1),
        ("restore_module", 4), // roster, module, module body and subsystem
    ] {
        let archive = match step {
            "restore_item" => "attribute",
            "remove_attribute" => "deletion",
            "restore_module" => "body",
            _ => step,
        };
        let source = dir.join(step);
        rows_of(&dir.join(format!("{archive}.cf")), &source);
        let base = synced.join("ConfigDumpInfo.xml");
        let report = dump(
            &source,
            &synced,
            &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
        );
        let expected = dir.join(format!("{step}-full"));
        dump(&source, &expected, &[]);
        assert_eq!(tree(&synced), tree(&expected), "{step}");
        let xml = fs::read_to_string(&path)?;
        assert!(xml.contains("<Comment>edited</Comment>"), "{xml}");
        assert!(xml.contains(">40000000-0000-4000-8000-000000000001</xr:Item>"));
        assert_eq!(
            report["incremental"]["mode"], "incremental",
            "{step}: {report}"
        );
        assert_eq!(
            report["incremental"]["changed_entries"], converted,
            "{step}: {report}"
        );
        let catalog = fs::read_to_string(synced.join("Catalogs/CorpusList.xml"))?;
        if step == "list" {
            assert!(
                catalog.contains(&format!(".{ITEM}</FillValue>")),
                "{catalog}"
            );
        } else {
            assert!(
                catalog.contains(">Catalog.CorpusList.First</FillValue>"),
                "{catalog}"
            );
        }
        if !matches!(archive, "descriptor" | "body") {
            assert!(!xml.contains(live));
            assert!(xml.contains(">20000000-0000-4000-8000-000000000001</xr:Item>"));
        } else {
            assert!(xml.contains(live));
        }
    }
    Ok(())
}

#[test]
fn sync_matches_full_after_removing_content_target_of_an_unchanged_functional_option()
-> anyhow::Result<()> {
    sync_removed_target(RemovedTarget::Catalog)
}

#[test]
fn sync_matches_full_after_removing_catalog_attribute_of_an_unchanged_functional_option()
-> anyhow::Result<()> {
    sync_removed_target(RemovedTarget::OptionAttribute)
}

#[test]
fn sync_matches_full_after_removing_attribute_in_an_unchanged_catalog_choice_link()
-> anyhow::Result<()> {
    sync_removed_target(RemovedTarget::ChoiceAttribute)
}

enum RemovedTarget {
    Catalog,
    OptionAttribute,
    ChoiceAttribute,
}

fn sync_removed_target(case: RemovedTarget) -> anyhow::Result<()> {
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use ibcmd_module_blob::{deflate_raw, inflate_raw};
    use ibcmd_restructure::configuration_service::parse_root_plain;

    let remove_attribute = !matches!(case, RemovedTarget::Catalog);
    let choice = matches!(case, RemovedTarget::ChoiceAttribute);
    let dir = common::temp_dir("sync-missing-reference");
    let coverage = fixture("1c-fixtures/coverage/8.3.27.2342");
    let set = coverage.join("functionaloptions");
    let source = dir.join("source");
    copy_tree(&set.join("native"), &source);
    let catalog = source.join("Catalogs/CovTemplate.xml");
    fs::create_dir_all(catalog.parent().unwrap())?;
    let plain = fs::read_to_string(coverage.join("catalogs/native/Catalogs/CovTemplate.xml"))?;
    let reference = if remove_attribute {
        let attribute = owner_members::attribute_xml(
            "a0000000-0000-4000-8000-000000000001",
            "OptionFlag",
            true,
        );
        fs::write(&catalog, owner_members::append_children(&plain, &attribute))?;
        "Catalog.CovTemplate.Attribute.OptionFlag"
    } else {
        fs::write(&catalog, &plain)?;
        "Catalog.CovTemplate"
    };
    // A choice link can legally address an attribute of another catalog.
    // This is different from InputByString, which only accepts local fields.
    let (kind, name, file, xml) = if choice {
        let file = "Catalogs/CovAutonumbering_false.xml";
        let plain = fs::read_to_string(coverage.join("catalogs/native").join(file))?;
        let attribute =
            owner_members::attribute_xml("a0000000-0000-4000-8000-000000000002", "Selector", true)
                .replace(
                    "<ChoiceParameterLinks/>",
                    &format!(
                        "<ChoiceParameterLinks><xr:Link><xr:Name>Filter.Owner</xr:Name>\
             <xr:DataPath xsi:type=\"xs:string\">{reference}</xr:DataPath>\
             <xr:ValueChange>Clear</xr:ValueChange></xr:Link></ChoiceParameterLinks>"
                    ),
                );
        let xml = owner_members::append_children(&plain, &attribute);
        fs::write(source.join(file), &xml)?;
        ("Catalog", "Catalog.CovAutonumbering_false", file, xml)
    } else {
        let file = "FunctionalOptions/CovTemplate.xml";
        let xml = fs::read_to_string(source.join(file))?.replace(
            "<Content/>",
            &format!("<Content><xr:Object>{reference}</xr:Object></Content>"),
        );
        assert!(xml.contains("<Location>Constant.CovFlag</Location>"));
        (
            "FunctionalOption",
            "FunctionalOption.CovTemplate",
            file,
            xml,
        )
    };
    assert!(xml.contains(reference));
    let context = DescriptorContext::new(&source, "2.20")?;
    let owner = context.index.uuid_of("Catalog.CovTemplate").unwrap();
    let target = context.index.uuid_of(reference).unwrap();
    let dependent = context.index.uuid_of(name).unwrap();
    let mut catalogs = vec![owner.to_owned()];
    if choice {
        catalogs.push(dependent.to_owned());
    }

    // The referring row and its version stay identical in both snapshots.
    let old = dir.join("old");
    let new = dir.join("new");
    rows_of(&set.join("configuration.cf.b64"), &new);
    let row = |rows: &Path, id: &str| rows.join(format!("{id}__part0.bin"));
    let content = compile_descriptor(kind, &source.join(file), xml.as_bytes(), &context)?;
    fs::write(row(&new, dependent), deflate_raw(&content)?)?;
    copy_tree(&new, &old);
    let descriptor = compile_descriptor("Catalog", &catalog, &fs::read(&catalog)?, &context)?;
    fs::write(row(&old, owner), deflate_raw(&descriptor)?)?;
    let config = parse_root_plain(&inflate_raw(&fs::read(row(&old, "root"))?)?)?.configuration_uuid;
    let roster = root::export::patch_root_collections(
        &inflate_raw(&fs::read(row(&old, &config))?)?,
        &BTreeMap::from([("Catalog".to_owned(), catalogs.clone())]),
    )?;
    fs::write(row(&old, &config), deflate_raw(&roster)?)?;

    // Removing an inline attribute changes the catalog and keeps the same root roster.
    if remove_attribute {
        let stripped = compile_descriptor("Catalog", &catalog, plain.as_bytes(), &context)?;
        assert!(!std::str::from_utf8(&stripped)?.contains(target));
        fs::write(row(&new, owner), deflate_raw(&stripped)?)?;
        fs::copy(row(&old, &config), row(&new, &config))?;
    }

    let fresh = || uuid::Uuid::new_v4().to_string();
    let mut versions = common::files(&new)
        .into_keys()
        .map(|path| path.strip_suffix("__part0.bin").unwrap().to_owned())
        .filter(|id| id != "deleted")
        .map(|id| (id, fresh()))
        .collect::<BTreeMap<_, _>>();
    let write_versions = |rows: &Path, entries: &BTreeMap<String, String>| -> anyhow::Result<()> {
        let names = entries.keys().cloned().collect::<Vec<_>>();
        let mut ids = std::iter::once(fresh()).chain(entries.values().cloned());
        let bytes = root::versions_row(&names, || ids.next().unwrap());
        fs::write(row(rows, "versions"), deflate_raw(&bytes)?)?;
        Ok(())
    };
    write_versions(&new, &versions)?;
    let dependent_version = versions[dependent].clone();
    assert_eq!(
        versions.insert(owner.to_owned(), fresh()).is_some(),
        remove_attribute
    );
    if !remove_attribute {
        assert!(versions.insert(config.clone(), fresh()).is_some());
    }
    versions.insert("versions".to_owned(), fresh());
    write_versions(&old, &versions)?;
    assert_eq!(versions[dependent], dependent_version);
    assert_eq!(
        fs::read(row(&new, dependent))?,
        fs::read(row(&old, dependent))?
    );

    let out = dir.join("output");
    let run = |rows: &Path, dest: &Path, sync: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.args(["--telemetry", "mssql-dump-config", "--rows-dir"])
            .arg(rows)
            .args([
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--platform",
                "8.3.27.2342",
                "-o",
            ])
            .arg(dest);
        if sync {
            cmd.arg("--base")
                .arg(dest.join("ConfigDumpInfo.xml"))
                .arg("--sync");
        }
        cmd.output()
    };
    let first = run(&old, &out, false)?;
    assert!(first.status.success(), "{first:?}");
    let checkpoint = config_dump_info(&out);
    let listed = entries(&checkpoint);
    assert!(listed.contains(&(name.to_owned(), dependent.to_owned())));
    assert!(listed.contains(&("Catalog.CovTemplate".to_owned(), owner.to_owned())));
    if remove_attribute {
        let info = ibcmd_dump::mssql_dump::incremental::DumpInfo::parse(checkpoint.as_bytes())?;
        assert_eq!(
            info.parts
                .get(&(owner.to_owned(), target.to_owned()))
                .map(String::as_str),
            Some(reference)
        );
    }
    let before = common::files(&out);
    assert!(before.contains_key("Catalogs/CovTemplate.xml"));
    let item = if choice {
        format!(r#"<xr:DataPath xsi:type="xs:string">0:{target}</xr:DataPath>"#)
    } else {
        format!("<xr:Object>{reference}</xr:Object>")
    };
    assert!(std::str::from_utf8(&before[file])?.contains(&item));
    let reason = if choice {
        format!("field {target} does not belong to {name}")
    } else {
        format!("no name for uuid {target}")
    };

    let unproven = dir.join("unproven");
    copy_tree(&out, &unproven);

    // With a complete inventory Designer omits the deleted content member.
    // A foreign field path already had the same 0:UUID spelling while live.
    let full = dir.join("full");
    let result = run(&new, &full, false)?;
    assert!(result.status.success(), "{result:?}");
    let current = config_dump_info(&full);
    assert!(entries(&current).contains(&(name.to_owned(), dependent.to_owned())));
    assert!(!current.contains(target));
    assert_eq!(
        full.join("Catalogs/CovTemplate.xml").is_file(),
        remove_attribute
    );
    let actual = fs::read(full.join(file))?;
    if choice {
        assert_eq!(actual, before[file]);
    } else {
        assert_eq!(actual, fs::read(set.join("native").join(file))?);
    }

    let synced = run(&new, &out, true)?;
    assert!(synced.status.success(), "{synced:?}");
    assert_eq!(tree(&out), tree(&full));

    // Keep the removed catalog declared, or leave another catalog unread
    // that could own the missing field. Even a full export must now refuse.
    let incomplete = if remove_attribute {
        catalogs.push(fresh());
        root::export::patch_root_collections(
            &roster,
            &BTreeMap::from([("Catalog".to_owned(), catalogs)]),
        )?
    } else {
        roster
    };
    fs::write(row(&new, &config), deflate_raw(&incomplete)?)?;
    let refused = run(&new, &unproven, true)?;
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "unproven absence accepted");
    assert!(stderr.contains(&reason), "{stderr}");
    assert_eq!(common::files(&unproven), before);

    let dest = dir.join("incomplete");
    let refused = run(&new, &dest, false)?;
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "unproven absence accepted");
    assert!(stderr.contains(&reason), "{stderr}");
    assert!(
        common::files(&dest).is_empty(),
        "published incomplete export"
    );
    Ok(())
}

#[test]
fn command_sync_distinguishes_an_absent_group_from_a_wrong_kind() {
    let dir = common::temp_dir("refused-command-sync");
    let rows = dir.join("rows");
    let out = dir.join("out");
    rows_of(&fixture(COMMAND_FIXTURE), &rows);
    let full = dir.join("full");
    let run = |dest: &Path, extra: &[&OsStr]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env_remove("IBCMD_RS_FAIL_ON_MODEL_FALLBACK")
            .args(["--telemetry", "mssql-dump-config", "--rows-dir"])
            .arg(&rows)
            .args([
                "--model-export",
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--platform",
                "8.3.27.2342",
            ])
            .args(extra)
            .arg("-o")
            .arg(dest)
            .output()
            .unwrap()
    };
    let sync = OsStr::new("--sync");
    let valid = run(&out, &[sync]);
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    let checkpoint = out.join("ConfigDumpInfo.xml");
    let prior = fs::read(out.join(COMMAND_XML)).unwrap();

    replace_group(&rows, MISSING_GROUP);
    // Give the checkpoint a distinct version so a rewrite is observable.
    let previous = fs::read_to_string(&checkpoint).unwrap();
    assert!(previous.contains(COMMAND_ID));
    let original = with_version_moved(&previous, COMMAND_ID).into_bytes();
    assert_ne!(original, previous.as_bytes());
    fs::write(&checkpoint, &original).unwrap();
    let before = common::files(&out);
    let with_base = [sync, OsStr::new("--base"), checkpoint.as_os_str()];
    // A complete inventory distinguishes a live command used as a group
    // from an absent group. Reject the former before writing any sibling.
    let sibling = "CommonCommands/CovGroup_ActionsPanelReports.xml";
    assert!(out.join(sibling).is_file());
    replace_in_row(&rows, COMMAND_ID, MISSING_GROUP, REPORTS_COMMAND_ID);
    for flags in [&[sync][..], with_base.as_slice()] {
        assert_group_refusal(&run(&out, flags), "WrongKind", REPORTS_COMMAND_ID);
        assert_eq!(common::files(&out), before);
    }
    assert_group_refusal(&run(&full, &[]), "WrongKind", REPORTS_COMMAND_ID);
    assert!(common::files(&full).is_empty());
    assert_eq!(common::files(&out), before);

    replace_in_row(&rows, COMMAND_ID, REPORTS_COMMAND_ID, "not-a-group-uuid");
    let refused = run(&full, &[]);
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "{stderr}");
    assert!(!full.join(sibling).exists(), "published sibling: {stderr}");
    assert!(stderr.contains("bad command group uuid"), "{stderr}");
    assert!(common::files(&full).is_empty());

    replace_in_row(&rows, COMMAND_ID, "not-a-group-uuid", MISSING_GROUP);
    let exported = run(&full, &[]);
    assert!(exported.status.success(), "{exported:?}");
    assert!(full.join("ConfigDumpInfo.xml").is_file());
    assert!(full.join(sibling).is_file());
    assert_absent_group(&full, &prior);
    let explicit = dir.join("explicit");
    copy_tree(&out, &explicit);
    let explicit_checkpoint = explicit.join("ConfigDumpInfo.xml");
    let explicit_base = [sync, OsStr::new("--base"), explicit_checkpoint.as_os_str()];
    for (dest, flags) in [(&out, &[sync][..]), (&explicit, explicit_base.as_slice())] {
        let synced = run(dest, flags);
        assert!(synced.status.success(), "{synced:?}");
        assert_eq!(tree(dest), tree(&full));
    }
}

fn assert_group_refusal(run: &std::process::Output, code: &str, target: &str) {
    assert!(!run.status.success(), "{run:?}");
    let reason =
        format!("owner {COMMAND_ID} BasicCommand.Group: {code} {target} (expected CommandGroup)");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains(&reason),
        "{run:?}"
    );
}

fn assert_absent_group(tree: &Path, prior: &[u8]) {
    // Native CommonCommand.Group is an object reference (bare UUID).
    let live = std::str::from_utf8(prior).unwrap();
    let expected = live.replace(
        "<Group>ActionsPanelCreate</Group>",
        &format!("<Group>{MISSING_GROUP}</Group>"),
    );
    assert_ne!(expected, live);
    assert_eq!(
        fs::read_to_string(tree.join(COMMAND_XML)).unwrap(),
        expected
    );
}

#[test]
fn refused_command_preserves_indexed_cf_update() {
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    let dir = common::temp_dir("refused-command-update");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("source.cf");
    let tree = dir.join("tree");
    let scratch = dir.join("scratch");
    fs::create_dir(&scratch).unwrap();
    let rows = dir.join("rows");
    let source = fixture(COMMAND_FIXTURE);
    fs::write(&input, decode_base64(&fs::read_to_string(&source).unwrap())).unwrap();
    let export = |flag: &str| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env_remove("IBCMD_RS_FAIL_ON_MODEL_FALLBACK")
            .env("TMPDIR", &scratch)
            .env("TEMP", &scratch)
            .env("TMP", &scratch)
            .args(["--telemetry", "cf", "export"])
            .arg(&input)
            .arg(&tree)
            .arg(flag)
            .output()
            .unwrap()
    };
    let valid = export("--index");
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    let before = common::files(&tree);
    assert!(before.contains_key(".ibcmd/index.tsv"));
    assert!(before.contains_key(COMMAND_XML));

    rows_of(&source, &rows);
    replace_group(&rows, REPORTS_COMMAND_ID);
    // A changed descriptor version forces --update down the full export path.
    replace_in_row(
        &rows,
        "versions",
        &format!(r#""{COMMAND_ID}",55a6abd4-7ec6-450e-87ff-84fbabee5666"#),
        &format!(r#""{COMMAND_ID}",55a6abd4-7ec6-450e-87ff-84fbabee5667"#),
    );
    let update = || {
        let entries = common::files(&rows)
            .into_iter()
            .map(|(name, data)| {
                Format15Element::named(name.strip_suffix("__part0.bin").unwrap(), Some(data))
            })
            .collect();
        fs::write(
            &input,
            write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
        )
        .unwrap();
        export("--update")
    };
    assert_group_refusal(&update(), "WrongKind", REPORTS_COMMAND_ID);
    assert_eq!(common::files(&tree), before);
    for entry in fs::read_dir(&scratch).unwrap() {
        let path = entry.unwrap().path();
        assert!(
            !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ibcmd-update-full-"),
            "left {path:?}"
        );
    }

    // The same descriptor change with a proven absent group can now
    // replace the tree and advance the index to this archive.
    replace_in_row(&rows, COMMAND_ID, REPORTS_COMMAND_ID, MISSING_GROUP);
    let updated = update();
    assert!(updated.status.success(), "{updated:?}");
    let report: Value = serde_json::from_slice(&updated.stdout).unwrap();
    assert_eq!(report["update"]["mode"], "full", "{report}");
    assert_absent_group(&tree, &before[COMMAND_XML]);
    assert_ne!(
        fs::read(tree.join(".ibcmd/index.tsv")).unwrap(),
        before[".ibcmd/index.tsv"]
    );
    let again = export("--update");
    assert!(again.status.success(), "{again:?}");
    let report: Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(report["update"]["mode"], "unchanged", "{report}");
}
