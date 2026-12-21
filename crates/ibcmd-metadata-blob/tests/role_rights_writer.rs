use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ibcmd_metadata_blob::MetadataSourceContext;
use ibcmd_metadata_blob::role_rights_writer::write_role_rights;

fn assert_stored_table(kind: &str, rights: &str, table: &str) {
    let id = "11111111-0000-4000-8000-000000000001";
    let root = PathBuf::from("source");
    let descriptor = format!(
        r#"<MetaDataObject><{kind} uuid="{id}"><Properties><Name>Test</Name></Properties></{kind}></MetaDataObject>"#
    );
    let files = HashMap::from([(
        root.join(format!("{kind}s/Test.xml")),
        Arc::new(descriptor.into_bytes()),
    )]);
    let source = MetadataSourceContext::with_preloaded(root, Arc::new(files));
    let xml = format!(
        r#"<Rights xmlns="http://v8.1c.ru/8.2/roles" version="2.20">
            <object><name>{kind}.Test</name>{rights}</object>
        </Rights>"#
    );
    let row = write_role_rights(xml.as_bytes(), source.role_rights_source()).unwrap();
    assert_eq!(
        String::from_utf8(row.plain).unwrap().replace("\r\n", ""),
        format!("\u{feff}{{10,{{1,{{{{1,{id},0,0}},{table}}}}},{{0}},4294967295,1,0,4294967295}}")
    );
}

#[test]
fn writes_document_read_conditions_with_one_or_many_standard_fields() {
    let read = "1c87578f-9e09-4ec0-a991-5629c87b1588";
    for (names, block) in [
        ("Number", r#"{1,"",1,{{0},{-2}}}"#),
        (
            "Date DeletionMark Number Posted Ref",
            r#"{1,"",5,{{0},{-3}},{{0},{-4}},{{0},{-2}},{{0},{-7}},{{0},{-5}}}"#,
        ),
        (
            "DataVersion Date DeletionMark Number Posted",
            r#"{1,"",5,{{0},{-6}},{{0},{-3}},{{0},{-4}},{{0},{-2}},{{0},{-7}}}"#,
        ),
    ] {
        let fields = names
            .split_whitespace()
            .map(|name| format!("<field>{name}</field>"))
            .collect::<String>();
        let rights = format!(
            "<right><name>Read</name><value>true</value>
                <restrictionByCondition><condition>WHERE FALSE</condition></restrictionByCondition>
                <restrictionByCondition>{fields}<condition/></restrictionByCondition>
            </right>"
        );
        let table = format!(r#"{{1,1,{read},1,1,{{{read},{{2,{{1,"WHERE FALSE",0}},{block}}}}}}}"#);
        assert_stored_table("Document", &rights, &table);
    }
}

#[test]
fn writes_external_data_source_authentication_rights_individually_and_together() {
    let changes = [
        (
            "StandardAuthenticationChange",
            "aad14f33-8a70-48dd-acd1-a661fe5b4263",
        ),
        (
            "SessionStandardAuthenticationChange",
            "669fef9d-9d4c-4333-8237-66351429d935",
        ),
        (
            "SessionOSAuthenticationChange",
            "963624dc-9b02-4c20-a3f0-015ac64c6d81",
        ),
    ];
    for extra in [
        &changes[..0],
        &changes[..1],
        &changes[1..2],
        &changes[2..],
        &changes[..],
    ] {
        let mut rights = String::from("<right><name>Use</name><value>true</value></right>");
        let mut table = String::from("{0,c6de80da-a4f7-4ce9-bbeb-0b00ea564ec1,1");
        for (name, id) in extra {
            rights.push_str(&format!(
                "<right><name>{name}</name><value>true</value></right>"
            ));
            table.push_str(&format!(",{id},1"));
        }
        table.push('}');
        assert_stored_table("ExternalDataSource", &rights, &table);
    }
}
