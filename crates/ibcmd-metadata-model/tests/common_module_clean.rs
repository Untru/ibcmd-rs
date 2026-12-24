//! Clean `CommonModule` path: one XML model, one schema-driven codec, all old
//! header revisions normalized to canonical V3.

use ibcmd_metadata_model::metadata_model::brace::{parse_row, serialize_row};
use ibcmd_metadata_model::metadata_model::export::{ExportContext, NameIndex, export_descriptor};
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};

const U: &str = "11111111-2222-4333-8444-555555555555";
const NIL: &str = "00000000-0000-0000-0000-000000000000";

fn xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
  <CommonModule uuid="{U}">
    <Properties>
      <Name>Модуль</Name>
      <Synonym/>
      <Comment>Комментарий</Comment>
      <Global>false</Global>
      <ClientManagedApplication>false</ClientManagedApplication>
      <Server>true</Server>
      <ExternalConnection>false</ExternalConnection>
      <ClientOrdinaryApplication>false</ClientOrdinaryApplication>
      <ServerCall>true</ServerCall>
      <Privileged>true</Privileged>
      <ReturnValuesReuse>DuringRequest</ReturnValuesReuse>
    </Properties>
  </CommonModule>
</MetaDataObject>"#
    )
}

#[test]
fn common_module_compiles_to_v3_and_exports_identically_for_all_header_revisions() {
    let xml = xml();
    let context = DescriptorContext::standalone("2.20");
    let compiled = compile_descriptor(
        "CommonModule",
        std::path::Path::new("CommonModules/Модуль.xml"),
        xml.as_bytes(),
        &context,
    )
    .expect("compile CommonModule through IR");
    let tree = parse_row(&compiled).expect("compiled row");
    let root = tree.as_list().expect("row list");
    assert_eq!(root.len(), 3);
    assert_eq!(root[0].as_atom(), Some("1"));
    let inner = root[1].as_list().expect("payload");
    assert_eq!(inner.len(), 10);
    assert_eq!(inner[0].as_atom(), Some("12"));
    assert_eq!(
        serialize_row(&inner[1]),
        serialize_row(
            &parse_row(
                format!("{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"Комментарий\",0,0,{NIL},0}}")
                    .as_bytes()
            )
            .unwrap()
        )
    );

    let export_context = ExportContext {
        names: NameIndex::default(),
        version: "2.20".to_owned(),
        compat: Compat(8, 3, 27),
    };
    let names = ibcmd_metadata_model::metadata_model::export::object_names("CommonModule", &tree)
        .expect("CommonModule names through IR model");
    assert_eq!(names.full_name, "CommonModule.Модуль");
    assert_eq!(names.uuid, U);
    assert!(names.children.is_empty());

    let exported = export_descriptor("CommonModule", &compiled, &export_context)
        .expect("export CommonModule through IR");
    assert!(exported.contains(&format!("<CommonModule uuid=\"{U}\">")));
    assert!(exported.contains("<Name>Модуль</Name>"));
    assert!(exported.contains("<Comment>Комментарий</Comment>"));
    assert!(exported.contains("<Server>true</Server>"));
    assert!(exported.contains("<ServerCall>true</ServerCall>"));
    assert!(exported.contains("<Privileged>true</Privileged>"));
    assert!(exported.contains("<ReturnValuesReuse>DuringRequest</ReturnValuesReuse>"));

    let old_headers = [
        format!("{{0,{{0,0,{U}}},\"Модуль\",{{0}},\"Комментарий\"}}"),
        format!(
            "{{1,{{0,0,{U}}},\"Модуль\",{{0}},\"Комментарий\",0,1,7f676314-716a-4d54-8335-a71a3857b21c,3}}"
        ),
        format!("{{2,{{1,0,{U}}},\"Модуль\",{{0}},\"Комментарий\",0,0,{NIL}}}"),
    ];
    let tail = "0,1,0,1,0,0,1,1";
    for header in old_headers {
        let row = format!("{{1,{{12,{header},{tail}}},0}}");
        let tree = parse_row(row.as_bytes()).expect("old row");
        assert_eq!(
            export_descriptor("CommonModule", &serialize_row(&tree), &export_context).unwrap(),
            exported,
            "old header must export the same XML"
        );
        let old_names =
            ibcmd_metadata_model::metadata_model::export::object_names("CommonModule", &tree)
                .unwrap();
        assert_eq!(old_names.full_name, "CommonModule.Модуль");
        assert_eq!(old_names.uuid, U);
    }
}

#[test]
fn common_module_replacement_requires_explicit_ordinary_flag() {
    use ibcmd_metadata_model::metadata_model::descriptor_patch::{
        compile_common_module_descriptor_blob, compile_new_common_module_descriptor_blob,
    };

    let full = xml();
    let reset = "<ClientOrdinaryApplication>false</ClientOrdinaryApplication>";
    let enabled = "<ClientOrdinaryApplication>true</ClientOrdinaryApplication>";
    for (old, new, expected) in [(enabled, reset, false), (reset, enabled, true)] {
        let input = full.replace(reset, old);
        let base = compile_new_common_module_descriptor_blob(input.as_bytes()).unwrap();
        assert_eq!(base.properties.uuid, U);
        assert_ne!(base.properties.client_ordinary_application, expected);

        let omitted = full.replace(reset, "");
        let error = compile_common_module_descriptor_blob(&base.blob, omitted.as_bytes())
            .err()
            .expect("an omitted flag cannot reset the stored bit");
        assert!(
            error.to_string().contains("ClientOrdinaryApplication"),
            "{error}"
        );

        let edited = full.replace(reset, new);
        let changed = compile_common_module_descriptor_blob(&base.blob, edited.as_bytes()).unwrap();
        assert_eq!(changed.properties.uuid, U);
        assert_eq!(changed.properties.client_ordinary_application, expected);
        let created = compile_new_common_module_descriptor_blob(edited.as_bytes()).unwrap();
        assert_eq!(changed.blob, created.blob);
    }
}
