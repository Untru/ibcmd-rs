//! CFE bootstrap and strict export without a base file, database or platform.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn command(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .env("PATH", "")
        .output()
        .unwrap()
}
fn report(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["ok"], true);
    value
}

#[test]
fn adopted_form_module_uses_only_the_exact_inherited_layout() {
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "ibcmd-cfe-module-layout-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    )));
    let source = scratch.0.join("extension");
    let main = scratch.0.join("main");
    fs::create_dir(&scratch.0).unwrap();
    let native = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/adopted/form_events/input.cfe");
    report(command(&[
        "--telemetry".as_ref(),
        "cf".as_ref(),
        "export".as_ref(),
        native.as_os_str(),
        source.as_os_str(),
        "--platform".as_ref(),
        "8.3.27".as_ref(),
        "--fail-on-opaque".as_ref(),
    ]));
    let form_path = Path::new("Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form.xml");
    let module_path = form_path.with_file_name("Form").join("Module.bsl");
    let complete = fs::read_to_string(source.join(form_path)).unwrap();
    let (prefix, body) = complete
        .split_once("\t<BaseForm version=\"2.20\">")
        .unwrap();
    let (base, _) = body.split_once("\t</BaseForm>").unwrap();
    let start = prefix.find("<Form ").unwrap();
    let end = start + prefix[start..].find('>').unwrap();
    let mut layout = prefix[..=end].to_string();
    for line in base.split_inclusive('\n') {
        layout.push_str(line.strip_prefix('\t').unwrap_or(line));
    }
    layout.push_str("</Form>");
    let layout = layout.replace(" callType=\"Before\"", "");

    let catalog = main.join("Catalogs/Справочник.xml");
    let form_descriptor = Path::new("Catalogs/Справочник/Forms/ФормаЭлемента.xml");
    let descriptor = main.join(form_descriptor);
    fs::create_dir_all(main.join(form_path).parent().unwrap()).unwrap();
    let wrapper = |body: &str| {
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">{body}</MetaDataObject>"#
        )
    };
    fs::write(main.join("Configuration.xml"), wrapper(r#"<Configuration uuid="b0000000-0000-4000-8000-000000000001"><Properties><Name>Main</Name><CompatibilityMode>Version8_3_27</CompatibilityMode></Properties></Configuration>"#)).unwrap();
    fs::write(&catalog, wrapper(r#"<Catalog uuid="b0000000-0000-4000-8000-000000000002"><Properties><Name>Справочник</Name></Properties></Catalog>"#)).unwrap();
    let base_descriptor = wrapper(
        r#"<Form uuid="b0000000-0000-4000-8000-000000000003"><Properties><Name>ФормаЭлемента</Name><FormType>Managed</FormType></Properties></Form>"#,
    );
    fs::write(&descriptor, &base_descriptor).unwrap();
    fs::write(main.join(form_path), &layout).unwrap();
    fs::remove_file(source.join(form_path)).unwrap();
    let authored = fs::read(source.join(&module_path)).unwrap();

    let cfe = scratch.0.join("module-only.cfe");
    let bootstrap = |output: &Path| {
        command(&[
            "--telemetry".as_ref(),
            "cf".as_ref(),
            "bootstrap".as_ref(),
            source.as_os_str(),
            output.as_os_str(),
            "--platform".as_ref(),
            "8.3.27".as_ref(),
            "--base-source".as_ref(),
            main.as_os_str(),
        ])
    };
    let export = |input: &Path, output: &Path| {
        report(command(&[
            "--telemetry".as_ref(),
            "cf".as_ref(),
            "export".as_ref(),
            input.as_os_str(),
            output.as_os_str(),
            "--platform".as_ref(),
            "8.3.27".as_ref(),
            "--base-source".as_ref(),
            main.as_os_str(),
            "--fail-on-opaque".as_ref(),
        ]));
    };
    let built = report(bootstrap(&cfe));
    assert_eq!(
        built["materialized_form_assets"],
        serde_json::json!([form_path.to_str().unwrap()])
    );
    assert!(!source.join(form_path).exists());
    let readback = scratch.0.join("readback");
    export(&cfe, &readback);
    assert_eq!(fs::read(readback.join(&module_path)).unwrap(), authored);
    assert!(
        fs::read_to_string(readback.join(form_path))
            .unwrap()
            .contains("<BaseForm version=\"2.20\">")
    );

    // EDT writes a UTF-8 signature even for an empty module-only adoption.
    // The native form stores text, so only the empty string has no module file.
    for (name, text) in [("whitespace", " \r\n"), ("empty", "")] {
        let module = format!("\u{feff}{text}");
        fs::write(source.join(&module_path), &module).unwrap();
        let output = scratch.0.join(format!("{name}.cfe"));
        let exported = scratch.0.join(name);
        let result = report(bootstrap(&output));
        assert_eq!(
            result["materialized_form_assets"],
            built["materialized_form_assets"]
        );
        export(&output, &exported);
        for path in [form_descriptor, form_path] {
            assert_eq!(
                fs::read(exported.join(path)).unwrap(),
                fs::read(readback.join(path)).unwrap()
            );
        }
        if text.is_empty() {
            assert!(!exported.join(&module_path).try_exists().unwrap());
        } else {
            assert_eq!(
                fs::read(exported.join(&module_path)).unwrap(),
                module.as_bytes()
            );
        }
    }
    fs::write(source.join(&module_path), authored).unwrap();

    let wrong = scratch.0.join("wrong-uuid.cfe");
    fs::write(
        &descriptor,
        base_descriptor.replace("000000000003", "000000000009"),
    )
    .unwrap();
    let failed = bootstrap(&wrong);
    assert!(!failed.status.success());
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("the form has a module but no Form.xml")
    );
    assert!(!wrong.exists());

    let ambiguous = scratch.0.join("ambiguous.cfe");
    fs::write(&descriptor, &base_descriptor).unwrap();
    let other = descriptor.with_file_name("Other.xml");
    let other_layout = other.with_extension("").join("Ext/Form.xml");
    fs::create_dir_all(other_layout.parent().unwrap()).unwrap();
    fs::write(other, base_descriptor.replace("ФормаЭлемента", "Other")).unwrap();
    fs::write(other_layout, layout).unwrap();
    let failed = bootstrap(&ambiguous);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("ambiguous main"));
    assert!(!ambiguous.exists());
}
#[test]
fn source_only_cfe_roundtrips_both_dialects_and_keeps_package_identity() {
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "ibcmd-cfe-cli-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    )));
    fs::create_dir(&scratch.0).unwrap();
    for (platform, fixture) in [("8.3.27", "native-8.3.27"), ("8.5.1.1150", "native-8.5.1")] {
        let source = scratch.0.join(fixture);
        fs::create_dir_all(source.join("Languages")).unwrap();
        let oracle = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-evidence/extension-empty")
            .join(fixture);
        fs::copy(
            oracle.join("Configuration.xml"),
            source.join("Configuration.xml"),
        )
        .unwrap();
        fs::copy(
            oracle.join("Language.xml"),
            source.join("Languages/Русский.xml"),
        )
        .unwrap();
        let mut outputs = Vec::new();
        for base_free in [false, true] {
            let output = scratch.0.join(format!("{fixture}-{base_free}.cfe"));
            let mut args = vec![
                "cf".as_ref(),
                "bootstrap".as_ref(),
                source.as_os_str(),
                output.as_os_str(),
                "--platform".as_ref(),
                platform.as_ref(),
            ];
            if base_free {
                args.push("--base-free".as_ref());
            }
            let built = report(command(&args));
            assert_eq!(built["storage_entries"], 3);
            assert_eq!(built["source_files"], 2);
            assert_eq!(built["metadata_files"], 2);
            assert_eq!(built["asset_files"], 0);
            assert_eq!(built["revision"], "format15");
            let inspect = report(command(&[
                "cf".as_ref(),
                "inspect".as_ref(),
                output.as_os_str(),
            ]));
            let names = inspect["elements"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["name"].as_str().unwrap())
                .collect::<Vec<_>>();
            assert!(names.contains(&"configinfo"));
            for name in ["root", "version", "versions"] {
                assert!(!names.contains(&name));
            }
            let back = scratch.0.join(format!("back-{fixture}-{base_free}"));
            let exported = report(command(&[
                "cf".as_ref(),
                "export".as_ref(),
                output.as_os_str(),
                back.as_os_str(),
                "--platform".as_ref(),
                platform.as_ref(),
                "--fail-on-opaque".as_ref(),
            ]));
            assert_eq!(exported["export"]["storage"]["failed"], 0);
            assert_eq!(exported["export"]["storage"]["opaque"], 0);
            for p in ["Configuration.xml", "Languages/Русский.xml"] {
                assert_eq!(
                    fs::read(back.join(p)).unwrap(),
                    fs::read(source.join(p)).unwrap()
                );
            }
            assert!(!back.join("ConfigDumpInfo.xml").exists());
            outputs.push(fs::read(output).unwrap());
        }
        assert_eq!(
            outputs[0], outputs[1],
            "the two source-only routes must compile the same CFE"
        );
    }
}

#[test]
fn common_module_edit_keeps_adopted_sparse_flags() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("ibcmd-cfe-adopted-module-{}", uuid::Uuid::new_v4())),
    );
    fs::create_dir(&scratch.0).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("crates/ibcmd-edt/tests/fixtures/extension-adoption/designer");
    let base = scratch.0.join("base.cfe");
    let tree = scratch.0.join("tree");
    let edited = scratch.0.join("edited.cfe");
    let back = scratch.0.join("back");
    let platform = "8.5.1.1150".as_ref();
    report(command(&[
        "cf".as_ref(),
        "bootstrap".as_ref(),
        source.as_os_str(),
        base.as_os_str(),
        "--platform".as_ref(),
        platform,
    ]));
    report(command(&[
        "cf".as_ref(),
        "export".as_ref(),
        base.as_os_str(),
        tree.as_os_str(),
        "--platform".as_ref(),
        platform,
    ]));
    let descriptor = "CommonModules/ImplicitModule.xml";
    let original = fs::read_to_string(tree.join(descriptor)).unwrap();
    assert!(original.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(!original.contains("<Privileged>"));
    let changed = original.replace("Implicit module", "Updated adopted module");
    assert_ne!(changed, original);
    fs::write(tree.join(descriptor), changed).unwrap();
    report(command(&[
        "cf".as_ref(),
        "load".as_ref(),
        tree.as_os_str(),
        edited.as_os_str(),
        "--base".as_ref(),
        base.as_os_str(),
        "--platform".as_ref(),
        platform,
    ]));
    report(command(&[
        "cf".as_ref(),
        "export".as_ref(),
        edited.as_os_str(),
        back.as_os_str(),
        "--platform".as_ref(),
        platform,
    ]));
    for path in [descriptor, "CommonModules/ImplicitModule/Ext/Module.bsl"] {
        assert_eq!(
            fs::read(tree.join(path)).unwrap(),
            fs::read(back.join(path)).unwrap()
        );
    }
}

