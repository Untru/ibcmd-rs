use formats_xml::form::{
    DATA_PATH_SEMANTICS_RESOURCE, FormDialect, read_form, read_native_data_path_annotation,
};
use ibcmd_edt::{
    ConversionOptions, Disposition, Project, ReaderLimits, edt_to_xml, read_directory_project,
    read_directory_source, read_xml_source, xml_to_edt,
};
use ibcmd_xml::source_tree::{SourceEntry, SourceTree};
use morph1c_core::{
    ir::{
        MetadataObject, NamedFormBody, ObjectKind, PropertyValue, Token, Uuid, form::DataPathSpec,
    },
    spec::forms::controls::form_field as ff,
    version::{FormatVersion, with_roundtrip_target},
};
use morph1c_pipeline::{ConvertOptions, Format, read_config, write_config};
use sha2::{Digest, Sha256};
const FORM: &str = "src/CommonForms/RichPaths/Form.form";
const RESOURCE: &str = "src/CommonForms/RichPaths/ibcmd-form-data-path-semantics.v1.json";
fn options(minor: u16) -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: format!("2.{minor}"),
        runtime_version: Some(if minor == 20 { "8.3.27" } else { "8.5.1" }.into()),
    }
}
fn path() -> DataPathSpec {
    DataPathSpec {
        segments: vec!["List".into(), "A~literal".into()],
        extra_paths: vec!["Other.B".into(), "Next.C".into(), "Other.B".into()],
    }
}
fn native(minor: u16) -> SourceTree {
    native_with(minor, path(), "")
}
fn native_with(minor: u16, current: DataPathSpec, attributes: &str) -> SourceTree {
    let fixture = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/subsystem-ci/src"
    ));
    let mut cfg = read_config(Format::Designer, fixture, &ConvertOptions::default())
        .unwrap()
        .0;
    let xml = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<form:Form xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:core=\"http://g5.1c.ru/v8/dt/mcore\" xmlns:form=\"http://g5.1c.ru/v8/dt/form\"><items xsi:type=\"form:FormField\"><name>Field</name><id>1</id><dataPath xsi:type=\"form:DataPath\"><segments>List.A</segments></dataPath><type>LabelField</type><extInfo xsi:type=\"form:LabelFieldExtInfo\"/></items></form:Form>\r\n"
    );
    let xml = xml.replace("</form:Form>", &format!("{attributes}</form:Form>"));
    let mut body = read_form(FormDialect::Edt, xml.as_bytes()).unwrap();
    body.items[0]
        .properties
        .iter_mut()
        .find(|(id, _)| *id == ff::F_DATA_PATH)
        .unwrap()
        .1 = PropertyValue::DataPath(current);
    let mut obj = MetadataObject::new(ObjectKind::new("CommonForm"), "RichPaths", Uuid([77; 16]));
    let field = morph1c_core::spec::registry::spec_for("CommonForm")
        .unwrap()
        .fields()
        .iter()
        .find(|f| f.name == "formType")
        .unwrap()
        .id;
    obj.properties
        .push((field, PropertyValue::Enum(Token::new("Managed"))));
    obj.form_bodies.push(NamedFormBody {
        name: "RichPaths".into(),
        body,
        ordinary_body: None,
        module: None,
        help: vec![],
        help_resources: vec![],
    });
    cfg.objects.push(obj);
    let dir = tempfile::tempdir().unwrap();
    with_roundtrip_target(FormatVersion::new(2, minor), || {
        write_config(Format::Designer, &cfg, dir.path())
    })
    .unwrap();
    let root = dir.path().join("Configuration.xml");
    let text = String::from_utf8(std::fs::read(&root).unwrap())
        .unwrap()
        .replace(
            "</Language>",
            "</Language>\r\n\t\t\t<CommonForm>RichPaths</CommonForm>",
        );
    std::fs::write(root, text).unwrap();
    read_xml_source(dir.path(), ReaderLimits::default()).unwrap()
}
fn bytes<'a>(tree: &'a SourceTree, path: &str) -> &'a [u8] {
    tree.entries()
        .iter()
        .find(|e| e.path().as_str() == path)
        .unwrap()
        .bytes()
}
fn altered(tree: &SourceTree, strip: bool, path: Option<(&str, Vec<u8>)>) -> SourceTree {
    SourceTree::new(
        tree.entries()
            .iter()
            .filter(|e| !strip || !e.path().as_str().starts_with(".ibcmd-provenance/"))
            .map(|e| {
                SourceEntry::from_bytes(
                    e.path().clone(),
                    path.as_ref()
                        .filter(|(p, _)| *p == e.path().as_str())
                        .map_or_else(|| e.bytes().to_vec(), |(_, b)| b.clone()),
                )
                .unwrap()
            })
            .collect(),
    )
    .unwrap()
}
fn form_body(tree: &SourceTree, minor: u16, owner: &str) -> morph1c_core::ir::form::FormBody {
    let dir = tempfile::tempdir().unwrap();
    publish(tree, dir.path());
    let cfg = read_config(Format::Designer, dir.path(), &ConvertOptions::default())
        .unwrap()
        .0;
    assert_eq!(cfg.source_version, Some(FormatVersion::new(2, minor)));
    cfg.objects
        .into_iter()
        .find(|o| o.name == owner)
        .unwrap()
        .form_bodies
        .into_iter()
        .next()
        .unwrap()
        .body
}
fn current(tree: &SourceTree, minor: u16) -> DataPathSpec {
    let form = form_body(tree, minor, "RichPaths");
    match form.items[0].get(ff::F_DATA_PATH).unwrap() {
        PropertyValue::DataPath(path) => path.clone(),
        PropertyValue::Ref(path) => DataPathSpec::from(path.as_str()),
        _ => panic!("CURRENT typed path missing"),
    }
}
fn publish(tree: &SourceTree, root: &std::path::Path) {
    for entry in tree.entries() {
        let path = root.join(entry.path().as_str());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, entry.bytes()).unwrap();
    }
}
#[test]
fn source_tree_complete_return_stripped_current_and_converted_annotation_both_profiles() {
    for minor in [20, 21] {
        let source = native(minor);
        assert_eq!(current(&source, minor), path());
        let generated = xml_to_edt(&source, &options(minor)).unwrap();
        assert!(
            generated
                .accounting
                .iter()
                .any(|r| r.path.as_str() == "ConfigDumpInfo.xml"
                    && r.disposition == Disposition::Converted)
        );
        assert!(
            generated
                .extensions
                .iter()
                .any(|r| r.id == "ibcmd-form-data-path-semantics/1")
        );
        assert!(
            bytes(&generated.tree, RESOURCE)
                .windows(b"extra_paths".len())
                .any(|s| s == b"extra_paths")
        );
        assert!(
            String::from_utf8_lossy(bytes(&generated.tree, FORM))
                .contains("<segments>List.A~literal</segments>")
        );
        let returned = edt_to_xml(
            &Project::from_tree(generated.tree.clone()).unwrap(),
            &options(minor),
        )
        .unwrap()
        .tree;
        assert_eq!(returned, source);
        let stripped = altered(&generated.tree, true, None);
        let returned = edt_to_xml(&Project::from_tree(stripped).unwrap(), &options(minor))
            .unwrap()
            .tree;
        assert_eq!(current(&returned, minor), path());
        assert!(
            !returned
                .entries()
                .iter()
                .any(|e| e.path().as_str().ends_with(DATA_PATH_SEMANTICS_RESOURCE))
        );
    }
}
#[test]
fn directory_return_and_stripped_current_transport_both_profiles() {
    for minor in [20, 21] {
        let source = native(minor);
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("input");
        std::fs::create_dir(&input).unwrap();
        publish(&source, &input);
        let generated = read_directory_source(&input)
            .unwrap()
            .xml_to_edt(&options(minor))
            .unwrap();
        let project = tmp.path().join("project");
        generated.publish_new(&project).unwrap();
        let returned = read_directory_project(&project)
            .unwrap()
            .edt_to_xml(&options(minor))
            .unwrap();
        let output = tmp.path().join("output");
        returned.publish_new(&output).unwrap();
        assert_eq!(
            read_xml_source(&output, ReaderLimits::default()).unwrap(),
            source
        );
        let memory = xml_to_edt(&source, &options(minor)).unwrap().tree;
        let stripped = tmp.path().join("stripped");
        std::fs::create_dir(&stripped).unwrap();
        publish(&altered(&memory, true, None), &stripped);
        let current_output = tmp.path().join("current");
        read_directory_project(&stripped)
            .unwrap()
            .edt_to_xml(&options(minor))
            .unwrap()
            .publish_new(&current_output)
            .unwrap();
        assert_eq!(
            current(
                &read_xml_source(&current_output, ReaderLimits::default()).unwrap(),
                minor
            ),
            path()
        );
    }
}
#[test]
fn ordered_current_carrier_edits_win_and_forged_generated_hash_cannot_replay_old_values() {
    for minor in [20, 21] {
        let source = native(minor);
        let generated = xml_to_edt(&source, &options(minor)).unwrap().tree;
        let mut json: serde_json::Value =
            serde_json::from_slice(bytes(&generated, RESOURCE)).unwrap();
        let extras = json["records"][0]["current"]["extra_paths"]
            .as_array_mut()
            .unwrap();
        extras.remove(0);
        extras.push("CURRENT.D".into());
        extras.swap(0, 1);
        let changed = serde_json::to_vec(&json).unwrap();
        let mut expected = path();
        expected.extra_paths = vec!["Other.B".into(), "Next.C".into(), "CURRENT.D".into()];
        let stripped = altered(&generated, true, Some((RESOURCE, changed.clone())));
        let returned = edt_to_xml(&Project::from_tree(stripped).unwrap(), &options(minor))
            .unwrap()
            .tree;
        assert_eq!(current(&returned, minor), expected);
        let mut manifest: serde_json::Value =
            serde_json::from_slice(bytes(&generated, ".ibcmd-provenance/manifest.json")).unwrap();
        manifest["generated"][RESOURCE] = format!("{:x}", Sha256::digest(&changed)).into();
        let changed_tree = altered(&generated, false, Some((RESOURCE, changed)));
        let forged = altered(
            &changed_tree,
            false,
            Some((
                ".ibcmd-provenance/manifest.json",
                serde_json::to_vec(&manifest).unwrap(),
            )),
        );
        assert!(edt_to_xml(&Project::from_tree(forged).unwrap(), &options(minor)).is_err());
        let old_body = bytes(&generated, FORM);
        let changed_body = String::from_utf8(old_body.to_vec())
            .unwrap()
            .replace("List.A~literal", "CURRENT.X")
            .into_bytes();
        assert_ne!(changed_body, old_body);
        assert!(
            edt_to_xml(
                &Project::from_tree(altered(&generated, true, Some((FORM, changed_body)))).unwrap(),
                &options(minor)
            )
            .is_err()
        );
    }
}
fn base64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits = 0u32;
    let mut count = 0;
    let mut out = String::new();
    for b in bytes {
        bits = (bits << 8) | u32::from(*b);
        count += 8;
        while count >= 6 {
            count -= 6;
            out.push(A[((bits >> count) & 63) as usize] as char);
        }
    }
    if count > 0 {
        out.push(A[((bits << (6 - count)) & 63) as usize] as char);
    }
    while !out.len().is_multiple_of(4) {
        out.push('=');
    }
    out
}
fn comment(tree: &SourceTree, minor: u16, mutation: usize) -> Vec<u8> {
    let cdf = String::from_utf8(bytes(tree, "ConfigDumpInfo.xml").to_vec()).unwrap();
    let annotation = read_native_data_path_annotation(cdf.as_bytes(), FormatVersion::new(2, minor))
        .unwrap()
        .unwrap();
    let resource: serde_json::Value =
        serde_json::from_slice(&annotation.form_resource(Uuid([77; 16])).unwrap().unwrap())
            .unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/subsystem-ci/src"
    ));
    let cfg = read_config(Format::Designer, root, &ConvertOptions::default())
        .unwrap()
        .0;
    let uuid = cfg
        .objects
        .iter()
        .find(|o| o.kind.as_str() == "Configuration")
        .unwrap()
        .uuid;
    let mut json = serde_json::json!({"schema":"urn:ibcmd:source-extension:configuration-semantics:1","version":1,"configuration_uuid":uuid,"data_paths":[resource]});
    match mutation {
        0 => json["configuration_uuid"] = serde_json::json!(Uuid([99; 16])),
        1 => {
            let row = json["data_paths"][0].clone();
            json["data_paths"].as_array_mut().unwrap().push(row);
        }
        2 => json["data_paths"][0]["form_uuid"] = serde_json::json!(Uuid([88; 16])),
        3 => json["data_paths"][0]["records"][0]["current"]["segments"][0] = "Unrelated".into(),
        4 => json["data_paths"][0]["unknown"] = true.into(),
        _ => {
            json["data_paths"][0]["profile"] =
                serde_json::json!([2, if minor == 20 { 21 } else { 20 }])
        }
    }
    let start = cdf.find("<!-- ibcmd-configuration-semantics:1:").unwrap();
    let end = start + cdf[start..].find("-->").unwrap() + 3;
    format!(
        "{}<!-- ibcmd-configuration-semantics:1:{} -->{}",
        &cdf[..start],
        base64(&serde_json::to_vec(&json).unwrap()),
        &cdf[end..]
    )
    .into_bytes()
}
#[test]
fn global_owner_payload_profile_duplicates_and_unknowns_fail_on_both_public_routes() {
    for minor in [20, 21] {
        let source = native(minor);
        for mutation in 0..6 {
            let altered = altered(
                &source,
                false,
                Some(("ConfigDumpInfo.xml", comment(&source, minor, mutation))),
            );
            assert!(
                xml_to_edt(&altered, &options(minor)).is_err(),
                "invalid CURRENT global annotation accepted"
            );
            let tmp = tempfile::tempdir().unwrap();
            publish(&altered, tmp.path());
            assert!(
                read_directory_source(tmp.path())
                    .unwrap()
                    .xml_to_edt(&options(minor))
                    .is_err()
            );
        }
    }
}

