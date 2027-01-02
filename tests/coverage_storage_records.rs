//! Stored records which an XML -> CF round trip cannot express separately.
//! The surrounding configuration is the public, platform-proven coverage set.
//! The inserted body is the ten-byte, data-free empty HTML record.
#[path = "common/coverage_paths.rs"]
mod coverage_paths;

use ibcmd_cf::payload::{PayloadEncoding, encode_payload};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_v8::reader::StreamingReader;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::{
    fs,
    io::Cursor,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn decode(source: &[u8]) -> Vec<u8> {
    let (mut out, mut word, mut bits) = (Vec::new(), 0u32, 0);
    for byte in source {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' => continue,
            _ => panic!("bad base64"),
        };
        word = (word << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((word >> bits) as u8);
            word &= (1 << bits) - 1;
        }
    }
    out
}

#[test]
fn minimized_selected_rows_group_profile_keeps_its_known_failure() {
    // Legacy physical fragment: a named group of kind 10 has a four-member
    // bag. Modern XML cannot express that internal panel as a named group.
    // Retain a public native group's common fields and instantiate only this
    // data-free kind and bag; this is a parser probe, not a native-built CF.
    let root = coverage_paths::root();
    let set = root.join("coverage/8.5.1.1150/corpus-compatible-form-layouts");
    let metadata =
        fs::read_to_string(set.join("native/CommonForms/CovCompatibleTable.xml")).unwrap();
    let owner = metadata
        .split("<CommonForm uuid=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let cf = decode(&fs::read(set.join("configuration.cf.b64")).unwrap());
    let mut reader = StreamingReader::open_default(Cursor::new(cf)).unwrap();
    let names = reader
        .index()
        .entries
        .iter()
        .map(|e| e.name.clone())
        .collect::<Vec<_>>();
    let temp = std::env::temp_dir().join(format!(
        "coverage-panel-profile-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _scratch = crate::common::Scratch::adopt(&temp);
    fs::create_dir_all(temp.join("rows")).unwrap();
    let mut changed = None;
    for (index, name) in names.iter().enumerate() {
        let Some(mut bytes) = reader.read_entry_data(index).unwrap() else {
            continue;
        };
        if name == &format!("{owner}.0") {
            if let Ok(body) = ibcmd_rs::module_blob::parse_form_body_blob(&bytes) {
                for (start, _) in body.layout.match_indices("{22,") {
                    let end = tuple_end(&body.layout, start).unwrap();
                    let mut fields = tuple_fields(&body.layout[start..end]);
                    if fields.len() < 22
                        || !fields[1].contains("02023637-7868-4a5f-8576-835a76e0c9ba")
                    {
                        continue;
                    }
                    let offset = usize::from(fields[5].starts_with('{'));
                    if !matches!(fields.get(5 + offset).copied(), Some("0" | "5" | "9")) {
                        continue;
                    }
                    if fields.len() <= 20 + offset {
                        continue;
                    }
                    {
                        assert!(body.module_text.is_empty());
                        fields[5 + offset] = "10";
                        fields[20 + offset] = "{0,1,0,1}";
                        let mut layout = body.layout.clone();
                        layout.replace_range(start..end, &format!("{{{}}}", fields.join(",")));
                        let plain = format!(
                            "\u{feff}{{{},{},\"\",{}}}",
                            body.revision.declared_marker(),
                            layout,
                            body.trailing.join(",")
                        );
                        bytes = encode_payload(
                            PayloadEncoding::RawDeflate,
                            plain.as_bytes(),
                            ResourceLimits::default(),
                        )
                        .unwrap();
                        ibcmd_rs::module_blob::parse_form_body_blob(&bytes)
                            .expect("the enclosing form container must remain valid");
                        changed = Some(name.clone());
                        break;
                    }
                }
            }
        }
        assert!(!name.contains(['/', '\\']));
        fs::write(temp.join("rows").join(format!("{name}__part0.bin")), bytes).unwrap();
    }
    assert!(
        changed.is_some(),
        "the public native form must carry a named group record"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["mssql-dump-config", "--rows-dir"])
        .arg(temp.join("rows"))
        .args([
            "--extract-metadata-xml",
            "--no-binary-rows",
            "--platform",
            "8.5.1",
            "--output-dir",
        ])
        .arg(temp.join("out"))
        .env("PATH", "")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        let xml = fs::read_to_string(temp.join("out/CommonForms/CovCompatibleTable/Ext/Form.xml"))
            .unwrap();
        assert!(
            xml.contains("<Table "),
            "fixed profile must retain the surrounding form"
        );
        println!("coverage selected-rows identity profile: newly exported");
    } else {
        assert!(
            stderr.contains("revision 22, kind 10") && stderr.contains("4 members"),
            "unexpected profile failure: {stderr}"
        );
        println!(
            "coverage selected-rows identity profile: known revision 22, kind 10, four-member bag gap"
        );
    }
}

// The probe edits whole tuple fields, so changing the bag cannot leave stale
// string offsets or accidentally edit a quoted value in the surrounding form.
fn tuple_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut quoted, mut i) = (0usize, false, start);
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            if quoted && bytes.get(i + 1) == Some(&b'"') {
                i += 2;
                continue;
            }
            quoted = !quoted;
        } else if !quoted {
            if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
        }
        i += 1;
    }
    None
}

