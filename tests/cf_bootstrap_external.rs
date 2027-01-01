//! `cf bootstrap --base-free` of an external data processor or report from
//! its XML tree alone (issue #438): a fixture package exported, built back
//! from the tree with no base, and exported again gives the same tree --
//! also with every identity and the name changed, a form path into the
//! object, and a name the seed's own children have.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "ibcmd-cf-bootstrap-external-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ibcmd(args: &[&Path]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    for arg in args {
        command.arg(arg);
    }
    command.output().unwrap()
}

fn export(file: &Path, tree: &Path) {
    let out = ibcmd(&[
        Path::new("cf"),
        Path::new("export"),
        file,
        tree,
        Path::new("--overwrite"),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.push((relative, fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn bootstrap(tree: &Path, output: &Path) -> std::process::Output {
    ibcmd(&[
        Path::new("cf"),
        Path::new("bootstrap"),
        Path::new("--base-free"),
        Path::new("--platform"),
        Path::new("8.3.27"),
        tree,
        output,
    ])
}

fn build(tree: &Path, output: &Path) {
    let built = bootstrap(tree, output);
    assert!(
        built.status.success(),
        "{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
}

fn round_trip(fixture: &str, suffix: &str, tag: &str) {
    let scratch = Scratch::new(tag);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
    let tree = scratch.0.join("tree");
    export(&fixture, &tree);
    let output = scratch.0.join(format!("built.{suffix}"));
    build(&tree, &output);
    let back = scratch.0.join("back");
    export(&output, &back);
    assert_eq!(files(&tree), files(&back));
}

#[test]
fn a_processor_builds_from_its_tree_alone() {
    round_trip(
        "tests/fixtures/external/test_processor/input.epf",
        "epf",
        "processor",
    );
}

#[test]
fn a_report_builds_from_its_tree_alone() {
    round_trip(
        "tests/fixtures/external/test_report/input.erf",
        "erf",
        "report",
    );
}

#[test]
fn package_builds_report_a_dropped_form_handler_once() {
    let scratch = crate::common::temp_dir("package-handler-slots");
    fs::create_dir(&*scratch).unwrap();
    for (fixture, suffix, form) in [
        ("test_processor", "epf", "ТестОбработка/Forms/Форма"),
        ("test_report", "erf", "ТестОтчет/Forms/ФормаОтчета"),
        (
            "adopted/form_events",
            "cfe",
            "Catalogs/Справочник/Forms/ФормаЭлемента",
        ),
    ] {
        let base = crate::common::fixture(fixture).join(format!("input.{suffix}"));
        let tree = scratch.join(suffix);
        export(&base, &tree);
        let relative = format!("{form}/Ext/Form.xml");
        let path = tree.join(&relative);
        let original = fs::read_to_string(&path).unwrap();
        let edited = if suffix == "cfe" {
            original.replacen(
                "<Events>",
                r#"<Events><Event name="OnOpen" callType="Before">Discarded</Event>"#,
                1,
            )
        } else {
            original.replace(
                "<Attributes>",
                r#"<Events><Event name="OnOpen">Discarded</Event><Event name="OnOpen">Kept</Event></Events><Attributes>"#,
            )
        };
        assert_ne!(original, edited);
        fs::write(&path, &edited).unwrap();
        let check = |value: &serde_json::Value| {
            let warnings = value["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|item| item.as_str().or_else(|| item["message"].as_str()))
                .filter(|message| message.contains(&relative))
                .collect::<Vec<_>>();
            assert_eq!(warnings.len(), 1, "{value}");
            assert!(warnings[0].contains("Discarded") && warnings[0].contains("OnOpen"));
        };
        for operation in ["bootstrap", "load", "import"] {
            // Standalone --out does not admit adopted identities.
            if suffix == "cfe" && operation == "import" {
                continue;
            }
            let output = scratch.join(format!("{operation}.{suffix}"));
            let receipt = scratch.join(format!("{suffix}.json"));
            let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
            match operation {
                "load" => {
                    command
                        .args(["cf", "load"])
                        .arg(&tree)
                        .arg(&output)
                        .arg("--base")
                        .arg(&base);
                }
                "bootstrap" => {
                    command.args(["cf", "bootstrap", "--platform", "8.3.27"]);
                    if suffix != "cfe" {
                        command.arg("--base-free");
                    }
                    command.arg(&tree).arg(&output);
                }
                _ => {
                    let owner = form.split('/').next().unwrap();
                    command
                        .args(["infobase", "config", "import", "--out"])
                        .arg(&output)
                        .args(["--platform", "8.3.27.2214", "--report"])
                        .arg(&receipt)
                        .arg(tree.join(format!("{owner}.xml")));
                }
            }
            let result = command.output().unwrap();
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(result.status.success(), "{suffix} {operation}: {stderr}");
            let json = if operation == "import" {
                assert_eq!(stderr.matches("Discarded").count(), 1);
                fs::read(&receipt).unwrap()
            } else {
                result.stdout
            };
            check(&serde_json::from_slice(&json).unwrap());
            let back = scratch.join(format!("back-{operation}-{suffix}"));
            export(&output, &back);
            let xml = fs::read_to_string(back.join(&relative)).unwrap();
            assert!(!xml.contains("Discarded"));
            if suffix == "cfe" {
                assert_eq!(xml, original);
            } else {
                assert!(xml.contains(r#"<Event name="OnOpen">Kept</Event>"#));
            }
        }
        if suffix == "cfe" {
            // First-install preflight requires a maintained extension version.
            let root = tree.join("Configuration.xml");
            let xml = fs::read_to_string(&root).unwrap();
            fs::write(root, xml.replace("<Version/>", "<Version>1.0</Version>")).unwrap();
            let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args([
                    "extension-first-install-check",
                    "--platform-profile",
                    "platform-8.3.27.2214",
                    "--source-dir",
                ])
                .arg(&tree)
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&result.stderr);
            assert!(result.status.success(), "{stderr}");
            assert_eq!(stderr.matches("Discarded").count(), 1);
            check(&serde_json::from_slice(&result.stdout).unwrap());
        }
    }
}

/// Historical public native trees are independent input to the drop-in
/// route; the 85 trees were also opened/exported by exact native 1529.
#[test]
fn dropin_combined_external_packages_preserve_frozen_native_source() {
    use sha2::{Digest, Sha256};

    let scratch = crate::common::temp_dir("dropin-combined-external");
    fs::create_dir(&*scratch).unwrap();
    // CI uses the pinned public fixture submodule. A compact worktree may
    // point at another copy only if each immutable source digest matches.
    let coverage = std::env::var_os("IBCMD_RS_TEST_EXTERNAL_COVERAGE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1c-fixtures/coverage")
        });
    for (profile, oracle, suffix, sha) in [
        (
            "8.3.27.2214",
            "8.3.27.2342",
            "epf",
            "49e65f401735560d93218aa70fc899076784d15c9ab239f1c186a77b1113724f",
        ),
        (
            "8.3.27.2214",
            "8.3.27.2342",
            "erf",
            "c2129b4035be8e1c620b1742f480b3a30927ca71a0d0997eaa5002cfe2b601ed",
        ),
        (
            "8.5.1.1529",
            "8.5.1.1150",
            "epf",
            "c96bfa14caa94c86945594bd2b5faa4e909cb7b46e0b062d3eafe9d453ef8ca9",
        ),
        (
            "8.5.1.1529",
            "8.5.1.1150",
            "erf",
            "435c461478bc43b7f6537578f94878978a9df9d323ac5452f05256df18d4af56",
        ),
    ] {
        let source = coverage
            .join(oracle)
            .join("external")
            .join(format!("combined-{suffix}"))
            .join("native/CovCombined.xml");
        let expected = fs::read(&source).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&expected)), sha);
        let output = scratch.join(format!("{profile}.{suffix}"));
        let rendered = scratch.join(format!("{profile}-{suffix}"));
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "import", "--out"])
            .arg(&output)
            .args(["--platform", profile])
            .arg(&source)
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{profile} {suffix}: {}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(&output)
            .arg(&rendered)
            .args(["--platform", profile])
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{profile} {suffix}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            files(&rendered),
            vec![("CovCombined.xml".into(), expected.clone())]
        );
        assert_eq!(fs::read(&source).unwrap(), expected);
        println!(
            "{profile} {suffix}: exact retained native source, {} bytes",
            expected.len()
        );
    }
}