#[test]
fn reserved_annotation_family_unknown_and_malformed_versions_fail_on_both_routes() {
    for minor in [20, 21] {
        let source = native(minor);
        let cdf = String::from_utf8(bytes(&source, "ConfigDumpInfo.xml").to_vec()).unwrap();
        // v2 is now a supported closed protocol. Unknown and malformed version
        // headers remain a distinct rejection class from malformed v2 contents.
        for version in ["3:", "", "one:", "1", ":"] {
            let changed = cdf.replace(
                "ibcmd-configuration-semantics:1:",
                &format!("ibcmd-configuration-semantics:{version}"),
            );
            assert_ne!(changed.as_bytes(), cdf.as_bytes());
            let changed = altered(
                &source,
                false,
                Some(("ConfigDumpInfo.xml", changed.into_bytes())),
            );
            let error = xml_to_edt(&changed, &options(minor))
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("unknown/malformed reserved annotation version"),
                "{error}"
            );
            let tmp = tempfile::tempdir().unwrap();
            publish(&changed, tmp.path());
            let error = read_directory_source(tmp.path())
                .unwrap()
                .xml_to_edt(&options(minor))
                .err()
                .unwrap()
                .to_string();
            assert!(
                error.contains("unknown/malformed reserved annotation version"),
                "{error}"
            );
        }
    }
}
#[test]
fn v1_payload_relabelled_as_v2_rejects_missing_presence_collection_on_both_routes() {
    for minor in [20, 21] {
        let source = native(minor);
        let original = bytes(&source, "ConfigDumpInfo.xml");
        assert!(
            read_native_data_path_annotation(original, FormatVersion::new(2, minor))
                .unwrap()
                .is_some()
        );
        let original = String::from_utf8(original.to_vec()).unwrap();
        let relabelled = original.replace(
            "ibcmd-configuration-semantics:1:",
            "ibcmd-configuration-semantics:2:",
        );
        assert_ne!(relabelled.as_bytes(), original.as_bytes());
        let changed = altered(
            &source,
            false,
            Some(("ConfigDumpInfo.xml", relabelled.into_bytes())),
        );
        let error = xml_to_edt(&changed, &options(minor))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("missing field") && error.contains("form_presence"),
            "{error}"
        );
        let tmp = tempfile::tempdir().unwrap();
        publish(&changed, tmp.path());
        let error = read_directory_source(tmp.path())
            .unwrap()
            .xml_to_edt(&options(minor))
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("missing field") && error.contains("form_presence"),
            "{error}"
        );
    }
}
fn plain_native(minor: u16) -> (SourceTree, DataPathSpec) {
    let attributes = concat!(
        "<attributes><name>List</name><id>1</id><valueType><types>DynamicList</types></valueType>",
        "<view><common>true</common></view><edit><common>true</common></edit>",
        "<extInfo xsi:type=\"form:DynamicListExtInfo\"><queryText>SELECT Source.Real AS Selected FROM Source</queryText>",
        "<autoFillAvailableFields>true</autoFillAvailableFields><customQuery>true</customQuery></extInfo></attributes>"
    );
    let expected = DataPathSpec {
        segments: vec!["List".into(), "Selected".into()],
        extra_paths: vec!["Other.B".into(), "Next.C".into(), "Other.B".into()],
    };
    let source = native_with(minor, expected.clone(), attributes);
    let cdf = String::from_utf8(bytes(&source, "ConfigDumpInfo.xml").to_vec()).unwrap();
    let start = cdf.find("<!-- ibcmd-configuration-semantics:1:").unwrap();
    let end = start + cdf[start..].find("-->").unwrap() + 3;
    let cdf = format!(
        "{}<!-- unrelated retained storage note -->{}",
        &cdf[..start],
        &cdf[end..]
    );
    let cdf = cdf.replacen(
        "<Metadata ",
        "<Metadata configVersion=\"0123456789abcdef0123456789abcdef\" ",
        1,
    );
    assert!(
        read_native_data_path_annotation(cdf.as_bytes(), FormatVersion::new(2, minor))
            .unwrap()
            .is_none()
    );
    let source = altered(
        &source,
        false,
        Some(("ConfigDumpInfo.xml", cdf.into_bytes())),
    );
    let form_path = "CommonForms/RichPaths/Ext/Form.xml";
    let form = String::from_utf8(bytes(&source, form_path).to_vec()).unwrap();
    let changed = form.replace(
        "<DataPath>List.Selected</DataPath>",
        "<DataPath>List.Selected~Other.B~Next.C~Other.B</DataPath>",
    );
    assert_ne!(
        form, changed,
        "fixture must edit the standard native current path"
    );
    (
        altered(&source, false, Some((form_path, changed.into_bytes()))),
        expected,
    )
}
fn check_unavailable_path(minor: u16, use_always: bool) {
    let (source, _) = plain_native(minor);
    let name = "CommonForms/RichPaths/Ext/Form.xml";
    let form = std::str::from_utf8(bytes(&source, name)).unwrap();
    let changed = if use_always {
        form.replace(
            "<Settings xsi:type=\"DynamicList\">",
            concat!(
                "<UseAlways>\r\n\t\t\t\t<Field>~List.Owner~List.Владелец</Field>\r\n",
                "\t\t\t</UseAlways>\r\n\t\t\t<Settings xsi:type=\"DynamicList\">",
            ),
        )
    } else {
        form.replace(
            "List.Selected~Other.B~Next.C~Other.B",
            "~List.Ref~List.Ссылка",
        )
    };
    assert_ne!(changed, form);
    let input = altered(&source, false, Some((name, changed.into_bytes())));
    let paths = |tree: &SourceTree| {
        if use_always {
            let body = form_body(tree, minor, "RichPaths");
            let list = &body.data_attributes[0];
            assert_eq!(list.name, "List");
            assert_eq!(list.not_default_use_always.len(), 1);
            list.not_default_use_always[0].clone()
        } else {
            current(tree, minor)
        }
    };
    let expected = paths(&input);
    assert_eq!(
        expected.segments,
        ["List", if use_always { "Owner" } else { "Ref" }]
    );
    assert_eq!(
        expected.extra_paths,
        [if use_always {
            "List.Владелец"
        } else {
            "List.Ссылка"
        }]
    );
    let dir = tempfile::tempdir().unwrap();
    publish(&input, dir.path());
    let project = read_directory_source(dir.path())
        .unwrap()
        .xml_to_edt(&options(minor))
        .unwrap();
    let generated = read_xml_source(project.stage_root(), ReaderLimits::default()).unwrap();
    let clean = altered(&generated, true, None);
    let reloaded = edt_to_xml(&Project::from_tree(clean).unwrap(), &options(minor)).unwrap();
    assert_eq!(paths(&reloaded.tree), expected);
}

