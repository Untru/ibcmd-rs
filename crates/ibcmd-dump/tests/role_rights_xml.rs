//! Native role streams and expected field order from #1418 and #1419.
//! Only the object identity comes from the caller's reference index.
use ibcmd_compiler_families::compiler::bodies::rights::initial::{
    Inventory, Target, validate_plaintext,
};
use ibcmd_dump::mssql_dump::role_rights_xml_from_blob;
use ibcmd_metadata_blob::{MetadataSourceContext, role_rights_writer::write_role_rights};
use ibcmd_module_blob::deflate_raw;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

const OWNER: &str = "11111111-1111-4111-8111-111111111111";

fn stream(table: &str) -> String {
    format!("\u{feff}{{10,{{1,{{{{1,{OWNER},0,0}},{table}}}}},{{0}},4294967295,1,0,4294967295}}")
}

fn export(owner: &str, table: &str) -> Option<String> {
    let row = deflate_raw(stream(table).as_bytes()).unwrap();
    role_rights_xml_from_blob(
        &row,
        &BTreeMap::from([(OWNER.into(), owner.into())]),
        &BTreeMap::new(),
    )
}

fn expected(owner: &str, rights: &str) -> String {
    format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<Rights xmlns=\"http://v8.1c.ru/8.2/roles\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"Rights\" version=\"2.20\">\r\n\
\t<setForNewObjects>false</setForNewObjects>\r\n\
\t<setForAttributesByDefault>true</setForAttributesByDefault>\r\n\
\t<independentRightsOfChildObjects>false</independentRightsOfChildObjects>\r\n\
\t<object>\r\n\t\t<name>{owner}</name>\r\n{rights}\t</object>\r\n</Rights>"
    )
}

fn check_round_trip(owner: &str, table: &str, xml: &str) {
    let rendered = export(owner, table).unwrap();
    assert_eq!(rendered, xml);
    let (kind, name) = owner.split_once('.').unwrap();
    let root = PathBuf::from("source");
    let descriptor = format!(
        r#"<MetaDataObject><{kind} uuid="{OWNER}"><Properties><Name>{name}</Name></Properties></{kind}></MetaDataObject>"#
    );
    let files = HashMap::from([(
        root.join(format!("{kind}s/{name}.xml")),
        Arc::new(descriptor.into_bytes()),
    )]);
    let context = MetadataSourceContext::with_preloaded(root, Arc::new(files));
    let row = write_role_rights(rendered.as_bytes(), context.role_rights_source()).unwrap();
    validate_plaintext(&row.plain, &inventory(kind, name)).unwrap();
    let encoded = deflate_raw(&row.plain).unwrap();
    assert_eq!(
        role_rights_xml_from_blob(&encoded, &row.object_refs, &row.field_refs).as_deref(),
        Some(xml)
    );
}

#[test]
fn external_source_authentication_rights_survive_individually_and_together() {
    const AUTH: [(&str, &str); 3] = [
        (
            "aad14f33-8a70-48dd-acd1-a661fe5b4263",
            "StandardAuthenticationChange",
        ),
        (
            "669fef9d-9d4c-4333-8237-66351429d935",
            "SessionStandardAuthenticationChange",
        ),
        (
            "963624dc-9b02-4c20-a3f0-015ac64c6d81",
            "SessionOSAuthenticationChange",
        ),
    ];
    let owner = "ExternalDataSource.ВнешнийИсточникДанных1";
    for extra in [&AUTH[..0], &AUTH[..1], &AUTH[1..2], &AUTH[2..], &AUTH[..]] {
        let mut table = String::from("{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,1");
        let right = |name: &str| {
            format!(
                "\t\t<right>\r\n\t\t\t<name>{name}</name>\r\n\t\t\t<value>true</value>\r\n\t\t</right>\r\n"
            )
        };
        let mut rights = right("Use");
        for (id, name) in extra {
            table.push_str(&format!(",{id},1"));
            rights.push_str(&right(name));
        }
        table.push('}');
        let xml = expected(owner, &rights);
        if extra.is_empty() {
            assert_eq!(xml.len(), 579);
        }
        check_round_trip(owner, &table, &xml);
    }
}