#[test]
fn catalog_restrictions_resolve_a_reused_base_attribute_by_owner() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("ibcmd-cfe-role-owners-{}", std::process::id())));
    let main = scratch.0.join("base");
    let source = scratch.0.join("source");
    fs::create_dir_all(main.join("Catalogs")).unwrap();
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/extension_roots/roles/input.cfe");
    report(command(&[
        "cf".as_ref(),
        "export".as_ref(),
        template.as_os_str(),
        source.as_os_str(),
        "--platform".as_ref(),
        "8.3.27".as_ref(),
    ]));
    let rights = Path::new("Roles/ТестРасширение_Роль/Ext/Rights.xml");
    let empty = fs::read_to_string(source.join(rights)).unwrap();
    let md = |xml: &str| {
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">{xml}</MetaDataObject>"#
        )
    };
    for mode in [
        "unique",
        "shared",
        "reverse",
        "unused",
        "bare",
        "stale",
        "same-owner",
    ] {
        let mut owners = [("Alpha", "Begin", 0), ("Beta", "End", 1)];
        if mode == "reverse" {
            owners.reverse();
        }
        let mut declarations = String::new();
        let mut objects = String::new();
        for (owner, field, i) in owners {
            let suffix = if matches!(mode, "unique" | "stale") {
                i
            } else {
                0
            };
            declarations.push_str(&format!("<Catalog>{owner}</Catalog>"));
            let attr = format!(
                r#"<Attribute uuid="a0000000-0000-4000-8000-00000000002{suffix}"><Properties><Name>{field}</Name></Properties></Attribute>"#
            );
            let extra = if mode == "same-owner" && owner == "Alpha" {
                attr.replace("Begin", "Another")
            } else {
                String::new()
            };
            fs::write(main.join(format!("Catalogs/{owner}.xml")),md(&format!(
                r#"<Catalog uuid="a0000000-0000-4000-8000-00000000001{i}"><Properties><Name>{owner}</Name></Properties><ChildObjects>{attr}{extra}</ChildObjects></Catalog>"#
            ))).unwrap();
            match mode {
                "unused" => (),
                "bare" | "stale" => objects.push_str(&format!("<object><name>Catalog.{owner}.Attribute.{field}</name><right><name>View</name><value>true</value></right></object>")),
                _ => objects.push_str(&format!("<object><name>Catalog.{owner}</name><right><name>Read</name><value>true</value><restrictionByCondition><field>{field}</field><condition>WHERE TRUE</condition></restrictionByCondition></right></object>")),
            }
        }
        fs::write(main.join("Configuration.xml"),md(&format!(
            r#"<Configuration uuid="a0000000-0000-4000-8000-000000000001"><Properties><Name>Main</Name><CompatibilityMode>Version8_3_27</CompatibilityMode></Properties><ChildObjects>{declarations}</ChildObjects></Configuration>"#
        ))).unwrap();
        fs::write(
            source.join(rights),
            empty.replace("</Rights>", &format!("{objects}</Rights>")),
        )
        .unwrap();
        let built = scratch.0.join(format!("{mode}.cfe"));
        let out = scratch.0.join(mode);
        let result = command(&[
            "cf".as_ref(),
            "bootstrap".as_ref(),
            "--platform".as_ref(),
            "8.3.27".as_ref(),
            "--base-source".as_ref(),
            main.as_os_str(),
            "--source-cfe".as_ref(),
            template.as_os_str(),
            source.as_os_str(),
            built.as_os_str(),
        ]);
        let diagnostic = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        if matches!(mode, "bare" | "same-owner") {
            assert!(!result.status.success() && !built.exists(), "{mode}");

            assert!(
                diagnostic.contains("ambiguous main-configuration reference UUID")
                    && diagnostic.contains("Catalog.Alpha.Attribute"),
                "{diagnostic}"
            );
            continue;
        }
        assert!(result.status.success(), "{mode}: {}", diagnostic);
        if mode == "stale" {
            let path = main.join("Catalogs/Beta.xml");
            let body = fs::read_to_string(&path).unwrap();
            fs::write(path, body.replace("000000000021", "000000000020")).unwrap();
        }
        let exported = command(&[
            "cf".as_ref(),
            "export".as_ref(),
            "--platform".as_ref(),
            "8.3.27".as_ref(),
            "--base-source".as_ref(),
            main.as_os_str(),
            built.as_os_str(),
            out.as_os_str(),
        ]);
        if mode == "stale" {
            let message = format!(
                "{}{}",
                String::from_utf8_lossy(&exported.stdout),
                String::from_utf8_lossy(&exported.stderr)
            );
            assert!(!exported.status.success() && !out.exists(), "{message}");
            assert!(message.contains("ambiguous main-configuration reference UUID a0000000-0000-4000-8000-000000000020"), "{message}");
            continue;
        }
        report(exported);
        let xml = fs::read_to_string(out.join(rights)).unwrap();
        if mode == "unused" {
            assert!(!xml.contains("<field>"));
            continue;
        }
        assert_eq!(xml.matches("<field>").count(), 2);
        for (owner, field, _) in owners {
            let object = xml
                .split("<object>")
                .skip(1)
                .map(|s| s.split_once("</object>").unwrap().0)
                .find(|s| s.contains(&format!("<name>Catalog.{owner}</name>")))
                .unwrap();
            assert!(
                object.contains(&format!("<field>{field}</field>")),
                "{mode}: {object}"
            );
        }
    }
}

#[test]
fn adopted_catalog_without_matching_base_uuid_exports_with_base_source() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/external/adopted/orphan_no_base");
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/empty-xml-8.3.27");
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "ibcmd-orphan-adopted-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    )));
    let out = scratch.0.join("export");
    fs::create_dir(&scratch.0).unwrap();

    report(command(&[
        "cf".as_ref(),
        "export".as_ref(),
        fixture.join("input.cfe").as_os_str(),
        out.as_os_str(),
        "--platform".as_ref(),
        "8.3.27".as_ref(),
        "--base-source".as_ref(),
        base.as_os_str(),
        "--fail-on-opaque".as_ref(),
    ]));

    for rel in [
        "Configuration.xml",
        "Catalogs/OrphanByUuid.xml",
        "Catalogs/OrphanNoUuid.xml",
    ] {
        let expected = fs::read(fixture.join(rel)).unwrap();
        let actual = fs::read(out.join(rel)).unwrap();
        assert_eq!(actual, expected, "{rel} differed from native 8.3.27 export");
    }
}