#[test]
fn unavailable_list_field_keeps_alternative_xml_220() {
    check_unavailable_path(20, false);
}

#[test]
fn unavailable_list_field_keeps_alternative_xml_221() {
    check_unavailable_path(21, false);
}

#[test]
fn unavailable_use_always_keeps_alternative_xml_220() {
    check_unavailable_path(20, true);
}

#[test]
fn unavailable_use_always_keeps_alternative_xml_221() {
    check_unavailable_path(21, true);
}

struct CatalogList {
    build: &'static str,
    minor: u16,
    owner: &'static str,
    field: &'static str,
    label: &'static str,
    other: &'static str,
}

const ZERO_CODE: CatalogList = CatalogList {
    build: "8.5.1.1529",
    minor: 21,
    owner: "CovErpParityZeroCode",
    field: "Code",
    label: "Код",
    other: "Description",
};

const ZERO_DESC: CatalogList = CatalogList {
    build: "8.3.27.2214",
    minor: 20,
    owner: "CovErpParityZeroDesc",
    field: "Description",
    label: "Наименование",
    other: "Code",
};

fn catalog_list_source(case: &CatalogList, length: Option<u16>) -> (tempfile::TempDir, String) {
    use std::fs;

    let native = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/1c-fixtures/coverage")
        .join(case.build)
        .join("combined/native");
    let input = tempfile::tempdir().unwrap();
    let root = input.path();
    // Isolate this list from unrelated forms, retaining the native language order.
    let config = fs::read_to_string(native.join("Configuration.xml")).unwrap();
    let (head, rest) = config.split_once("<ChildObjects>").unwrap();
    let (children, tail) = rest.split_once("</ChildObjects>").unwrap();
    let owner = case.owner;
    let catalog_entry = format!("<Catalog>{owner}</Catalog>");
    let selected: String = children
        .split_inclusive('\n')
        .filter(|line| {
            matches!(
                line.trim(),
                "" | "<Language>Русский</Language>" | "<Language>English</Language>"
            ) || line.trim() == catalog_entry
        })
        .collect();
    fs::write(
        root.join("Configuration.xml"),
        format!("{head}<ChildObjects>{selected}</ChildObjects>{tail}"),
    )
    .unwrap();
    let list = format!("Catalogs/{owner}/Forms/ListForm");
    let form_path = format!("{list}/Ext/Form.xml");
    for name in [
        "Languages/Русский.xml",
        "Languages/English.xml",
        &format!("{list}.xml"),
        &form_path,
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(native.join(name), path).unwrap();
    }
    let catalog = format!("Catalogs/{owner}.xml");
    let mut descriptor = fs::read_to_string(native.join(&catalog)).unwrap();
    let tag = format!("{}Length", case.field);
    let zero = format!("<{tag}>0</{tag}>");
    assert_eq!(descriptor.matches(&zero).count(), 1);
    if let Some(length) = length {
        descriptor = descriptor.replace(&zero, &format!("<{tag}>{length}</{tag}>"));
    }
    fs::write(root.join(catalog), descriptor).unwrap();
    (input, form_path)
}

