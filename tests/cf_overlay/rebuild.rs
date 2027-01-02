//! The oracle for a changed form is the body of a fresh bootstrap.
use super::{decode, deflate};
use crate::common;
use crate::v009_cfe_and_forms::{HEAD, minimal_config_xml, minimal_language_xml};
use ibcmd_metadata_model::metadata_model::root::{ConfigurationShape, export::stored_shape};
use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const KEY: &str = "c1000000-0000-4000-8000-000000000050.0";
const OTHER: &str = "c1000000-0000-4000-8000-000000000051.0";
const FORM: &str = "CommonForms/Probe/Ext/Form.xml";

fn success(output: Output) {
    assert!(
        output.status.success(),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn unchanged(output: Output) {
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    success(output);
    assert!(report.get("warnings").is_none(), "{report}");
    let overlay = &report["overlay"];
    assert!(overlay["changes"].as_array().unwrap().is_empty());
    assert_eq!(overlay["preserved_entries"], overlay["base_entries"]);
    assert_eq!(overlay["requested_entries"], 1);
    assert_eq!(overlay["versions_updated"], false);
    assert_eq!(overlay["configinfo_updated"], false);
}

fn bootstrap(tree: &Path, out: &Path, platform: &str) {
    success(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "bootstrap", "--base-free", "--platform", platform])
            .arg(tree)
            .arg(out)
            .output()
            .unwrap(),
    );
}

fn export(input: &Path, tree: &Path, platform: &str) {
    success(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export", "--platform", platform])
            .arg(input)
            .arg(tree)
            .output()
            .unwrap(),
    );
}

fn overlay(input: &Path, out: &Path, xml: &Path, key: &str, platform: &str) -> Output {
    overlay_batch(input, out, &[(key, xml)], Some(platform))
}

fn overlay_batch(
    input: &Path,
    out: &Path,
    forms: &[(&str, &Path)],
    platform: Option<&str>,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command.args(["cf", "overlay"]).arg(input).arg(out);
    if let Some(platform) = platform {
        command.args(["--platform", platform]);
    }
    for (key, xml) in forms {
        command
            .arg("--form-xml")
            .arg(format!("{key}={}", xml.display()));
    }
    command.output().unwrap()
}

fn rows_overlay(
    rows: &Path,
    out: &Path,
    xml: &Path,
    platform: &str,
    base: Option<&Path>,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .args(["rows", "overlay", "--rows-dir"])
        .arg(rows)
        .arg("--rows-out")
        .arg(out)
        .args(["--platform", platform, "--form-xml"])
        .arg(format!("{KEY}={}", xml.display()));
    if let Some(base) = base {
        command.arg("--base-cf").arg(base);
    }
    command.output().unwrap()
}

fn check_upgrade(output: Output, key: &str) {
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    success(output);
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|warning| {
                let text = warning.as_str().unwrap();
                text.contains(key) && text.contains("8.5 layout")
            }),
        "{report}"
    );
}

fn assert_full_repack(base: &Path, noop: &Path) {
    let expected = noop.with_extension("full");
    let archive = decode(&fs::read(base).unwrap(), "full repack");
    ibcmd_cf::writer::publish_repacked_new(
        &archive,
        &expected,
        ibcmd_core::limits::ResourceLimits::default(),
    )
    .unwrap();
    assert_eq!(fs::read(noop).unwrap(), fs::read(expected).unwrap());
}

fn assert_retained(before: &Path, after: &Path, key: &str) {
    let before = decode(&fs::read(before).unwrap(), "stored");
    let after = decode(&fs::read(after).unwrap(), "retained");
    assert_eq!(
        before.entry(key).unwrap().packed_payload(),
        after.entry(key).unwrap().packed_payload(),
        "{key}"
    );
}

fn rejected(output: Output, out: &Path, reason: &str) -> String {
    let message = format!(
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success() && !out.exists(), "{message}");
    assert!(message.contains(reason), "{message}");
    message
}

fn tree(root: &Path, version: &str, mode: &str) {
    for dir in ["Languages", "Roles", "CommonForms/Probe/Ext"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let write = |path: &str, xml: String| {
        fs::write(
            root.join(path),
            xml.replace("2.20", version).replace("Version8_3_27", mode),
        )
        .unwrap()
    };
    write(
        "Configuration.xml",
        minimal_config_xml(
            "c1000000-0000-4000-8000-000000000001",
            "Overlay",
            "<Role>Reader</Role><CommonForm>Probe</CommonForm>",
        ),
    );
    write(
        "Languages/Russian.xml",
        minimal_language_xml("c1000000-0000-4000-8000-000000000010"),
    );
    write(
        "Roles/Reader.xml",
        format!(
            r#"{HEAD}
<Role uuid="c1000000-0000-4000-8000-000000000020"><Properties>
<Name>Reader</Name><Synonym/><Comment/></Properties></Role></MetaDataObject>"#
        ),
    );
    let id = KEY.strip_suffix(".0").unwrap();
    write(
        "CommonForms/Probe.xml",
        format!(
            r#"{HEAD}
<CommonForm uuid="{id}"><Properties><Name>Probe</Name><Synonym/><Comment/>
<FormType>Managed</FormType></Properties></CommonForm></MetaDataObject>"#
        ),
    );
    let attribute = |name: &str, id: usize| {
        format!(
            r#"<Attribute name="{name}" id="{id}"><Type>
<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>20</v8:Length>
<v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type></Attribute>"#
        )
    };
    write(
        FORM,
        format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="2.20">
<Title><v8:item><v8:lang>ru</v8:lang><v8:content>BeforeTitle</v8:content></v8:item></Title>
<AutoTitle>false</AutoTitle>
<AutoCommandBar name="FormCommandBar" id="-1"/>
<Events><Event name="OnOpen">OpenProbe</Event></Events>
<ChildItems>
<InputField name="Field" id="1"><DataPath>First</DataPath>
<ContextMenu name="FieldMenu" id="2"/><ExtendedTooltip name="FieldTip" id="3"/></InputField>
<Button name="Press" id="4"><Type>UsualButton</Type>
<UserVisible><xr:Common>true</xr:Common><xr:Value name="Role.Reader">false</xr:Value></UserVisible>
<CommandName>Form.Command.Run</CommandName><ExtendedTooltip name="PressTip" id="5"/></Button>
</ChildItems>
<Attributes>{}{}</Attributes>
<Commands><Command name="Run" id="1"><Action>RunProbe</Action></Command></Commands>
</Form>"#,
            attribute("First", 1),
            attribute("Second", 2)
        ),
    );
}

fn add_other(src: &Path) {
    let config = src.join("Configuration.xml");
    let original = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        original.replace(
            "<CommonForm>Probe</CommonForm>",
            "<CommonForm>Probe</CommonForm><CommonForm>Other</CommonForm>",
        ),
    )
    .unwrap();
    fs::create_dir_all(src.join("CommonForms/Other/Ext")).unwrap();
    let descriptor = fs::read_to_string(src.join("CommonForms/Probe.xml")).unwrap();
    fs::write(
        src.join("CommonForms/Other.xml"),
        descriptor
            .replace("Probe", "Other")
            .replace(KEY.trim_end_matches(".0"), OTHER.trim_end_matches(".0")),
    )
    .unwrap();
    fs::copy(src.join(FORM), src.join("CommonForms/Other/Ext/Form.xml")).unwrap();
}