fn tuple_fields(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    assert_eq!(bytes[0], b'{');
    assert_eq!(bytes[bytes.len() - 1], b'}');
    let (mut depth, mut quoted, mut i, mut start) = (0usize, false, 1usize, 1usize);
    let mut fields = Vec::new();
    while i < bytes.len() - 1 {
        let b = bytes[i];
        if b == b'"' {
            if quoted && bytes.get(i + 1) == Some(&b'"') {
                i += 2;
                continue;
            }
            quoted = !quoted;
        } else if !quoted {
            if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
            } else if b == b',' && depth == 0 {
                fields.push(text[start..i].trim());
                start = i + 1;
            }
        }
        i += 1;
    }
    assert!(!quoted && depth == 0);
    fields.push(text[start..text.len() - 1].trim());
    fields
}

fn tree(root: &std::path::Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(
        root: &std::path::Path,
        current: &std::path::Path,
        out: &mut BTreeMap<String, Vec<u8>>,
    ) {
        if !current.is_dir() {
            return;
        }
        for entry in fs::read_dir(current).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                visit(root, &p, out);
            } else if p.file_name().unwrap() != "ConfigDumpInfo.xml" {
                out.insert(
                    p.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    fs::read(p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}

#[test]
fn clean_room_corpus_stored_row_route_holds_its_baseline() {
    let root = coverage_paths::root().join("coverage");
    let mut sets = Vec::new();
    for platform in fs::read_dir(&root).unwrap() {
        let p = platform.unwrap().path();
        if !p.is_dir() {
            continue;
        }
        for entry in fs::read_dir(p).unwrap() {
            let p = entry.unwrap().path();
            if p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("corpus-")
                && p.join("manifest.json").is_file()
            {
                sets.push(p);
            }
        }
    }
    sets.sort();
    assert!(!sets.is_empty());
    let temp = std::env::temp_dir().join(format!(
        "coverage-stored-rows-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _scratch = crate::common::Scratch::adopt(&temp);
    fs::create_dir(&temp).unwrap();
    let mut reports = Vec::new();
    for (i, set) in sets.iter().enumerate() {
        let m: Value =
            serde_json::from_slice(&fs::read(set.join("manifest.json")).unwrap()).unwrap();
        let bytes = decode(&fs::read(set.join("configuration.cf.b64")).unwrap());
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            m["configuration_cf"]["decoded_sha256"].as_str().unwrap()
        );
        let work = temp.join(i.to_string());
        fs::create_dir_all(work.join("rows")).unwrap();
        let mut reader = StreamingReader::open_default(Cursor::new(bytes)).unwrap();
        let names = reader
            .index()
            .entries
            .iter()
            .map(|e| e.name.clone())
            .collect::<Vec<_>>();
        for (index, name) in names.iter().enumerate() {
            assert!(!name.contains(['/', '\\']));
            if let Some(bytes) = reader.read_entry_data(index).unwrap() {
                fs::write(work.join("rows").join(format!("{name}__part0.bin")), bytes).unwrap();
            }
        }
        let platform = m["evidence"]["platform_version"].as_str().unwrap();
        // Completeness is measured independently against every native file.
        let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["mssql-dump-config", "--rows-dir"])
            .arg(work.join("rows"))
            .args([
                "--extract-metadata-xml",
                "--no-binary-rows",
                "--platform",
                platform,
                "--output-dir",
            ])
            .arg(work.join("out"))
            .env("PATH", "")
            .output()
            .unwrap();
        let expected = tree(&set.join("native"));
        let actual = tree(&work.join("out"));
        let actual = actual
            .into_iter()
            .filter(|(path, _)| path != "manifest.json")
            .collect::<BTreeMap<_, _>>();
        let paths = expected
            .keys()
            .chain(actual.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut equal = Vec::new();
        let mut differences = Vec::new();
        for path in paths {
            if expected.get(&path) == actual.get(&path) {
                equal.push(path);
            } else {
                let status = if !actual.contains_key(&path) {
                    "missing"
                } else if !expected.contains_key(&path) {
                    "extra"
                } else {
                    "different"
                };
                differences.push(serde_json::json!({"path":path,"status":status}));
            }
        }
        if let Ok(bytes) = fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/coverage")
                .join(set.strip_prefix(&root).unwrap())
                .join("storage-baseline.json"),
        ) {
            let baseline: Value = serde_json::from_slice(&bytes).unwrap();
            for path in baseline["equal"].as_array().unwrap() {
                let path = path.as_str().unwrap();
                assert!(
                    output.status.success() && equal.iter().any(|p| p == path),
                    "stored-row baseline regressed for {}: {path}",
                    m["set"]
                );
            }
        }
        println!(
            "coverage stored rows {}: exit {:?}, equal {}, differences {}",
            m["set"].as_str().unwrap(),
            output.status.code(),
            equal.len(),
            differences.len()
        );
        reports.push(serde_json::json!({"set":set.strip_prefix(&root).unwrap().to_string_lossy().replace('\\',"/"),"exit_code":output.status.code(),"equal":equal,"differences":differences,"stdout":String::from_utf8_lossy(&output.stdout),"stderr":String::from_utf8_lossy(&output.stderr)}));
    }
    if let Some(path) = std::env::var_os("IBCMD_COVERAGE_STORAGE_REPORT") {
        fs::write(path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    }
}

fn minimal_configuration_element_for(
    kind: &str,
    name: &str,
    child_uuid: &str,
) -> ibcmd_v8::writer::Format15Element {
    use ibcmd_rs::metadata_model::index::{ConfigIndex, ObjectEntry};
    let uuid = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let full_name = format!("{kind}.{name}");
    let mut index = ConfigIndex::default();
    index
        .objects_by_uuid
        .insert(child_uuid.to_owned(), full_name.clone());
    index.objects.insert(
        full_name.clone(),
        ObjectEntry {
            kind: kind.to_owned(),
            name: name.to_owned(),
            uuid: child_uuid.to_owned(),
            full_name,
            path: PathBuf::from(format!("{kind}/{name}.xml")),
        },
    );
    let child_xml = format!("<{kind}>{name}</{kind}>");
    let configuration = crate::cf_ordinary_empty_families::configuration_record(
        uuid,
        "MinimalTestRoot",
        &child_xml,
        index,
    );
    let packed = encode_payload(
        PayloadEncoding::RawDeflate,
        &configuration,
        ResourceLimits::default(),
    )
    .unwrap();
    ibcmd_v8::writer::Format15Element::named(uuid, Some(packed))
}

fn assert_native_interface_descriptor_parity(
    source: &std::path::Path,
    xml: &std::path::Path,
    target: &str,
    work: &std::path::Path,
) {
    use ibcmd_rs::metadata_model::{
        DescriptorContext, brace::parse_row, compile_descriptor, export::object_names,
    };
    let manifest: Value =
        serde_json::from_slice(&fs::read(source.join("manifest.json")).unwrap()).unwrap();
    let version = manifest["evidence"]["source_version"].as_str().unwrap();
    let context = DescriptorContext::new(xml, version).unwrap();
    let compiled = compile_descriptor(
        "Interface",
        &xml.join(target),
        &fs::read(xml.join(target)).unwrap(),
        &context,
    )
    .unwrap();
    let descriptor = parse_row(&compiled).unwrap();
    let names =
        object_names("Interface", &descriptor).expect("compiled native Interface has an identity");
    let cf = decode(&fs::read(source.join("configuration.cf.b64")).unwrap());
    let mut reader = StreamingReader::open_default(Cursor::new(cf)).unwrap();
    let position = reader
        .index()
        .entries
        .iter()
        .position(|entry| entry.name == names.uuid)
        .expect("native CF contains the Interface descriptor");
    let stored = reader.read_entry_data(position).unwrap().unwrap();
    let stored = ibcmd_cf::payload::decode_payload(
        PayloadEncoding::RawDeflate,
        &stored,
        ResourceLimits::default(),
    )
    .unwrap();
    assert_eq!(
        descriptor,
        parse_row(stored.bytes()).unwrap(),
        "the complete descriptor compiled from native XML must match the native CF record"
    );
    let packed = encode_payload(
        PayloadEncoding::RawDeflate,
        &compiled,
        ResourceLimits::default(),
    )
    .unwrap();
    let interface_name = names.full_name.strip_prefix("Interface.").unwrap();
    let archive =
        ibcmd_v8::writer::write_format15_to_vec(&ibcmd_v8::writer::Format15Document::new(
            7,
            vec![
                minimal_configuration_element_for("Interface", interface_name, &names.uuid),
                ibcmd_v8::writer::Format15Element::named(&names.uuid, Some(packed)),
            ],
        ))
        .unwrap();
    let cf = work.join("compiled-interface.cf");
    fs::write(&cf, archive).unwrap();
    let output = work.join("compiled-interface-xml");
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(cf)
        .arg(&output)
        .args(["--source-version", version, "--fail-on-opaque"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut exported = tree(&output);
    assert!(
        exported.remove("Configuration.xml").is_some(),
        "minimal configuration root must export Configuration.xml"
    );
    assert_eq!(
        exported,
        BTreeMap::from([(
            target.to_owned(),
            fs::read(source.join("native").join(target)).unwrap()
        )]),
        "the compiled descriptor must export the complete native Interface XML byte-for-byte"
    );
}

#[test]
fn minimized_xml_probes_keep_their_precise_contracts() {
    // Current native normalizes three properties away and refuses two legacy
    // commands. Probe only these generated XML fragments in a proven native
    // context. They are deliberately not presented as CF or SQL parity.
    let fixtures = coverage_paths::root();
    let document: Value = serde_json::from_slice(
        &fs::read(fixtures.join("coverage-records/source-probes.json")).unwrap(),
    )
    .unwrap();
    let expectations: Value = serde_json::from_slice(
        &fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/coverage-records/source-probe-expectations.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        document["cases"].as_array().unwrap().len(),
        expectations["cases"].as_object().unwrap().len()
    );
    let temp = std::env::temp_dir().join(format!(
        "coverage-source-probes-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _scratch = crate::common::Scratch::adopt(&temp);
    let mut reports = Vec::new();
    for (index, definition) in document["cases"].as_array().unwrap().iter().enumerate() {
        let mut case = definition.clone();
        let expected = expectations["cases"]
            .get(case["id"].as_str().unwrap())
            .expect("missing converter refusal expectation")
            .as_object()
            .unwrap()
            .clone();
        case.as_object_mut().unwrap().extend(expected);
        let set = case["set"].as_str().unwrap();
        let source = fixtures.join("coverage").join(set);
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(fs::read(source.join("manifest.json")).unwrap())
            ),
            case["baseline_manifest_sha256"].as_str().unwrap(),
            "{}: re-prove the native context before changing this source probe",
            case["id"]
        );
        let work = temp.join(index.to_string());
        let xml = work.join("xml");
        for (path, bytes) in tree(&source.join("native")) {
            let target = xml.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, bytes).unwrap();
        }
        let target = xml.join(case["target"].as_str().unwrap());
        let mut text = fs::read_to_string(&target).unwrap();
        let operation = &case["operation"];
        match operation["kind"].as_str().unwrap() {
            "identity" => {}
            "subtree_from_input" => {
                let input =
                    fs::read_to_string(source.join(operation["input"].as_str().unwrap())).unwrap();
                let tag = operation["tag"].as_str().unwrap();
                let opening = format!("<{tag}");
                let closing = format!("</{tag}>");
                let start = input.find(&opening).unwrap();
                let end = start + input[start..].find(&closing).unwrap() + closing.len();
                let feature = &input[start..end];
                if let Some(at) = text.find(&opening) {
                    let until = at + text[at..].find(&closing).unwrap() + closing.len();
                    text.replace_range(at..until, feature);
                } else {
                    let at = text.rfind("</document>").unwrap();
                    text.insert_str(at, feature);
                }
            }
            "replace_once" | "insert_before" => {
                let anchor = operation["anchor"].as_str().unwrap();
                let fragment = operation["fragment"].as_str().unwrap();
                assert_eq!(
                    text.matches(anchor).count(),
                    1,
                    "{}: ambiguous patch anchor",
                    case["id"]
                );
                let at = text.find(anchor).unwrap();
                if operation["kind"] == "replace_once" {
                    text.replace_range(at..at + anchor.len(), fragment);
                } else {
                    text.insert_str(at, fragment);
                }
            }
            other => panic!("unknown source probe operation {other}"),
        }
        fs::write(target, text).unwrap();
        fs::create_dir_all(work.join("empty")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .arg("audit-empty-stage")
            .arg(&xml)
            .arg(work.join("empty"))
            .args([
                "--platform",
                case["reader_platform"]
                    .as_str()
                    .unwrap_or(case["native_platform"].as_str().unwrap()),
                "--max-samples",
                "18446744073709551615",
                "--output",
            ])
            .arg(work.join("audit.json"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: Value =
            serde_json::from_slice(&fs::read(work.join("audit.json")).unwrap()).unwrap();
        let rows: Vec<&Value> = report["samples"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, _)| key.starts_with("failed |"))
            .flat_map(|(_, rows)| rows.as_array().unwrap())
            .filter(|row| row["source"] == case["failure_source"])
            .collect();
        match case["expected_parity"].as_str() {
            Some("native_interface_descriptor") => {
                assert_eq!(case["operation"]["kind"], "identity");
                assert!(
                    rows.is_empty(),
                    "{}: supported metadata refused: {rows:?}",
                    case["id"]
                );
                assert_native_interface_descriptor_parity(
                    &source,
                    &xml,
                    case["target"].as_str().unwrap(),
                    &work,
                );
            }
            None => {
                assert!(
                    rows.iter().any(|row| row["detail"]
                        .as_str()
                        .unwrap()
                        .contains(case["expected_failure"].as_str().unwrap())),
                    "{}: retain the precise known refusal; replace this assertion with equivalence when supported: {rows:?}",
                    case["id"]
                );
            }
            Some(other) => panic!("unsupported parity contract: {other}"),
        }
        reports.push(serde_json::json!({"case":case,"failures":rows}));
    }
    if let Some(path) = std::env::var_os("IBCMD_COVERAGE_SOURCE_REPORT") {
        fs::write(path, serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
    }
}

#[test]
fn empty_html_template_has_no_source_body_and_preserves_its_native_descriptor() {
    let root = coverage_paths::root();
    let fixture = root.join("coverage/8.3.27.2342/commontemplates");
    let temp = std::env::temp_dir().join(format!(
        "coverage-empty-html-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _scratch = crate::common::Scratch::adopt(&temp);
    fs::create_dir_all(temp.join("rows")).unwrap();
    let cf = decode(&fs::read(fixture.join("configuration.cf.b64")).unwrap());
    let mut reader = StreamingReader::open_default(Cursor::new(cf)).unwrap();
    let names = reader
        .index()
        .entries
        .iter()
        .map(|e| e.name.clone())
        .collect::<Vec<_>>();
    for (i, name) in names.iter().enumerate() {
        assert!(!name.contains(['/', '\\']));
        if let Some(bytes) = reader.read_entry_data(i).unwrap() {
            fs::write(temp.join("rows").join(format!("{name}__part0.bin")), bytes).unwrap();
        }
    }
    let metadata =
        fs::read_to_string(fixture.join("native/CommonTemplates/CovTemplateType_HTMLDocument.xml"))
            .unwrap();
    let uuid = metadata
        .split("<CommonTemplate uuid=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let body = fs::read(coverage_paths::root().join("coverage-records/empty-html.txt")).unwrap();
    assert_eq!(body, b"\xef\xbb\xbf{5,0,0}");
    let row_path = temp.join("rows").join(format!("{uuid}.0__part0.bin"));
    let encoded = encode_payload(
        PayloadEncoding::RawDeflate,
        &body,
        ResourceLimits::default(),
    )
    .unwrap();
    let export = |platform: &str, out: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["mssql-dump-config", "--rows-dir"])
            .arg(temp.join("rows"))
            .args([
                "--extract-metadata-xml",
                "--no-binary-rows",
                "--platform",
                platform,
                "--output-dir",
            ])
            .arg(out)
            .env("PATH", "")
            .output()
            .unwrap()
    };
    let control = temp.join("control");
    let output = export("8.3.27.2214", &control);
    assert!(output.status.success());
    let source_assets = |root: &std::path::Path| -> Value {
        let manifest: Value =
            serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
        manifest["source_assets"].clone()
    };
    assert!(source_assets(&control).is_object());
    fs::write(&row_path, encoded).unwrap();
    for (platform, native_sha256) in [
        (
            "8.3.27.2214",
            "c2b120f68d5e5c838b62177abebf20e8582b713a68a381a760f80f6cae9d0528",
        ),
        (
            "8.5.1.1529",
            "ff7ef3753a29e96ea653fd41fd7c44d85361fbd206ed8d17963c64dd383e34b0",
        ),
    ] {
        let out = temp.join(platform);
        let output = export(platform, &out);
        assert!(
            output.status.success(),
            "{platform}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let path = out.join("CommonTemplates/CovTemplateType_HTMLDocument");
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(fs::read(path.with_extension("xml")).unwrap())
            ),
            native_sha256,
            "{platform}: complete descriptor"
        );
        assert!(
            !path.exists(),
            "{platform}: native omits the body directory"
        );
        if platform == "8.3.27.2214" {
            assert_eq!(source_assets(&out), source_assets(&control));
        }
    }
    let with_trailing_payload = [body.as_slice(), b"unexpected trailing payload"].concat();
    let encoded = encode_payload(
        PayloadEncoding::RawDeflate,
        &with_trailing_payload,
        ResourceLimits::default(),
    )
    .unwrap();
    fs::write(row_path, encoded).unwrap();
    let output = export("8.5.1.1529", &temp.join("unsupported"));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("failed to extract help"));
}

#[test]
fn native_empty_html_full_cf_overlay_keeps_the_complete_cdi_row_and_is_supported() {
    let root = coverage_paths::root().join("coverage-records/empty-html-template");
    let proof: Value = serde_json::from_slice(&fs::read(root.join("proof.json")).unwrap()).unwrap();
    let base = decode(&fs::read(root.join("base.cf.b64")).unwrap());
    assert_eq!(
        format!("{:x}", Sha256::digest(&base)),
        proof["base_cf_sha256"].as_str().unwrap()
    );
    let temp = std::env::temp_dir().join(format!(
        "coverage-empty-html-full-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _scratch = crate::common::Scratch::adopt(&temp);
    fs::create_dir_all(&temp).unwrap();
    let empty_cf = temp.join("empty.cf");
    let key = proof["body_key"].as_str().unwrap();
    let descriptor_key = key.strip_suffix(".0").unwrap();
    let body = coverage_paths::root().join("coverage-records/empty-html.txt");
    let body = fs::read(&body).unwrap();
    assert_eq!(body, b"\xef\xbb\xbf{5,0,0}");
    // Recreating an overlay changes its stored version UUID. Use the exact
    // image supplied to the native writers so the full CDI row is stable.
    let cf = decode(&fs::read(root.join("empty-overlay.cf.b64")).unwrap());
    assert_eq!(
        format!("{:x}", Sha256::digest(&cf)),
        proof["empty_overlay_cf_sha256"].as_str().unwrap()
    );
    fs::write(&empty_cf, &cf).unwrap();

    // Strict positive control is deliberately free of unrelated service rows.
    // Both descriptor and body payloads are taken verbatim from the full overlay,
    // paired with a minimal supported Configuration root so `cf export` produces
    // Configuration.xml (#1256).
    let mut reader = StreamingReader::open_default(Cursor::new(cf)).unwrap();
    let mut entries = vec![minimal_configuration_element_for(
        "CommonTemplate",
        "CovTemplateType_HTMLDocument",
        descriptor_key,
    )];
    for name in [descriptor_key, key] {
        let pos = reader
            .index()
            .entries
            .iter()
            .position(|e| e.name == name)
            .unwrap();
        let packed = reader.read_entry_data(pos).unwrap().unwrap();
        if name == key {
            let raw = ibcmd_cf::payload::decode_payload(
                PayloadEncoding::RawDeflate,
                &packed,
                ResourceLimits::default(),
            )
            .unwrap();
            assert_eq!(raw.bytes(), body);
        }
        entries.push(ibcmd_v8::writer::Format15Element::named(name, Some(packed)));
    }
    let minimal = temp.join("minimal.cf");
    fs::write(
        &minimal,
        ibcmd_v8::writer::write_format15_to_vec(&ibcmd_v8::writer::Format15Document::new(
            7, entries,
        ))
        .unwrap(),
    )
    .unwrap();
    let descriptor_path = "CommonTemplates/CovTemplateType_HTMLDocument.xml";
    let export = |cf: &std::path::Path, out: &std::path::Path, platform: &str, strict: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.args(["cf", "export"])
            .arg(cf)
            .arg(out)
            .args(["--platform", platform]);
        if strict {
            cmd.arg("--fail-on-opaque");
        }
        let output = cmd.env("PATH", "").output().unwrap();
        assert!(output.status.success(), "{platform}: {output:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let row = report["export"]["storage"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["logical_name"] == key)
            .unwrap();
        assert_eq!(row["disposition"], "supported", "{platform}: {row}");
        assert_eq!(row["outputs"], serde_json::json!([]), "{platform}: {row}");
        assert!(
            !out.join("CommonTemplates/CovTemplateType_HTMLDocument")
                .exists()
        );
        assert_eq!(
            format!(
                "{:x}",
                Sha256::digest(fs::read(out.join(descriptor_path)).unwrap())
            ),
            proof["platforms"][platform]["descriptor_sha256"]
                .as_str()
                .unwrap()
        );
        report
    };
    for platform in ["8.3.27.2214", "8.5.1.1529"] {
        let full = temp.join(platform);
        export(&empty_cf, &full, platform, false);
        let cdi = fs::read_to_string(full.join("ConfigDumpInfo.xml")).unwrap();
        let rows: Vec<_> = cdi
            .lines()
            .filter(|line| line.contains("CommonTemplate.CovTemplateType_HTMLDocument.Template"))
            .collect();
        assert_eq!(rows, [proof["cdi_line"].as_str().unwrap()], "{platform}");

        let strict_out = temp.join(format!("strict-{platform}"));
        let report = export(&minimal, &strict_out, platform, true);
        assert_eq!(report["export"]["storage"]["opaque"], 0);
        assert_eq!(report["export"]["storage"]["failed"], 0);
        let mut strict_files = tree(&strict_out);
        assert!(
            strict_files.remove("Configuration.xml").is_some(),
            "{platform}: minimal configuration root must export Configuration.xml"
        );
        assert_eq!(
            strict_files,
            BTreeMap::from([(
                descriptor_path.to_owned(),
                fs::read(full.join(descriptor_path)).unwrap()
            )])
        );
    }
}

#[test]
fn native_root_85_scroll_compatibility_patch_preserves_the_complete_stored_body() {
    let set = coverage_paths::root().join("coverage/8.5.1.1150/corpus-form-settings");
    let metadata =
        fs::read_to_string(set.join("native/CommonForms/CovVerticalScrollAlways.xml")).unwrap();
    let uuid = metadata
        .split("<CommonForm uuid=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let cf = decode(&fs::read(set.join("configuration.cf.b64")).unwrap());
    let mut reader = StreamingReader::open_default(Cursor::new(cf)).unwrap();
    let position = reader
        .index()
        .entries
        .iter()
        .position(|entry| entry.name == format!("{uuid}.0"))
        .unwrap();
    let packed = reader.read_entry_data(position).unwrap().unwrap();
    let original = ibcmd_form_writer::parse_form_body_blob(&packed).unwrap();
    let fields = ibcmd_form_body::record_text::scan_braced_fields(&original.layout, 0).unwrap();
    assert_eq!(&original.layout[fields[0].clone()], "59");
    let start = fields.len() - 36;
    assert_eq!(&original.layout[fields[start + 22].clone()], "{59,0}");
    for (mode, qualifier, value) in [
        ("use", "1", "1"),
        ("useIfNecessary", "2", "2"),
        ("useWithoutStretch", "0", "3"),
    ] {
        let xml = format!(
            "<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\"><VerticalScroll>{mode}</VerticalScroll></Form>"
        );
        let updated =
            ibcmd_metadata_blob::pack_form_body_blob_from_form_xml_with_source_and_assets(
                &packed,
                xml.as_bytes(),
                None,
                None,
                None,
            )
            .unwrap();
        let actual = ibcmd_form_writer::parse_form_body_blob(&updated.blob).unwrap();
        let mut expected = original.clone();
        expected
            .layout
            .replace_range(fields[start + 15].clone(), value);
        expected
            .layout
            .replace_range(fields[start + 5].clone(), qualifier);
        assert_eq!(
            actual, expected,
            "{mode}: complete native body including opaque trailing fields"
        );
    }
}

#[test]
fn stored_nonperiodic_register_main_filter_matches_native_descriptor() {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext,
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::compatibility,
    };
    for (platform, version) in [("8.3.27.2342", "2.20"), ("8.5.1.1150", "2.21")] {
        let set = coverage_paths::root()
            .join("coverage")
            .join(platform)
            .join("informationregisters");
        let native = set.join("native");
        let path = "InformationRegisters/CovMainFilterOnPeriod_true.xml";
        let context = DescriptorContext::new(&native, version).unwrap();
        let object = context
            .index
            .objects
            .get("InformationRegister.CovMainFilterOnPeriod_true")
            .unwrap();
        let cf = decode(&fs::read(set.join("configuration.cf.b64")).unwrap());
        let mut reader = StreamingReader::open_default(Cursor::new(cf)).unwrap();
        let position = reader
            .index()
            .entries
            .iter()
            .position(|entry| entry.name == object.uuid)
            .unwrap();
        let packed = reader.read_entry_data(position).unwrap().unwrap();
        let row = ibcmd_cf::payload::decode_payload(
            PayloadEncoding::RawDeflate,
            &packed,
            ResourceLimits::default(),
        )
        .unwrap();
        let exported = export_descriptor(
            "InformationRegister",
            row.bytes(),
            &ExportContext {
                names: NameIndex::from_config_index(&context.index),
                version: version.into(),
                compat: compatibility(&context),
            },
        )
        .unwrap();
        assert_eq!(
            exported.as_bytes(),
            fs::read(native.join(path)).unwrap(),
            "{platform}/{path}: complete native descriptor"
        );
    }
}

#[test]
fn catalog_additional_indexes_compile_and_reexport_the_complete_native_body() {
    use crate::coverage_corpus::TempDirectory;
    for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
        let set = coverage_paths::root()
            .join("coverage")
            .join(platform)
            .join("corpus-catalog-additional-index");
        let native = set.join("native");
        let work = TempDirectory::new();
        let binary = env!("CARGO_BIN_EXE_ibcmd-rs");
        let cf = work.0.join("compiled.cf");
        let output = Command::new(binary)
            .args(["cf", "bootstrap", "--base-free"])
            .arg(&native)
            .arg(&cf)
            .args(["--platform", platform])
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{platform}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let exported = work.0.join("export");
        let output = Command::new(binary)
            .args(["cf", "export"])
            .arg(&cf)
            .arg(&exported)
            .args(["--source-version", version])
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{platform}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let target = "Catalogs/CovIndexedCatalog/Ext/AdditionalIndexes.xml";
        assert_eq!(
            fs::read(exported.join(target)).unwrap(),
            fs::read(native.join(target)).unwrap(),
            "{platform}: complete AdditionalIndexes.xml"
        );
    }
}

#[test]
fn mobile_permission_messages_round_trip_the_complete_configuration() {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_descriptor,
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::compatibility,
    };
    for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
        let native = coverage_paths::root()
            .join("coverage")
            .join(platform)
            .join("corpus-mobile-permission-messages/native");
        let expected = fs::read(native.join("Configuration.xml")).unwrap();
        let context = DescriptorContext::new(&native, version).unwrap();
        let row = compile_descriptor(
            "Configuration",
            std::path::Path::new("Configuration.xml"),
            &expected,
            &context,
        )
        .unwrap();
        let actual = export_descriptor(
            "Configuration",
            &row,
            &ExportContext {
                names: NameIndex::from_config_index(&context.index),
                version: version.into(),
                compat: compatibility(&context),
            },
        )
        .unwrap();
        assert_eq!(
            actual.as_bytes(),
            expected,
            "{platform}: complete Configuration.xml including permission description"
        );
        for mutation in 0..9 {
            let mut damaged = ibcmd_restructure::brace::parse_row(&row).unwrap();
            assert_eq!(mutate_mobile_permission_record(&mut damaged, mutation), 1);
            let bytes = ibcmd_restructure::brace::serialize_row(&damaged);
            assert!(
                export_descriptor(
                    "Configuration",
                    &bytes,
                    &ExportContext {
                        names: NameIndex::from_config_index(&context.index),
                        version: version.into(),
                        compat: compatibility(&context),
                    }
                )
                .is_err(),
                "{platform}: malformed mobile record {mutation} must refuse"
            );
        }
    }
}

fn mutate_mobile_permission_record(
    node: &mut ibcmd_restructure::brace::Brace,
    mutation: usize,
) -> usize {
    use ibcmd_restructure::brace::Brace;
    fn is_message(node: &Brace) -> bool {
        matches!(node, Brace::List(items) if matches!(items.as_slice(), [Brace::Atom(id), Brace::List(description)] if id == "0" && description.iter().any(|value| value.as_str() == Some("Coverage permission"))))
    }
    let is_target = is_message(node);
    let Brace::List(items) = node else {
        return 0;
    };
    if mutation == 6
        && let Some(position) = items.iter().position(is_message)
    {
        let message = items[position].clone();
        let pairs = items[1].as_atom().unwrap().parse::<usize>().unwrap();
        let tail = ibcmd_schema::configuration_mobile::functionality_tail_start(pairs).unwrap();
        items[tail] = Brace::num(2);
        items.push(message);
        return 1;
    }
    if is_target {
        match mutation {
            0 => items[0] = Brace::num(999),
            1 => items.push(Brace::num(0)),
            _ => {
                let Brace::List(description) = &mut items[1] else {
                    unreachable!()
                };
                match mutation {
                    2 => description[0] = Brace::num(2),
                    3 => {
                        description[0] = Brace::num(2);
                        description.extend([Brace::str("ru"), Brace::str("duplicate")]);
                    }
                    4 => description[1] = Brace::str(""),
                    5 => description[2] = Brace::num(7),
                    7 => {
                        description[2] =
                            Brace::str("different from the legacy capability description")
                    }
                    8 => description[2] = Brace::str("Coverage\r\n permission"),
                    _ => unreachable!(),
                }
            }
        }
        return 1;
    }
    items
        .iter_mut()
        .map(|item| mutate_mobile_permission_record(item, mutation))
        .sum()
}

#[test]
fn mobile_permission_control_variants_keep_complete_native_configuration_xml() {
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_descriptor,
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::compatibility,
    };
    // These edits reproduce the fourteen one-permission native controls and
    // the empty/multiple-description controls on both installed platforms.
    fn message(name: &str, content: Option<&str>) -> String {
        let description = match content {
            None => "\t\t\t\t\t<app:description/>".to_owned(),
            Some(content) => format!(
                "\t\t\t\t\t<app:description>\r\n\t\t\t\t\t\t<v8:item>\r\n\t\t\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t\t\t<v8:content>{content}</v8:content>\r\n\t\t\t\t\t\t</v8:item>\r\n\t\t\t\t\t</app:description>"
            ),
        };
        format!(
            "\t\t\t\t<app:permissionMessage>\r\n\t\t\t\t\t<app:permission>{name}</app:permission>\r\n{description}\r\n\t\t\t\t</app:permissionMessage>"
        )
    }
    for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
        let native = coverage_paths::root()
            .join("coverage")
            .join(platform)
            .join("corpus-mobile-permission-messages/native");
        let original =
            String::from_utf8(fs::read(native.join("Configuration.xml")).unwrap()).unwrap();
        let context = DescriptorContext::new(&native, version).unwrap();
        let start = original.find("\t\t\t\t<app:permissionMessage>").unwrap();
        let end = start
            + original[start..].find("</app:permissionMessage>").unwrap()
            + "</app:permissionMessage>".len();
        let mut variants = ibcmd_schema::configuration_mobile::PERMISSIONS
            .iter()
            .map(|(_, name)| message(name, Some("Coverage permission")))
            .collect::<Vec<_>>();
        variants.push(message("Biometrics", None));
        variants.push(format!(
            "{}\r\n{}",
            message("Biometrics", Some(" leading &amp; trailing ")),
            message("Camera", Some("line1\nline2 &lt;value&gt;"))
        ));
        for (case, fragment) in variants.iter().enumerate() {
            let mut expected = original.clone();
            expected.replace_range(start..end, fragment);
            let row = compile_descriptor(
                "Configuration",
                std::path::Path::new("Configuration.xml"),
                expected.as_bytes(),
                &context,
            )
            .unwrap();
            let actual = export_descriptor(
                "Configuration",
                &row,
                &ExportContext {
                    names: NameIndex::from_config_index(&context.index),
                    version: version.into(),
                    compat: compatibility(&context),
                },
            )
            .unwrap();
            assert_eq!(
                actual.as_bytes(),
                expected.as_bytes(),
                "{platform}: native control {case}, complete Configuration.xml"
            );
        }
    }
}