/// The tree's own identities, in order of first appearance: object uuids
/// and the ids of its contained and generated types. Platform class ids
/// (`<xr:ClassId>`) stay.
fn uuids(tree: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for (_, bytes) in files(tree) {
        let text = String::from_utf8_lossy(&bytes);
        for opener in ["uuid=\"", "<xr:ObjectId>", "<xr:TypeId>", "<xr:ValueId>"] {
            for piece in text.split(opener).skip(1) {
                let id = piece.get(..36).unwrap_or_default().to_ascii_lowercase();
                if id.len() == 36 && !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}

/// `tree` exported from `fixture` with every uuid replaced by a fresh one and
/// the object renamed from `from` to `to`, in the files and their paths.
fn renamed_tree(fixture: &str, scratch: &Path, from: &str, to: &str) -> PathBuf {
    let exported = scratch.join("exported");
    export(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture),
        &exported,
    );
    let fresh = uuids(&exported)
        .into_iter()
        .enumerate()
        .map(|(index, id)| {
            (
                id,
                format!("5eed{index:04x}-0000-4000-8000-00000000{index:04x}"),
            )
        })
        .collect::<Vec<_>>();
    let tree = scratch.join("tree");
    for (relative, bytes) in files(&exported) {
        let mut text = String::from_utf8(bytes).unwrap();
        for (old, new) in &fresh {
            text = text.replace(old.as_str(), new);
        }
        // Paths and the root's own name; the tabular section attribute and
        // the template keep theirs.
        for (old, new) in [
            (format!("<Name>{from}</Name>"), format!("<Name>{to}</Name>")),
            (format!(".{from}<"), format!(".{to}<")),
            (format!(".{from}."), format!(".{to}.")),
            (format!(".{from}\""), format!(".{to}\"")),
        ] {
            text = text.replacen(&old, &new, usize::MAX);
        }
        let path = tree.join(relative.replacen(from, to, 1));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    tree
}

/// The root's attribute `Строка` on the form, so its data path steps
/// through the object's own type.
fn add_object_field(tree: &Path, name: &str) {
    let form = tree.join(format!("{name}/Forms/Форма/Ext/Form.xml"));
    let text = fs::read_to_string(&form).unwrap();
    let field = "\t<ChildItems>\r\n\t\t<InputField name=\"Строка\" id=\"2\">\r\n\
                 \t\t\t<DataPath>Объект.Строка</DataPath>\r\n\
                 \t\t\t<ContextMenu name=\"СтрокаКонтекстноеМеню\" id=\"3\"/>\r\n\
                 \t\t\t<ExtendedTooltip name=\"СтрокаРасширеннаяПодсказка\" id=\"4\"/>\r\n\
                 \t\t</InputField>\r\n\t</ChildItems>\r\n\t<Attributes>";
    assert!(text.contains("\t<Attributes>"));
    fs::write(&form, text.replacen("\t<Attributes>", field, 1)).unwrap();
}

/// The unpacked text of a storage entry.
fn entry_text(file: &Path, entry: &str, scratch: &Path) -> String {
    let dir = scratch.join(entry);
    let out = ibcmd(&[
        Path::new("cf"),
        Path::new("extract"),
        file,
        Path::new(entry),
        &dir,
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(fs::read(dir.join("unpacked.bin")).unwrap()).unwrap()
}

/// The text between `<tag>` and `</tag>` after `after` in `xml`.
fn value_after<'a>(xml: &'a str, after: &str, tag: &str) -> &'a str {
    let from = xml.find(after).unwrap();
    let start = from + xml[from..].find(&format!("<{tag}>")).unwrap() + tag.len() + 2;
    let end = start + xml[start..].find(&format!("</{tag}>")).unwrap();
    &xml[start..end]
}

fn renamed_processor_builds(name: &str, tag: &str) {
    let scratch = Scratch::new(tag);
    let tree = renamed_tree(
        "tests/fixtures/external/test_processor/input.epf",
        &scratch.0,
        "ТестОбработка",
        name,
    );
    add_object_field(&tree, name);
    let output = scratch.0.join("built.epf");
    build(&tree, &output);
    let back = scratch.0.join("back");
    export(&output, &back);
    assert_eq!(files(&tree), files(&back));

    let root = fs::read_to_string(tree.join(format!("{name}.xml"))).unwrap();
    let attribute = root
        .split("<Attribute uuid=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let type_id = value_after(&root, "category=\"Object\"", "xr:TypeId");
    assert!(attribute.starts_with("5eed") && type_id.starts_with("5eed"));
    let copyinfo = entry_text(&output, "copyinfo", &scratch.0);
    assert!(
        copyinfo.contains(&format!("{{0,{attribute}}},{type_id},")),
        "{copyinfo}"
    );
}

#[test]
fn a_processor_with_new_identities_keeps_its_form_paths() {
    renamed_processor_builds("НоваяОбработка", "fresh");
}

#[test]
fn a_processor_may_take_the_name_of_a_seed_child() {
    renamed_processor_builds("Число", "child-name");
}

#[test]
fn a_report_with_new_identities_builds() {
    let scratch = Scratch::new("fresh-report");
    let tree = renamed_tree(
        "tests/fixtures/external/test_report/input.erf",
        &scratch.0,
        "ТестОтчет",
        "НовыйОтчет",
    );
    let output = scratch.0.join("built.erf");
    build(&tree, &output);
    let back = scratch.0.join("back");
    export(&output, &back);
    assert_eq!(files(&tree), files(&back));
    assert!(back.join("НовыйОтчет.xml").is_file());
}

#[test]
fn a_reference_to_the_configuration_is_refused_without_output() {
    let scratch = Scratch::new("refused");
    let tree = renamed_tree(
        "tests/fixtures/external/test_processor/input.epf",
        &scratch.0,
        "ТестОбработка",
        "СоСсылкой",
    );
    let root = tree.join("СоСсылкой.xml");
    let text = fs::read_to_string(&root).unwrap();
    fs::write(
        &root,
        text.replacen(
            "<v8:Type>xs:string</v8:Type>",
            "<v8:Type>cfg:CatalogRef.Валюты</v8:Type>",
            1,
        ),
    )
    .unwrap();
    let output = scratch.0.join("built.epf");
    let refused = bootstrap(&tree, &output);
    let report = String::from_utf8_lossy(&refused.stdout).into_owned()
        + &String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "{report}");
    assert!(report.contains("cfg:CatalogRef.Валюты"), "{report}");
    assert!(!output.exists());
}

/// A form path through a platform object (a standard period) is refused
/// after the load, and the refused build leaves no file.
#[test]
fn an_unmeasured_form_step_is_refused_without_output() {
    let scratch = Scratch::new("platform-step");
    let tree = renamed_tree(
        "tests/fixtures/external/test_processor/input.epf",
        &scratch.0,
        "ТестОбработка",
        "СПериодом",
    );
    let form = tree.join("СПериодом/Forms/Форма/Ext/Form.xml");
    let text = fs::read_to_string(&form).unwrap();
    let text = text
        .replacen(
            "\t<Attributes>",
            "\t<ChildItems>\r\n\t\t<InputField name=\"Начало\" id=\"2\">\r\n\
             \t\t\t<DataPath>Период.StartDate</DataPath>\r\n\
             \t\t\t<ContextMenu name=\"НачалоКонтекстноеМеню\" id=\"3\"/>\r\n\
             \t\t\t<ExtendedTooltip name=\"НачалоРасширеннаяПодсказка\" id=\"4\"/>\r\n\
             \t\t</InputField>\r\n\t</ChildItems>\r\n\t<Attributes>",
            1,
        )
        .replacen(
            "\t</Attributes>",
            "\t\t<Attribute name=\"Период\" id=\"5\">\r\n\t\t\t<Type>\r\n\
             \t\t\t\t<v8:Type>v8:StandardPeriod</v8:Type>\r\n\t\t\t</Type>\r\n\
             \t\t</Attribute>\r\n\t</Attributes>",
            1,
        );
    fs::write(&form, text).unwrap();
    let output = scratch.0.join("built.epf");
    let refused = bootstrap(&tree, &output);
    let report = String::from_utf8_lossy(&refused.stdout).into_owned()
        + &String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "{report}");
    assert!(report.contains("StartDate"), "{report}");
    assert!(!output.exists());
}

#[test]
fn xml_221_processor_uses_the_native_85_container() {
    let scratch = Scratch::new("processor-85");
    let tree = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage/8.5.1.1150/external/combined-epf/native");
    let output = scratch.0.join("built.epf");
    let build = |platform: &str, target: &str| {
        ibcmd(&[
            Path::new("cf"),
            Path::new("bootstrap"),
            Path::new("--base-free"),
            Path::new("--platform"),
            Path::new(platform),
            Path::new("--target-profile"),
            Path::new(target),
            &tree,
            &output,
        ])
    };
    for (platform, target, option) in [
        ("8.5.1.1150", "platform-8.3.27.2214", "--target-profile"),
        ("8.5.1.1529", "platform-8.5.1.1150", "--platform"),
    ] {
        let refused = build(platform, target);
        assert!(!refused.status.success());
        let report: serde_json::Value = serde_json::from_slice(&refused.stderr).unwrap();
        assert_eq!(
            report["errors"][0]["code"],
            "bootstrap_option_not_supported"
        );
        assert!(
            report["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains(option)
        );
        assert!(!output.exists());
    }
    let built = build("8.5.1.1150", "platform-8.5.1.1150");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&built.stdout).unwrap();
    assert_eq!(report["target_profile"], "platform-8.5.1.1150");
    assert_eq!(
        entry_text(&output, "version", &scratch.0),
        "\u{feff}{\r\n{216,0,\r\n{80501,0}\r\n}\r\n}"
    );
    let output_1529 = scratch.0.join("built-1529.epf");
    let built_1529 = ibcmd(&[
        Path::new("cf"),
        Path::new("bootstrap"),
        Path::new("--base-free"),
        Path::new("--platform"),
        Path::new("8.5.1.1529"),
        &tree,
        &output_1529,
    ]);
    assert!(
        built_1529.status.success(),
        "{}",
        String::from_utf8_lossy(&built_1529.stderr)
    );
    let report_1529: serde_json::Value = serde_json::from_slice(&built_1529.stdout).unwrap();
    assert_eq!(report_1529["target_profile"], "platform-8.5.1.1529");
}