fn set_button_importance(src: &Path) {
    let xml = fs::read_to_string(src.join(FORM)).unwrap();
    fs::write(
        src.join(FORM),
        xml.replace(
            "</CommandName>",
            "</CommandName><ButtonImportance>Supplementary</ButtonImportance>",
        ),
    )
    .unwrap();
}

fn layout(file: &Path, key: &str) -> String {
    let archive = decode(&fs::read(file).unwrap(), "form layout");
    ibcmd_form_writer::parse_form_body_blob(archive.entry(key).unwrap().packed_payload())
        .unwrap()
        .layout
}

fn body(file: &Path, key: &str) -> Vec<u8> {
    decode(&fs::read(file).unwrap(), "overlay body")
        .entry(key)
        .unwrap()
        .unpacked_payload()
        .to_vec()
}

fn configuration_shape(file: &Path) -> ConfigurationShape {
    let root =
        ibcmd_restructure::configuration_service::parse_root_plain(&body(file, "root")).unwrap();
    let descriptor = body(file, &root.configuration_uuid);
    stored_shape(&ibcmd_restructure::brace::parse_row(&descriptor).unwrap()).unwrap()
}

// Add insignificant spacing outside the module. Every real edit must discard
// this marker, even when the old range writer could change the requested slot.
fn mark(input: &Path, output: &Path) {
    rewrite_form(input, output, |bytes| {
        let mut plain = bytes.to_vec();
        let at = plain.iter().position(|b| *b == b',').unwrap();
        plain.insert(at + 1, b' ');
        plain
    });
}

fn rewrite_form(input: &Path, output: &Path, rewrite: impl Fn(&[u8]) -> Vec<u8>) {
    rewrite_rows(input, output, |key, bytes| match key {
        KEY => Some(rewrite(bytes)),
        OTHER => Some(b"unreadable unselected form".to_vec()),
        _ => None,
    });
}