fn check_catalog_list(case: &CatalogList, length: Option<u16>) {
    let (input, form_path) = catalog_list_source(case, length);
    let source = read_xml_source(input.path(), ReaderLimits::default()).unwrap();
    let (field, label) = (case.field, case.label);
    let rich = format!("<DataPath>~Список.{field}~Список.{label}</DataPath>");
    assert!(
        std::str::from_utf8(bytes(&source, &form_path))
            .unwrap()
            .contains(&rich)
    );
    let options = options(case.minor);
    let project = read_directory_source(input.path())
        .unwrap()
        .xml_to_edt(&options)
        .unwrap();
    let generated = read_xml_source(project.stage_root(), ReaderLimits::default()).unwrap();
    let clean = altered(&generated, true, None);
    let original = edt_to_xml(&Project::from_tree(generated).unwrap(), &options).unwrap();
    assert_eq!(original.tree, source);

    let returned = edt_to_xml(&Project::from_tree(clean).unwrap(), &options).unwrap();
    let form = std::str::from_utf8(bytes(&returned.tree, &form_path)).unwrap();
    let expected = if length.is_some() {
        assert!(
            read_native_data_path_annotation(
                bytes(&returned.tree, "ConfigDumpInfo.xml"),
                FormatVersion::new(2, case.minor)
            )
            .unwrap()
            .is_some()
        );
        format!("<DataPath>Список.{field}</DataPath>")
    } else {
        rich
    };
    assert!(form.contains(&expected));
    assert!(form.contains(&format!("<DataPath>Список.{}</DataPath>", case.other)));
    // Available fields need the annotation to restore the alternative on reread.
    let body = form_body(&returned.tree, case.minor, case.owner);
    let item = body.items[0]
        .children
        .iter()
        .find(|item| item.name == label)
        .unwrap();
    let Some(PropertyValue::DataPath(path)) = item.get(ff::F_DATA_PATH) else {
        panic!("missing compound catalog {field} path");
    };
    assert_eq!(path.segments, ["Список", field]);
    assert_eq!(path.extra_paths, [format!("Список.{label}")]);
}