fn restricted(fields: &str) -> String {
    const READ: &str = "1c87578f-9e09-4ec0-a991-5629c87b1588";
    let blocks = format!(r#"{{2,{{1,"WHERE FALSE",0}},{{1,"",{fields}}}}}"#);
    format!("{{1,1,{READ},1,1,{{{READ},{blocks}}}}}")
}

fn check_fields(stored: &str, names: &[&str]) {
    let owner = "Document.Документ1";
    let fields: String = names
        .iter()
        .map(|name| format!("\t\t\t\t<field>{name}</field>\r\n"))
        .collect();
    let xml = expected(
        owner,
        &format!(
            "\t\t<right>\r\n\t\t\t<name>Read</name>\r\n\t\t\t<value>true</value>\r\n\
\t\t\t<restrictionByCondition>\r\n\t\t\t\t<condition>WHERE FALSE</condition>\r\n\t\t\t</restrictionByCondition>\r\n\
\t\t\t<restrictionByCondition>\r\n{fields}\t\t\t\t<condition/>\r\n\t\t\t</restrictionByCondition>\r\n\t\t</right>\r\n"
        ),
    );
    if names.len() == 1 {
        assert_eq!(xml.len(), 747);
    }
    check_round_trip(owner, &restricted(stored), &xml);
}

#[test]
fn an_empty_condition_with_a_field_is_not_a_placeholder() {
    check_fields("1,{{0},{-2}}", &["Number"]);
}

#[test]
fn multiple_fields_include_ref_in_xml_order() {
    check_fields(
        "5,{{0},{-5}},{{0},{-3}},{{0},{-4}},{{0},{-2}},{{0},{-7}}",
        &["Date", "DeletionMark", "Number", "Posted", "Ref"],
    );
}

#[test]
fn standard_field_names_and_slots_keep_the_same_order_after_compilation() {
    for fields in [r#"2,"Ref",{{0},{-2}}"#, r#"2,{1,"Ref"},{{0},{-2}}"#] {
        validate_plaintext(
            stream(&restricted(fields)).as_bytes(),
            &inventory("Document", "Документ1"),
        )
        .unwrap();
        check_fields(fields, &["Number", "Ref"]);
    }
}

#[test]
fn multiple_fields_include_document_data_version() {
    check_fields(
        "5,{{0},{-6}},{{0},{-3}},{{0},{-4}},{{0},{-2}},{{0},{-7}}",
        &["DataVersion", "Date", "DeletionMark", "Number", "Posted"],
    );
}

fn inventory(kind: &str, name: &str) -> Inventory {
    let mut inventory = Inventory::default();
    inventory
        .insert(
            OWNER,
            Target {
                kind: kind.into(),
                name: name.into(),
                full_name: format!("{kind}.{name}"),
                parent: None,
                chart: None,
                max_dimensions: None,
            },
        )
        .unwrap();
    inventory
}

#[test]
fn initial_import_checks_each_field_against_the_document() {
    let inventory = inventory("Document", "Test");
    let validate =
        |payload| validate_plaintext(stream(&restricted(payload)).as_bytes(), &inventory);
    validate("2,{{0},{-2}},{{0},{-6}}").unwrap();
    validate(r#"1,"DataVersion""#).unwrap();
    for bad in [
        "2,{{0},{-2}}",
        "1,{{0},{-2}},{{0},{-6}}",
        "2,{{0},{-2}},{{0},{-9999}}",
    ] {
        assert!(validate(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_complete_field_table_must_be_known_and_match_its_count() {
    for fields in [
        "2,{{0},{-2}}",
        "1,{{0},{-2}},{{0},{-3}}",
        "2,{{0},{-2}},{{0},{-9999}}",
    ] {
        assert_eq!(export("Document.Документ1", &restricted(fields)), None);
    }
}