fn rewrite_rows(input: &Path, output: &Path, rewrite: impl Fn(&str, &[u8]) -> Option<Vec<u8>>) {
    let archive = decode(&fs::read(input).unwrap(), "rewrite rows");
    let entries = archive
        .image()
        .entries()
        .iter()
        .map(|entry| {
            let key = entry.logical_key().as_str();
            let bytes = rewrite(key, entry.unpacked_payload())
                .map(|plain| deflate(&plain))
                .unwrap_or_else(|| entry.packed_payload().to_vec());
            Format15Element::named(key, Some(bytes))
        })
        .collect();
    fs::write(
        output,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
}

#[test]
fn edited_form_reports_opaque_available_types_reset() {
    let dir = common::Scratch::new("overlay-opaque");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let base = dir.join("stored.cf");
    let platform = "8.3.27";
    tree(&src, "2.20", "Version8_3_27");
    bootstrap(&src, &fresh, platform);
    rewrite_form(&fresh, &base, |bytes| {
        let text = std::str::from_utf8(bytes).unwrap();
        let slot = ibcmd_form_schema::FormInputFieldExtendedOptionSlot::AvailableTypes.index();
        let offsets = text
            .match_indices("{36,")
            .filter_map(|(start, _)| {
                let fields = ibcmd_1c_text::split_1c_braced_fields(text, start)?;
                let value = fields.get(slot)?.trim();
                (value == r#"{"Pattern"}"#)
                    .then(|| value.as_ptr() as usize - text.as_ptr() as usize)
            })
            .collect::<Vec<_>>();
        assert_eq!(offsets.len(), 1);
        let (prefix, tail) = text.split_at(offsets[0]);
        format!(
            "{prefix}{}",
            tail.replacen(r#"{"Pattern"}"#, r#"{"Pattern",{"?"}}"#, 1)
        )
        .into_bytes()
    });
    let tree_out = dir.join("export");
    // Use the known visible XML. A full export of the injected opaque
    // value has its own completeness policy, independent of overlay.
    export(&fresh, &tree_out, platform);
    let xml = fs::read_to_string(tree_out.join(FORM)).unwrap();
    assert!(!xml.contains("AvailableTypes"));
    fs::write(src.join(FORM), xml.replace("BeforeTitle", "AfterTitle")).unwrap();
    let output = overlay(
        &base,
        &dir.join("edited.cf"),
        &src.join(FORM),
        KEY,
        platform,
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    success(output);
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|warning| {
                let text = warning.as_str().unwrap();
                [KEY, "reset", "InputField", "id=1 ", "AvailableTypes"]
                    .iter()
                    .all(|token| text.contains(*token))
            }),
        "{report}"
    );
}

#[test]
fn complete_edits_match_bootstrap_and_export() {
    let dir = common::Scratch::new("overlay-rebuild");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let base = dir.join("stored.cf");
    let tree_out = dir.join("original");
    let platform = "8.3.27";
    tree(&src, "2.20", "Version8_3_27");
    bootstrap(&src, &fresh, platform);
    mark(&fresh, &base);
    export(&base, &tree_out, platform);
    let xml = fs::read_to_string(tree_out.join(FORM)).unwrap();
    let noop = dir.join("noop.cf");
    unchanged(overlay(&base, &noop, &tree_out.join(FORM), KEY, platform));
    let original = fs::read(&base).unwrap();
    let collision = overlay(&base, &base, &tree_out.join(FORM), KEY, platform);
    assert!(!collision.status.success());
    assert!(String::from_utf8_lossy(&collision.stderr).contains("destination already exists"));
    assert_eq!(fs::read(&base).unwrap(), original);
    let before = decode(&original, "before");
    let after = decode(&fs::read(noop).unwrap(), "after");
    for entry in before.image().entries() {
        let key = entry.logical_key().as_str();
        assert_eq!(
            entry.packed_payload(),
            after.entry(key).unwrap().packed_payload(),
            "{key}"
        );
    }
    let start = xml.find("<InputField ").unwrap();
    let button = xml.find("<Button ").unwrap();
    let end = xml.find("</Button>").unwrap() + "</Button>".len();
    let added = xml[button..end]
        .replace("Press", "Extra")
        .replace("id=\"4\"", "id=\"6\"")
        .replace("id=\"5\"", "id=\"7\"");
    let cases = [
        ("title", xml.replace("BeforeTitle", "AfterTitle")),
        ("event", xml.replace(">OpenProbe<", ">OpenAgain<")),
        (
            "path",
            xml.replace(">First</DataPath>", ">Second</DataPath>"),
        ),
        ("command", xml.replace(">RunProbe<", ">RunAgain<")),
        (
            "role",
            xml.replace("Role.Reader\">false", "Role.Reader\">true"),
        ),
        ("added", format!("{}{added}{}", &xml[..end], &xml[end..])),
        ("removed", format!("{}{}", &xml[..button], &xml[end..])),
        (
            "reordered",
            format!(
                "{}{}{}{}",
                &xml[..start],
                &xml[button..end],
                &xml[start..button],
                &xml[end..]
            ),
        ),
        ("omitted", xml.replace("<AutoTitle>false</AutoTitle>", "")),
    ];
    for (case, edit) in cases {
        assert_ne!(xml, edit, "{case}");
        let expected = dir.join(format!("{case}-bootstrap.cf"));
        let candidate = dir.join(format!("{case}.cf"));
        let back = dir.join(case);
        fs::write(src.join(FORM), &edit).unwrap();
        bootstrap(&src, &expected, platform);
        success(overlay(&base, &candidate, &src.join(FORM), KEY, platform));
        assert_eq!(body(&candidate, KEY), body(&expected, KEY), "{case}");
        assert!(layout(&candidate, KEY).starts_with("{50,"));
        export(&candidate, &back, platform);
        let actual = fs::read(back.join(FORM)).unwrap();
        assert!(
            ibcmd_xml::equal_ignoring_source_formatting(edit.as_bytes(), &actual),
            "{case}"
        );
    }
    for (edit, reason) in [
        (xml.replace("Role.Reader", "Role.Absent"), "Absent"),
        (
            xml.replace("version=\"2.20\"", "version=\"2.21\"")
                .replace("BeforeTitle", "AfterTitle"),
            "--platform 8.3.27",
        ),
        (
            xml.replace("version=\"2.20\"", "version=\"2.22\"")
                .replace("BeforeTitle", "AfterTitle"),
            "--platform 8.3.27",
        ),
    ] {
        fs::write(src.join(FORM), edit).unwrap();
        let refused = dir.join("refused.cf");
        rejected(
            overlay(&base, &refused, &src.join(FORM), KEY, platform),
            &refused,
            reason,
        );
    }
}

fn with_configuration_tuple(input: &Path, output: &Path, id: &str, tag: &str, length: usize) {
    use ibcmd_1c_text::split_1c_braced_fields as fields;

    rewrite_rows(input, output, |key, bytes| {
        if key != id {
            return None;
        }
        let text = std::str::from_utf8(bytes).unwrap();
        let root = fields(text, text.find('{').unwrap()).unwrap();
        let section = fields(root[3], 0).unwrap();
        let payload = fields(section[1], 0).unwrap();
        let tuple = payload[1];
        let mut properties = fields(tuple, 0).unwrap();
        assert_eq!(properties[0], "68");
        properties[0] = tag;
        let edited = format!("{{{}}}", properties[..length].join(","));
        Some(text.replacen(tuple, &edited, 1).into_bytes())
    });
}

#[test]
fn lf_multiline_title_keeps_the_row_or_matches_fresh_import() {
    let dir = common::Scratch::new("overlay-lf");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let stored = dir.join("stored.cf");
    let back = dir.join("export");
    let platform = "8.3.27";
    tree(&src, "2.20", "Version8_3_27");
    let file = src.join(FORM);
    let xml = fs::read_to_string(&file).unwrap();
    fs::write(&file, xml.replace("BeforeTitle", "First\r\nSecond")).unwrap();
    bootstrap(&src, &fresh, platform);
    mark(&fresh, &stored);
    export(&stored, &back, platform);
    let original = fs::read_to_string(back.join(FORM)).unwrap();
    assert!(original.contains("First\r\nSecond"));
    let lf = original.replace("\r\n", "\n");
    fs::write(&file, &lf).unwrap();
    let noop = dir.join("noop.cf");
    unchanged(overlay(&stored, &noop, &file, KEY, platform));
    assert_retained(&stored, &noop, KEY);
    fs::write(&file, lf.replace("First\nSecond", "First\nChanged")).unwrap();
    let expected = dir.join("expected.cf");
    let edited = dir.join("edited.cf");
    bootstrap(&src, &expected, platform);
    success(overlay(&stored, &edited, &file, KEY, platform));
    assert_eq!(body(&edited, KEY), body(&expected, KEY));
}

#[test]
fn classic_edits_do_not_require_the_strict_configuration_decoder() {
    let dir = common::Scratch::new("overlay-prefix");
    let src = dir.join("src");
    let fresh = dir.join("base.cf");
    let back = dir.join("export");
    tree(&src, "2.20", "Version8_3_27");
    bootstrap(&src, &fresh, "8.3.27");
    export(&fresh, &back, "8.3.27");
    let file = back.join(FORM);
    let original = fs::read_to_string(&file).unwrap();
    fs::write(&file, original.replace("BeforeTitle", "AfterTitle")).unwrap();
    let root =
        ibcmd_restructure::configuration_service::parse_root_plain(&body(&fresh, "root")).unwrap();
    for (tag, length) in [("49", 43), ("66", 59), ("99", 61)] {
        let base = dir.join(format!("base-{tag}.cf"));
        with_configuration_tuple(&fresh, &base, &root.configuration_uuid, tag, length);
        let out = dir.join(format!("out-{tag}.cf"));
        success(overlay_batch(&base, &out, &[(KEY, &file)], None));
        assert!(layout(&out, KEY).starts_with("{50,") && layout(&out, KEY).contains("AfterTitle"));
        assert_retained(&base, &out, &root.configuration_uuid);
    }
}

#[test]
fn carried_forms_upgrade_only_the_edited_row_in_each_modern_dialect() {
    let dir = common::Scratch::new("overlay-carried");
    let src = dir.join("src");
    tree(&src, "2.20", "Version8_3_27");
    add_other(&src);
    let fresh = dir.join("fresh.cf");
    bootstrap(&src, &fresh, "8.3.27");
    assert_eq!(configuration_shape(&fresh), ConfigurationShape::V68);
    assert!(layout(&fresh, KEY).starts_with("{50,"));
    assert!(layout(&fresh, OTHER).starts_with("{50,"));
    let legacy = dir.join("legacy");
    export(&fresh, &legacy, "8.3.27");
    let other = legacy.join("CommonForms/Other/Ext/Form.xml");
    let classic = dir.join("classic.cf");
    let file = legacy.join(FORM);
    unchanged(overlay_batch(&fresh, &classic, &[(KEY, &file)], None));
    assert_retained(&fresh, &classic, KEY);
    let edited = dir.join("edited.xml");
    let edit = |file: &Path| {
        let xml = fs::read_to_string(file).unwrap();
        assert!(xml.contains("BeforeTitle"));
        fs::write(&edited, xml.replace("BeforeTitle", "AfterTitle")).unwrap();
    };
    edit(&file);
    let out = dir.join("classic-edit.cf");
    success(overlay_batch(&fresh, &out, &[(KEY, &edited)], None));
    assert!(layout(&out, KEY).starts_with("{50,") && layout(&out, KEY).contains("AfterTitle"));

    for (platform, version) in [("8.5.1", "2.21"), ("8.5.4", "2.22")] {
        let modern = dir.join(version);
        export(&fresh, &modern, platform);
        let file = modern.join(FORM);
        assert!(fs::read_to_string(&file).unwrap().contains(version));
        edit(&file);
        for (label, service) in [
            ("80327", "{{216,0,{80327,0}}}"),
            ("1", "{{216,0,{1,0}}}"),
            (
                "marked",
                "{{217,0,{80327,1,{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}}}}",
            ),
        ] {
            let case = dir.join(format!("{version}-{label}"));
            fs::create_dir(&case).unwrap();
            let base = case.join("base.cf");
            rewrite_rows(&fresh, &base, |name, _| {
                (name == "version").then(|| service.as_bytes().to_vec())
            });
            let noop = case.join("noop.cf");
            unchanged(overlay(&base, &noop, &file, KEY, platform));
            assert_retained(&base, &noop, KEY);
            assert_retained(&base, &noop, "versions");
            let out = case.join("changed.cf");
            check_upgrade(
                overlay_batch(&base, &out, &[(KEY, &edited), (OTHER, &other)], None),
                KEY,
            );
            assert_retained(&base, &out, OTHER);
            assert_retained(&base, &out, "version");
            let changed = layout(&out, KEY);
            assert!(changed.starts_with("{59,") && changed.contains("AfterTitle"));
            let explicit = case.join("explicit.cf");
            check_upgrade(overlay(&base, &explicit, &edited, KEY, platform), KEY);
            assert_eq!(body(&explicit, KEY), body(&out, KEY));
        }
        let refused = dir.join(format!("refused-{version}.cf"));
        let target = if version == "2.22" { "8.5.1" } else { "8.3.27" };
        let reason = rejected(
            overlay(&fresh, &refused, &edited, KEY, target),
            &refused,
            target,
        );
        assert!(reason.contains(version) && reason.contains(KEY), "{reason}");
    }
}

#[test]
fn root_49_is_retained_on_comparison_and_upgraded_on_a_modern_edit() {
    let dir = common::Scratch::new("overlay-root-49");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let base = dir.join("base.cf");
    tree(&src, "2.20", "Version8_3_27");
    bootstrap(&src, &fresh, "8.3.27");
    rewrite_form(&fresh, &base, |bytes| {
        let mut plain = std::str::from_utf8(bytes).unwrap().to_owned();
        let range = ibcmd_form_body::FormBodyContainer::parse(&plain)
            .unwrap()
            .layout_range;
        let layout = plain[range.clone()].trim();
        let mut fields = ibcmd_1c_text::split_1c_braced_fields(layout, 0).unwrap();
        assert_eq!(fields[0].trim(), "50");
        fields[0] = "49";
        // Root 49 omits the final window settings flag and repeats its
        // own marker in the mobile command bar record.
        fields.pop().unwrap();
        let bar = fields.last_mut().unwrap();
        assert_eq!(bar.trim(), "{50,0}");
        *bar = "{49,0}";
        let replacement = format!("{{{}}}", fields.join(","));
        plain.replace_range(range, &replacement);
        plain.into_bytes()
    });
    let before = dir.join("before");
    export(&base, &before, "8.5.1");
    let file = before.join(FORM);
    let noop = dir.join("noop.cf");
    unchanged(overlay_batch(&base, &noop, &[(KEY, &file)], None));
    assert_retained(&base, &noop, KEY);
    let xml = fs::read_to_string(&file).unwrap();
    assert!(xml.contains("BeforeTitle"));
    fs::write(&file, xml.replace("BeforeTitle", "ChangedTitle")).unwrap();
    let result = dir.join("result.cf");
    check_upgrade(overlay_batch(&base, &result, &[(KEY, &file)], None), KEY);
    assert!(layout(&result, KEY).starts_with("{59,"));
}

#[test]
fn unchanged_xml_skips_writer_admission_even_with_an_older_explicit_target() {
    let dir = common::Scratch::new("overlay-compare");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let stored = dir.join("stored.cf");
    let before = dir.join("before");
    tree(&src, "2.21", "Version8_5_1");
    bootstrap(&src, &fresh, "8.5.1");
    export(&fresh, &before, "8.5.1");
    let file = before.join(FORM);
    // A stale service pointer prevents the writer proving the Configuration
    // owner. The selected body and every descriptor used for export are intact.
    rewrite_rows(&fresh, &stored, |name, _| {
        (name == "root").then(|| b"{2,c1000000-0000-4000-8000-000000000099,}".to_vec())
    });
    let out = dir.join("unchanged.cf");
    unchanged(overlay(&stored, &out, &file, KEY, "8.3.27"));
    for key in [KEY, "root", "versions"] {
        assert_retained(&stored, &out, key);
    }
    let xml = fs::read_to_string(&file).unwrap();
    assert!(xml.contains("BeforeTitle"));
    fs::write(&file, xml.replace("BeforeTitle", "ChangedTitle")).unwrap();
    let refused = dir.join("refused.cf");
    rejected(
        overlay(&stored, &refused, &file, KEY, "8.5.1"),
        &refused,
        "missing Configuration descriptor",
    );
}

#[test]
fn mixed_dialects_share_one_preparation() {
    let dir = common::Scratch::new("overlay-mixed-dialects");
    let src = dir.join("src");
    tree(&src, "2.20", "Version8_3_27");
    add_other(&src);
    let base = dir.join("base.cf");
    bootstrap(&src, &base, "8.3.27");
    let classic = dir.join("classic");
    let modern = dir.join("modern");
    export(&base, &classic, "8.3.27");
    export(&base, &modern, "8.5.1");
    let out = dir.join("out.cf");
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .args(["cf", "overlay"])
        .arg(&base)
        .arg(&out)
        .env("IBCMD_RS_PROFILE_NATIVE_INVENTORY", "1");
    for (key, file) in [
        (KEY, classic.join(FORM)),
        (OTHER, modern.join("CommonForms/Other/Ext/Form.xml")),
    ] {
        let original = fs::read_to_string(&file).unwrap();
        fs::write(&file, original.replace("BeforeTitle", "MultiTitle")).unwrap();
        command
            .arg("--form-xml")
            .arg(format!("{key}={}", file.display()));
    }
    let output = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    success(output);
    assert_eq!(report["overlay"]["schema_version"], 2);
    assert!(report["overlay"].get("output_image_sha256").is_none());
    assert_eq!(
        report["overlay"]["output_archive_sha256"],
        super::sha256_hex(&fs::read(&out).unwrap())
    );
    assert_eq!(stderr.matches("cf overlay forms:").count(), 1, "{stderr}");
    assert!(stderr.contains("changed=2"), "{stderr}");
    for (key, marker) in [(KEY, "{50,"), (OTHER, "{59,")] {
        let text = layout(&out, key);
        assert!(text.starts_with(marker) && text.contains("MultiTitle"));
    }
}

#[test]
fn mixed_roots_under_tuple_68_keep_their_own_layout_for_xml_2_20() {
    let dir = common::Scratch::new("overlay-mixed");
    let src = dir.join("src");
    let classic = dir.join("classic.cf");
    let modern = dir.join("modern.cf");
    let mixed = dir.join("mixed.cf");
    tree(&src, "2.20", "Version8_3_27");
    add_other(&src);
    bootstrap(&src, &classic, "8.3.27");
    assert_eq!(configuration_shape(&classic), ConfigurationShape::V68);
    let modern_src = dir.join("modern-src");
    tree(&modern_src, "2.21", "Version8_5_1");
    set_button_importance(&modern_src);
    bootstrap(&modern_src, &modern, "8.5.1");
    rewrite_rows(&classic, &mixed, |name, _| {
        (name == KEY).then(|| body(&modern, KEY))
    });
    assert!(layout(&mixed, KEY).starts_with("{59,"));
    assert!(layout(&mixed, OTHER).starts_with("{50,"));
    let back = dir.join("before");
    export(&mixed, &back, "8.3.27");
    let file = back.join(FORM);
    let other = back.join("CommonForms/Other/Ext/Form.xml");
    let forms: [(&str, &Path); 2] = [(KEY, &file), (OTHER, &other)];
    let noop = dir.join("noop.cf");
    success(overlay_batch(&mixed, &noop, &forms, None));
    for (key, file) in forms {
        assert_retained(&mixed, &noop, key);
        let xml = fs::read_to_string(file).unwrap();
        assert!(xml.contains("BeforeTitle"));
        fs::write(file, xml.replace("BeforeTitle", "MixedTitle")).unwrap();
    }
    assert_retained(&mixed, &noop, "versions");
    let out = dir.join("changed.cf");
    let changed = overlay_batch(&mixed, &out, &forms, None);
    let report: serde_json::Value = serde_json::from_slice(&changed.stdout).unwrap();
    success(changed);
    let warnings = report["warnings"].as_array().unwrap();
    assert!(warnings.iter().any(|warning| {
        let text = warning.as_str().unwrap();
        text.contains(KEY) && text.contains("ButtonImportance")
    }));
    assert!(
        warnings
            .iter()
            .all(|warning| !warning.as_str().unwrap().contains(OTHER))
    );
    for (key, root) in [(KEY, "{59,"), (OTHER, "{50,")] {
        let changed = layout(&out, key);
        assert!(
            changed.starts_with(root) && changed.contains("MixedTitle"),
            "{key}"
        );
    }
}

#[test]
fn unchanged_default_button_accepts_both_supported_build_spellings() {
    let dir = common::Scratch::new("overlay-default-button");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let marked = dir.join("marked.cf");
    tree(&src, "2.21", "Version8_5_1");
    let file = src.join(FORM);
    let xml = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        xml.replace(
            "</Type>\n<UserVisible>",
            "</Type><DefaultButton>true</DefaultButton>\n<UserVisible>",
        ),
    )
    .unwrap();
    bootstrap(&src, &fresh, "8.5.1");
    mark(&fresh, &marked);
    assert!(layout(&marked, KEY).starts_with("{59,"));
    for (build, main) in [("8.5.1.1150", false), ("8.5.1.1529", true)] {
        let back = dir.join(build);
        export(&marked, &back, build);
        let file = back.join(FORM);
        let xml = fs::read_to_string(&file).unwrap();
        assert!(xml.contains("<DefaultButton>true</DefaultButton>"));
        assert_eq!(
            xml.contains("<ButtonImportance>Main</ButtonImportance>"),
            main
        );
        for platform in [
            None,
            Some("8.5.1"),
            Some("8.5.1.1621"),
            Some("8.5.4.2145"),
            Some(build),
        ] {
            let out = dir.join(format!("{build}-{}.cf", platform.unwrap_or("auto")));
            unchanged(overlay_batch(&marked, &out, &[(KEY, &file)], platform));
            assert_retained(&marked, &out, KEY);
            assert_full_repack(&marked, &out);
        }
        let edit = dir.join(format!("edit-{build}.cf"));
        let changed = xml.replace("BeforeTitle", "AfterTitle");
        assert_ne!(changed, xml);
        fs::write(&file, &changed).unwrap();
        let target = if main { None } else { Some("8.5.1.1529") };
        success(overlay_batch(&marked, &edit, &[(KEY, &file)], target));
        let check = dir.join(format!("check-{build}"));
        export(&edit, &check, "8.5.1.1529");
        let rebuilt = fs::read_to_string(check.join(FORM)).unwrap();
        assert!(rebuilt.contains("AfterTitle"));
        assert!(rebuilt.contains("<ButtonImportance>Main</ButtonImportance>"));
    }
}

#[test]
fn modern_form_versions_build_root_59() {
    for (platform, version, mode) in [
        ("8.5.1", "2.21", "Version8_5_1"),
        ("8.5.4", "2.22", "Version8_5_4"),
    ] {
        let dir = common::Scratch::new("overlay-dialect");
        let src = dir.join("src");
        let base = dir.join("base.cf");
        let out = dir.join("out.cf");
        let back = dir.join("back");
        tree(&src, version, mode);
        let fresh = dir.join("fresh.cf");
        let expected = dir.join("expected.cf");
        bootstrap(&src, &fresh, platform);
        mark(&fresh, &base);
        export(&base, &back, platform);
        let file = back.join(FORM);
        let xml = fs::read_to_string(&file).unwrap();
        assert!(xml.contains("BeforeTitle"));
        let carried = dir.join("compat.cf");
        rewrite_rows(&base, &carried, |name, _| {
            (name == "version").then(|| b"{{216,0,{80327,0}}}".to_vec())
        });
        let noop = dir.join("noop.cf");
        assert_eq!(configuration_shape(&carried), ConfigurationShape::V76);
        assert!(layout(&carried, KEY).starts_with("{59,"));
        unchanged(overlay_batch(&carried, &noop, &[(KEY, &file)], None));
        assert_retained(&carried, &noop, KEY);
        let edit = xml.replace("BeforeTitle", "AfterTitle");
        fs::write(src.join(FORM), &edit).unwrap();
        bootstrap(&src, &expected, platform);
        let refused = dir.join("refused.cf");
        rejected(
            overlay(&carried, &refused, &src.join(FORM), KEY, "8.3.27"),
            &refused,
            "--platform 8.3.27",
        );
        success(overlay_batch(
            &carried,
            &out,
            &[(KEY, &src.join(FORM))],
            None,
        ));
        assert_eq!(body(&out, KEY), body(&expected, KEY), "{version}");
        let rows = dir.join("rows");
        let delta = dir.join("delta");
        fs::create_dir(&rows).unwrap();
        let name = format!("{KEY}__part0.bin");
        let selected = decode(&fs::read(&carried).unwrap(), "modern");
        fs::write(
            rows.join(&name),
            selected.entry(KEY).unwrap().packed_payload(),
        )
        .unwrap();
        rejected(
            rows_overlay(&rows, &delta, &src.join(FORM), platform, None),
            &delta,
            "--base-cf",
        );
        success(rows_overlay(
            &rows,
            &delta,
            &src.join(FORM),
            platform,
            Some(&carried),
        ));
        let rebuilt = ibcmd_module_blob::inflate_raw(&fs::read(delta.join(name)).unwrap()).unwrap();
        assert_eq!(rebuilt, body(&expected, KEY), "{version}");
        let body = layout(&out, KEY);
        assert!(
            body.contains("AfterTitle") && body.starts_with("{59,"),
            "{version}"
        );
    }
}

#[test]
fn legacy_request_keeps_or_rebuilds_modern_storage_and_reports_resets() {
    let dir = common::Scratch::new("overlay-modern-container");
    let src = dir.join("src");
    let base = dir.join("base.cf");
    let back = dir.join("back");
    let out = dir.join("changed.cf");
    let noop = dir.join("noop.cf");
    tree(&src, "2.21", "Version8_5_1");
    set_button_importance(&src);
    bootstrap(&src, &base, "8.5.1");
    assert!(layout(&base, KEY).starts_with("{59,"));
    let modern_before = dir.join("modern-before");
    export(&base, &modern_before, "8.5.1");
    assert!(
        fs::read_to_string(modern_before.join(FORM))
            .unwrap()
            .contains("<ButtonImportance>Supplementary</ButtonImportance>")
    );
    // The 8.3 full-tree exporter refuses an 8.5 Configuration descriptor.
    // Project the exact stored body with the matching 8.3 descriptors.
    let legacy_src = dir.join("legacy-src");
    let legacy = dir.join("legacy.cf");
    tree(&legacy_src, "2.20", "Version8_3_27");
    bootstrap(&legacy_src, &legacy, "8.3.27");
    let projection = dir.join("projection.cf");
    rewrite_form(&legacy, &projection, |_| body(&base, KEY));
    export(&projection, &back, "8.3.27");
    let file = back.join(FORM);
    let xml = fs::read_to_string(&file).unwrap();
    assert!(xml.contains("version=\"2.20\"") && !xml.contains("Supplementary"));
    unchanged(overlay_batch(&base, &noop, &[(KEY, &file)], None));
    assert_eq!(body(&noop, KEY), body(&base, KEY));
    assert!(xml.contains("BeforeTitle"));
    fs::write(&file, xml.replace("BeforeTitle", "ModernTitle")).unwrap();
    let changed = overlay_batch(&base, &out, &[(KEY, &file)], None);
    let report = String::from_utf8_lossy(&changed.stdout).into_owned();
    success(changed);
    assert!(
        report.contains("ButtonImportance") && report.contains("warnings"),
        "{report}"
    );
    assert!(layout(&out, KEY).starts_with("{59,"));
    let modern = dir.join("modern");
    export(&out, &modern, "8.5.1");
    let actual = fs::read_to_string(modern.join(FORM)).unwrap();
    assert!(actual.contains("ModernTitle") && !actual.contains("Supplementary"));

    let unknown = dir.join("unknown.cf");
    let root =
        ibcmd_restructure::configuration_service::parse_root_plain(&body(&legacy, "root")).unwrap();
    with_configuration_tuple(&projection, &unknown, &root.configuration_uuid, "99", 61);
    let retained = dir.join("retained.cf");
    success(overlay_batch(&unknown, &retained, &[(KEY, &file)], None));
    assert_eq!(body(&retained, KEY), body(&out, KEY));

    let carried = dir.join("carried.cf");
    let rebuilt = dir.join("rebuilt.cf");
    rewrite_form(&base, &carried, |_| body(&legacy, KEY));
    assert!(layout(&carried, KEY).starts_with("{50,"));
    check_upgrade(
        overlay_batch(&carried, &rebuilt, &[(KEY, &file)], None),
        KEY,
    );
    assert_eq!(body(&rebuilt, KEY), body(&out, KEY));

    let classic = dir.join("classic.cf");
    let changed = overlay(&base, &classic, &file, KEY, "8.3.27");
    let report = String::from_utf8_lossy(&changed.stdout).into_owned();
    success(changed);
    assert!(layout(&classic, KEY).starts_with("{50,"));
    assert!(report.contains("ButtonImportance"), "{report}");
    let promoted = dir.join("promoted.cf");
    check_upgrade(overlay(&legacy, &promoted, &file, KEY, "8.5.1"), KEY);
    assert_eq!(body(&promoted, KEY), body(&out, KEY));
}

#[test]
fn adopted_snapshot_comes_from_the_replacement_xml() {
    let dir = common::Scratch::new("overlay-adopted");
    let base = common::fixture("adopted/form_events/input.cfe");
    let src = dir.join("source");
    let out = dir.join("changed.cfe");
    let back = dir.join("back");
    export(&base, &src, "8.3.27");
    let form = Path::new("Catalogs/Справочник/Forms/ФормаЭлемента");
    let descriptor = fs::read_to_string(src.join(form.with_extension("xml"))).unwrap();
    let uuid = descriptor
        .split_once("<Form uuid=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let key = format!("{uuid}.0");
    let path = form.join("Ext/Form.xml");
    let xml = fs::read_to_string(src.join(&path)).unwrap();
    let modern = dir.join("modern");
    export(&base, &modern, "8.5.1");
    let file = modern.join(&path);
    let modern_noop = dir.join("modern-noop.cfe");
    unchanged(overlay_batch(&base, &modern_noop, &[(&key, &file)], None));
    assert_retained(&base, &modern_noop, &key);
    assert_retained(&base, &modern_noop, "configinfo");
    assert_full_repack(&base, &modern_noop);
    let original = fs::read_to_string(&file).unwrap();
    let edit = original.replace(">ПриОткрытии<", ">ChangedBase<");
    assert_ne!(original, edit);
    fs::write(&file, &edit).unwrap();
    let upgraded = dir.join("modern.cfe");
    check_upgrade(
        overlay_batch(&base, &upgraded, &[(&key, &file)], None),
        &key,
    );
    assert!(layout(&upgraded, &key).starts_with("{59,"));
    let modern_back = dir.join("modern-back");
    export(&upgraded, &modern_back, "8.5.1");
    assert!(ibcmd_xml::equal_ignoring_source_formatting(
        edit.as_bytes(),
        &fs::read(modern_back.join(&path)).unwrap()
    ));
    let noop = dir.join("noop.cfe");
    unchanged(overlay(&base, &noop, &src.join(&path), &key, "8.3.27"));
    let original = decode(&fs::read(&base).unwrap(), "stored extension");
    let retained = decode(&fs::read(noop).unwrap(), "retained extension");
    for name in [key.as_str(), "configinfo"] {
        assert_eq!(
            original.entry(name).unwrap().packed_payload(),
            retained.entry(name).unwrap().packed_payload()
        );
    }
    let (outer, snapshot) = xml.split_once("<BaseForm ").unwrap();
    let (_, tail) = snapshot.split_once("</BaseForm>").unwrap();
    fs::write(src.join(&path), format!("{outer}{tail}")).unwrap();
    let removed = dir.join("without-snapshot.cfe");
    let result = overlay(&base, &removed, &src.join(&path), &key, "8.3.27");
    let report = String::from_utf8_lossy(&result.stdout).into_owned();
    success(result);
    assert!(report.contains("BaseForm snapshot removed"), "{report}");
    let changed = format!(
        "{outer}<BaseForm {}",
        snapshot.replace(">ПриОткрытии<", ">ChangedBase<")
    );
    assert_ne!(xml, changed);
    fs::write(src.join(&path), &changed).unwrap();
    success(overlay(&base, &out, &src.join(&path), &key, "8.3.27"));
    export(&out, &back, "8.3.27");
    assert!(ibcmd_xml::equal_ignoring_source_formatting(
        changed.as_bytes(),
        &fs::read(back.join(&path)).unwrap()
    ));

    let info = ibcmd_mssql_extensions::mssql_extension_stage::validate_overlay_configinfo_manifest(
        &body(&base, "configinfo"),
    )
    .unwrap();
    let older = dir.join("older.cfe");
    let edited = dir.join("older-edit.cfe");
    with_configuration_tuple(
        &base,
        &older,
        &info.identity.configuration_id.to_string(),
        "67",
        60,
    );
    success(overlay_batch(
        &older,
        &edited,
        &[(&key, &src.join(&path))],
        None,
    ));
    assert_eq!(body(&edited, &key), body(&out, &key));

    let missing = xml.replacen("<Attributes/>", r#"<ChildItems>
        <CheckBoxField name="FlagField" id="1"><DataPath>Flag</DataPath>
        <ContextMenu name="FlagMenu" id="2"/><ExtendedTooltip name="FlagTip" id="3"/></CheckBoxField>
        </ChildItems><Attributes/>"#, 1);
    assert_ne!(xml, missing);
    fs::write(src.join(&path), missing).unwrap();
    let refused = dir.join("missing.cfe");
    let reason = rejected(
        overlay(&base, &refused, &src.join(&path), &key, "8.3.27"),
        &refused,
        "main configuration",
    );
    assert!(reason.contains("Flag"), "{reason}");

    let mismatched = format!(
        "{outer}<BaseForm {}",
        snapshot.replacen(r#"version="2.20""#, r#"version="2.21""#, 1)
    );
    assert_ne!(xml, mismatched);
    fs::write(src.join(&path), mismatched).unwrap();
    let reason = rejected(
        overlay(&base, &refused, &src.join(&path), &key, "8.3.27"),
        &refused,
        "BaseForm dialect",
    );
    assert!(!reason.contains("main configuration"), "{reason}");
}

#[test]
fn only_the_requested_body_is_rendered_and_supplies_its_own_picture() {
    let dir = common::Scratch::new("overlay-items");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let stored = dir.join("stored.cf");
    let export_dir = dir.join("export");
    let result = dir.join("result.cf");
    let expected = dir.join("expected.cf");
    let platform = "8.3.27";
    tree(&src, "2.20", "Version8_3_27");
    add_other(&src);

    // The selected Config row has no picture. Only the later container
    // can provide the requested bytes and the role binding.
    let before = dir.join("before.cf");
    bootstrap(&src, &before, platform);
    let rows = dir.join("rows");
    fs::create_dir(&rows).unwrap();
    let file = format!("{KEY}__part0.bin");
    let initial = decode(&fs::read(&before).unwrap(), "original");
    let selected = ibcmd_form_writer::replace_form_module(
        initial.entry(KEY).unwrap().packed_payload(),
        b"// selected",
    )
    .unwrap();
    fs::write(rows.join(&file), &selected.blob).unwrap();

    let picture = Path::new("CommonForms/Probe/Ext/Form/Items/Press/Picture.png");
    fs::create_dir_all(src.join(picture).parent().unwrap()).unwrap();
    let png = super::decode_base64(
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
    );
    fs::write(src.join(picture), &png).unwrap();
    let xml = fs::read_to_string(src.join(FORM)).unwrap();
    fs::write(
        src.join(FORM),
        xml.replace(
            "</CommandName>",
            "</CommandName><Picture><xr:Abs>Picture.png</xr:Abs></Picture>",
        ),
    )
    .unwrap();
    bootstrap(&src, &fresh, platform);
    export(&fresh, &export_dir, platform);
    assert_eq!(fs::read(export_dir.join(picture)).unwrap(), png);
    mark(&fresh, &stored);

    let edit = fs::read_to_string(export_dir.join(FORM))
        .unwrap()
        .replace("BeforeTitle", "WithPicture");
    assert!(edit.contains("WithPicture") && edit.contains("Picture.png"));
    fs::write(src.join(FORM), &edit).unwrap();
    bootstrap(&src, &expected, platform);
    // Supply a detached XML file with no Items beside it.
    let detached = dir.join("Form.xml");
    fs::write(&detached, edit.replace("Picture.png", "Missing.png")).unwrap();
    rejected(
        overlay(&stored, &result, &detached, KEY, platform),
        &result,
        "Items/Press/Missing.png",
    );
    fs::write(&detached, edit).unwrap();
    let rows_out = dir.join("changed");
    let run = |base: Option<&Path>| rows_overlay(&rows, &rows_out, &detached, platform, base);
    rejected(run(None), &rows_out, "--base-cf");
    rejected(run(Some(&before)), &rows_out, "Items/Press/Picture.png");
    success(run(Some(&stored)));
    let rebuilt = decode(&fs::read(&expected).unwrap(), "expected");
    let with_module = ibcmd_form_writer::replace_form_module(
        rebuilt.entry(KEY).unwrap().packed_payload(),
        b"// selected",
    )
    .unwrap();
    assert_eq!(fs::read(rows_out.join(&file)).unwrap(), with_module.blob);
    assert_eq!(fs::read(rows.join(&file)).unwrap(), selected.blob);
    success(overlay(&stored, &result, &detached, KEY, platform));
    assert_eq!(body(&result, KEY), body(&expected, KEY));
    assert_eq!(
        body(&result, OTHER).as_slice(),
        b"unreadable unselected form"
    );
}

#[test]
fn same_batch_role_rename_is_visible_to_the_form_writer() {
    let dir = common::Scratch::new("overlay-role-rename");
    let src = dir.join("src");
    let base = dir.join("base.cf");
    let before = dir.join("before");
    let out = dir.join("changed.cf");
    let after = dir.join("after");
    let platform = "8.3.27";
    tree(&src, "2.20", "Version8_3_27");
    bootstrap(&src, &base, platform);
    export(&base, &before, platform);
    let role = src.join("Roles/Reader.xml");
    let descriptor = fs::read_to_string(&role).unwrap();
    fs::write(&role, descriptor.replace(">Reader<", ">Reviewer<")).unwrap();
    let xml = fs::read_to_string(before.join(FORM)).unwrap();
    assert!(xml.contains("Role.Reader"));
    let edit = xml
        .replace("Role.Reader", "Role.Reviewer")
        .replace("BeforeTitle", "BatchTitle");
    fs::write(src.join(FORM), &edit).unwrap();
    success(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "overlay", "--platform", platform])
            .arg(&base)
            .arg(&out)
            .arg("--form-xml")
            .arg(format!("{KEY}={}", src.join(FORM).display()))
            .arg("--metadata-xml")
            .arg(format!(
                "c1000000-0000-4000-8000-000000000020={}",
                role.display()
            ))
            .output()
            .unwrap(),
    );
    export(&out, &after, platform);
    assert!(ibcmd_xml::equal_ignoring_source_formatting(
        edit.as_bytes(),
        &fs::read(after.join(FORM)).unwrap()
    ));
}

#[test]
fn descriptor_errors_are_local_to_a_form_reading_the_name() {
    let dir = common::Scratch::new("overlay-local-errors");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let back = dir.join("export");
    let platform = "8.3.27";
    let role = "c1000000-0000-4000-8000-000000000020";
    tree(&src, "2.20", "Version8_3_27");
    let file = src.join(FORM);
    let xml = fs::read_to_string(&file).unwrap();
    let start = xml.find("<UserVisible>").unwrap();
    let end = xml.find("</UserVisible>").unwrap() + "</UserVisible>".len();
    let visibility = &xml[start..end];
    fs::write(&file, format!("{}{}", &xml[..start], &xml[end..])).unwrap();
    bootstrap(&src, &fresh, platform);
    export(&fresh, &back, platform);
    let title = fs::read_to_string(back.join(FORM))
        .unwrap()
        .replace("BeforeTitle", "NewTitle");
    let named = title.replace("<CommandName>", &format!("{visibility}<CommandName>"));
    assert!(named.contains("Role.Reader"));
    let root =
        ibcmd_restructure::configuration_service::parse_root_plain(&body(&fresh, "root")).unwrap();
    for case in ["ownership", "invalid", "unidentified"] {
        let base = dir.join(format!("{case}.cf"));
        rewrite_rows(&fresh, &base, |key, bytes| {
            match case {
                "ownership" if key == root.configuration_uuid => {
                    // An unknown family leaves the role header readable,
                    // but prevents proof of membership in the roster.
                    let text = std::str::from_utf8(bytes).unwrap();
                    let edited = text.replace(
                        "09736b02-9cac-4e3f-b4f7-d3e9576ab948",
                        "aaaaaaaa-0000-4000-8000-000000000030",
                    );
                    assert_ne!(text, edited);
                    Some(edited.into_bytes())
                }
                "invalid" if key == role => {
                    let text = std::str::from_utf8(bytes).unwrap();
                    let last = text.rfind('0').unwrap();
                    Some(format!("{}1{}", &text[..last], &text[last + 1..]).into_bytes())
                }
                "unidentified" if key == role => Some(b"{1}".to_vec()),
                _ => None,
            }
        });
        fs::write(&file, &title).unwrap();
        let out = dir.join(format!("{case}-title.cf"));
        success(overlay(&base, &out, &file, KEY, platform));
        assert!(layout(&out, KEY).contains("NewTitle"));
        assert_retained(&base, &out, role);
        fs::write(&file, &named).unwrap();
        let refused = dir.join(format!("{case}-role.cf"));
        let message = rejected(
            overlay(&base, &refused, &file, KEY, platform),
            &refused,
            "Reader",
        );
        if case != "unidentified" {
            assert!(message.contains(role), "{message}");
        }
        if case == "ownership" {
            assert!(message.contains("ownership"), "{message}");
        }
    }
}

#[test]
fn a_detached_descriptor_cannot_claim_the_live_form_path() {
    let dir = common::Scratch::new("overlay-orphan");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let stored = dir.join("stored.cf");
    let export_dir = dir.join("before");
    let out = dir.join("out.cf");
    tree(&src, "2.20", "Version8_3_27");
    bootstrap(&src, &fresh, "8.3.27");
    export(&fresh, &export_dir, "8.3.27");
    let archive = decode(&fs::read(&fresh).unwrap(), "add orphan");
    let mut entries = archive
        .image()
        .entries()
        .iter()
        .map(|entry| {
            Format15Element::named(
                entry.logical_key().as_str(),
                Some(entry.packed_payload().to_vec()),
            )
        })
        .collect::<Vec<_>>();
    let live = KEY.trim_end_matches(".0");
    let stale = OTHER.trim_end_matches(".0");
    let descriptor = std::str::from_utf8(archive.entry(live).unwrap().unpacked_payload()).unwrap();
    assert!(descriptor.contains(live));
    entries.push(Format15Element::named(
        stale,
        Some(deflate(descriptor.replace(live, stale).as_bytes())),
    ));
    fs::write(
        &stored,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    let file = export_dir.join(FORM);
    let xml = fs::read_to_string(&file).unwrap();
    fs::write(&file, xml.replace("BeforeTitle", "LiveTitle")).unwrap();
    success(overlay(&stored, &out, &file, KEY, "8.3.27"));
    assert!(layout(&out, KEY).contains("LiveTitle"));
    assert_eq!(body(&out, stale), body(&stored, stale));
}

#[test]
fn duplicate_handler_is_reported_on_the_affected_control() {
    let dir = common::Scratch::new("overlay-handlers");
    let src = dir.join("src");
    let stored = dir.join("base.cf");
    let export_dir = dir.join("before");
    let out = dir.join("out.cf");
    tree(&src, "2.20", "Version8_3_27");
    let field = fs::read_to_string(src.join(FORM)).unwrap().replace(
        "</InputField>",
        r#"<Events><Event name="OnChange">FirstHandler</Event></Events></InputField>"#,
    );
    fs::write(src.join(FORM), field).unwrap();
    bootstrap(&src, &stored, "8.3.27");
    export(&stored, &export_dir, "8.3.27");
    let file = export_dir.join(FORM);
    let xml = fs::read_to_string(&file).unwrap();
    let edit = xml.replace(
        "FirstHandler</Event>",
        r#"FirstHandler</Event><Event name="OnChange">LastHandler</Event>"#,
    );
    assert_ne!(xml, edit);
    fs::write(&file, edit).unwrap();
    let changed = overlay(&stored, &out, &file, KEY, "8.3.27");
    let report = String::from_utf8_lossy(&changed.stdout).into_owned();
    success(changed);
    assert!(report.contains("Field.OnChange") && report.contains("duplicate"));
    let result = layout(&out, KEY);
    assert!(result.contains("LastHandler") && !result.contains("FirstHandler"));
}

#[test]
fn title_edit_reports_a_hidden_stored_override() {
    let dir = common::Scratch::new("overlay-override");
    let src = dir.join("src");
    let fresh = dir.join("fresh.cf");
    let stored = dir.join("stored.cf");
    let before = dir.join("before");
    let out = dir.join("out.cf");
    tree(&src, "2.20", "Version8_3_27");
    bootstrap(&src, &fresh, "8.3.27");
    let id = ibcmd_format_schema::form_events::form_event_uuid("Form", "", "OnOpen").unwrap();
    let original = format!(r#""OpenProbe",1,0,{id},0,1"#);
    let hidden = format!(r#""OpenProbe",1,0,{id},2,1"#);
    rewrite_form(&fresh, &stored, |bytes| {
        let plain = std::str::from_utf8(bytes).unwrap();
        assert_eq!(plain.matches(original.as_str()).count(), 1);
        plain.replacen(&original, &hidden, 1).into_bytes()
    });
    export(&stored, &before, "8.3.27");
    let file = before.join(FORM);
    let xml = fs::read_to_string(&file).unwrap();
    assert!(xml.contains("OpenProbe") && !xml.contains("Override"));
    fs::write(&file, xml.replace("BeforeTitle", "AfterTitle")).unwrap();
    let changed = overlay(&stored, &out, &file, KEY, "8.3.27");
    let report = String::from_utf8_lossy(&changed.stdout).into_owned();
    success(changed);
    assert!(report.contains("Form.OnOpen") && report.contains("Override"));
    assert!(layout(&out, KEY).contains(&original));
}