#[test]
fn catalog_list_zero_length_code_keeps_alternative_xml_221() {
    check_catalog_list(&ZERO_CODE, None);
}

#[test]
fn catalog_list_available_code_restores_alternative_xml_221() {
    check_catalog_list(&ZERO_CODE, Some(9));
}

#[test]
fn catalog_list_zero_length_description_keeps_alternative_xml_220() {
    check_catalog_list(&ZERO_DESC, None);
}

#[test]
fn catalog_list_available_description_restores_alternative_xml_220() {
    check_catalog_list(&ZERO_DESC, Some(25));
}

#[test]
fn plain_source_manifest_is_retained_exact_while_current_annotation_is_regenerated() {
    for minor in [20, 21] {
        let (source, expected) = plain_native(minor);
        assert_eq!(current(&source, minor), expected);
        let generated = xml_to_edt(&source, &options(minor)).unwrap();
        assert!(
            generated
                .accounting
                .iter()
                .any(|r| r.path.as_str() == "ConfigDumpInfo.xml"
                    && r.disposition == Disposition::Retained)
        );
        let returned = edt_to_xml(
            &Project::from_tree(generated.tree.clone()).unwrap(),
            &options(minor),
        )
        .unwrap()
        .tree;
        assert_eq!(
            returned, source,
            "whole provenance must retain the original manifest and all original bytes"
        );
        let stripped = altered(&generated.tree, true, None);
        let current_native = edt_to_xml(&Project::from_tree(stripped).unwrap(), &options(minor))
            .unwrap()
            .tree;
        assert_eq!(current(&current_native, minor), expected);
        let current_cdf = bytes(&current_native, "ConfigDumpInfo.xml");
        assert!(
            read_native_data_path_annotation(current_cdf, FormatVersion::new(2, minor))
                .unwrap()
                .is_some()
        );
        assert_ne!(current_cdf, bytes(&source, "ConfigDumpInfo.xml"));
        assert!(!String::from_utf8_lossy(current_cdf).contains("configVersion="));
        assert!(!String::from_utf8_lossy(current_cdf).contains("unrelated retained storage note"));
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("input");
        std::fs::create_dir(&input).unwrap();
        publish(&source, &input);
        let generated = read_directory_source(&input)
            .unwrap()
            .xml_to_edt(&options(minor))
            .unwrap();
        assert!(
            generated
                .accounting
                .iter()
                .any(|r| r.path == "ConfigDumpInfo.xml" && r.disposition == Disposition::Retained)
        );
        let project = tmp.path().join("project");
        generated.publish_new(&project).unwrap();
        let returned = read_directory_project(&project)
            .unwrap()
            .edt_to_xml(&options(minor))
            .unwrap();
        let output = tmp.path().join("output");
        returned.publish_new(&output).unwrap();
        assert_eq!(
            read_xml_source(&output, ReaderLimits::default()).unwrap(),
            source
        );
        let stripped_dir = tmp.path().join("stripped");
        std::fs::create_dir(&stripped_dir).unwrap();
        let memory = xml_to_edt(&source, &options(minor)).unwrap();
        publish(&altered(&memory.tree, true, None), &stripped_dir);
        let current_dir = tmp.path().join("current");
        read_directory_project(&stripped_dir)
            .unwrap()
            .edt_to_xml(&options(minor))
            .unwrap()
            .publish_new(&current_dir)
            .unwrap();
        let current_tree = read_xml_source(&current_dir, ReaderLimits::default()).unwrap();
        assert_eq!(current(&current_tree, minor), expected);
        assert!(
            read_native_data_path_annotation(
                bytes(&current_tree, "ConfigDumpInfo.xml"),
                FormatVersion::new(2, minor)
            )
            .unwrap()
            .is_some()
        );
    }
}
