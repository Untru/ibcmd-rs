//! Register metadata uses ClassSchema for both the owner and its children.
use super::{DescriptorContext, ObjectXml, brace::Brace};
use anyhow::{Context, Result, ensure};
#[path = "registers_export.rs"]
pub(crate) mod export;
pub use export::matches_native_information_register_projection;
#[path = "registers_parts.rs"]
pub mod parts;
pub fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    let codec = super::ir_codec::for_kind(object.kind)
        .ok_or_else(|| anyhow::anyhow!("unknown register kind {}", object.kind))?;
    super::ir_codec::compile_row_from_object(codec, object, context)
}

pub const INFORMATION_REGISTER_GENERATED_TYPES: &[&str] = &[
    "Record",
    "Manager",
    "Selection",
    "List",
    "RecordSet",
    "RecordKey",
    "RecordManager",
];

const INFORMATION_REGISTER_PERIODICITY: &[(&str, i64)] =
    ibcmd_schema::information_register_policy::PERIODICITY;
const WRITE_MODE: &[(&str, i64)] = ibcmd_schema::information_register_policy::WRITE_MODE;
use ibcmd_format_schema::information_register::{
    INFORMATION_REGISTER_ATTRIBUTE_CLASS as IR_ATTRIBUTES,
    INFORMATION_REGISTER_DIMENSION_CLASS as IR_DIMENSIONS,
    INFORMATION_REGISTER_RESOURCE_CLASS as IR_RESOURCES,
};
use ibcmd_format_schema::{basic_db_object::DbCollectionKind, document_journal};

pub(crate) fn owned_command_collection(kind: &str) -> Option<&'static str> {
    let collections = match kind {
        ibcmd_schema::metadata_storage_facts::INFORMATION_REGISTER_KIND => {
            ibcmd_format_schema::information_register::COLLECTIONS
        }
        ibcmd_schema::metadata_kind::DOCUMENT_JOURNAL_KIND => document_journal::COLLECTIONS,
        _ => return None,
    };
    collections
        .iter()
        .find_map(|c| matches!(c.kind, DbCollectionKind::Commands { .. }).then_some(c.class_uuid))
}

/// The complete journal's top-level collection order belongs to its own
/// descriptor schema (not the generic reference-owner layout). Return
/// only its separately stored Form identities after binding every class.
pub fn journal_initial_forms(
    row: &Brace,
) -> Result<Option<ibcmd_restructure::descriptor::InitialForms>> {
    let [version, owner, count, groups @ ..] =
        row.as_list().context("journal descriptor envelope")?
    else {
        anyhow::bail!("journal descriptor envelope differs");
    };
    let classes = document_journal::COLLECTIONS;
    ensure!(
        version.as_atom() == Some("1")
            && owner.as_list().is_some()
            && count
                .as_atom()
                .and_then(|value| value.parse::<usize>().ok())
                == Some(classes.len())
            && groups.len() == classes.len(),
        "journal collection census differs"
    );
    let mut identities = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (group, collection) in groups.iter().zip(classes) {
        let [class, count, members @ ..] =
            group.as_list().context("journal collection envelope")?
        else {
            anyhow::bail!("journal collection envelope differs");
        };
        ensure!(
            class.as_atom() == Some(collection.class_uuid)
                && count
                    .as_atom()
                    .and_then(|value| value.parse::<usize>().ok())
                    == Some(members.len()),
            "journal declaring class/count differs"
        );
        if matches!(collection.kind, DbCollectionKind::Forms(_)) {
            for member in members {
                let id = member
                    .as_atom()
                    .context("journal Form identity is not an atom")?;
                let parsed = uuid::Uuid::parse_str(id)?;
                ensure!(
                    !parsed.is_nil() && parsed.to_string() == id && seen.insert(id),
                    "invalid or duplicate journal Form identity"
                );
                identities.push(id.to_owned());
            }
        }
    }
    Ok(
        (!identities.is_empty()).then_some(ibcmd_restructure::descriptor::InitialForms {
            class: document_journal::FORMS_COLLECTION_CLASS,
            ids: identities,
        }),
    )
}

/// Existing canonical collection classes for journals and body-owning register families.
pub(crate) fn owned_body_classes(kind: &str) -> Option<Vec<(&'static str, &'static str)>> {
    let collections = if kind == ibcmd_schema::metadata_kind::DOCUMENT_JOURNAL_KIND {
        document_journal::COLLECTIONS
    } else {
        ibcmd_ir::register_codec::register_spec(kind)?.collections
    };
    let mut classes = Vec::new();
    for tag in ["Form", "Template", "Command", "Recalculation"] {
        if tag == ibcmd_schema::metadata_kind::COMMAND_KIND
            && owned_command_collection(kind).is_none()
        {
            continue;
        }
        if let Some(c) = collections.iter().find(|c| c.xml_tag == tag) {
            classes.push((c.class_uuid, c.xml_tag));
        }
    }
    Some(classes)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::parts::StandardAttributes;
    use super::*;
    use crate::metadata_model::brace::serialize;
    use crate::metadata_model::index::ConfigIndex;
    use crate::metadata_model::xml::MetadataXml;
    use ibcmd_metadata_blob::MetadataSourceContext;
    use ibcmd_restructure::brace_list;

    #[test]
    fn journal_forms_require_the_declared_collection_order() {
        use ibcmd_format_schema::basic_db_object::TEMPLATES_COLLECTION_CLASS;
        use ibcmd_schema::metadata_kind::DOCUMENT_JOURNAL_KIND;

        let id = uuid::Uuid::new_v4().to_string();
        let mut row = brace_list![
            Brace::num(1),
            Brace::List(vec![]),
            Brace::num(4),
            parts::collection(TEMPLATES_COLLECTION_CLASS, vec![]),
            parts::collection(document_journal::COLUMNS_COLLECTION_CLASS, vec![]),
            parts::collection(document_journal::COMMANDS_COLLECTION_CLASS, vec![]),
            parts::collection(
                document_journal::FORMS_COLLECTION_CLASS,
                vec![Brace::uuid(&id)]
            )
        ];
        let forms = journal_initial_forms(&row).unwrap().unwrap();
        assert_eq!(forms.class, document_journal::FORMS_COLLECTION_CLASS);
        assert_eq!(forms.ids, [id]);
        assert_eq!(
            owned_body_classes(DOCUMENT_JOURNAL_KIND).unwrap(),
            [
                (document_journal::FORMS_COLLECTION_CLASS, "Form"),
                (TEMPLATES_COLLECTION_CLASS, "Template"),
                (document_journal::COMMANDS_COLLECTION_CLASS, "Command"),
            ]
        );
        row.as_list_mut().unwrap().swap(4, 5);
        assert!(journal_initial_forms(&row).is_err());
    }

    const NAMESPACES: &str = r#"xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#;

    fn context(compatibility: &str) -> DescriptorContext {
        let index = ConfigIndex {
            compatibility_mode: Some(compatibility.to_string()),
            ..ConfigIndex::default()
        };
        DescriptorContext {
            root: PathBuf::new(),
            index,
            source: MetadataSourceContext::new(PathBuf::new()),
            version: "2.20".to_string(),
        }
    }

    fn object<'a>(doc: &'a MetadataXml, kind: &'a str) -> ObjectXml<'a> {
        let element = doc.object().unwrap();
        ObjectXml {
            element,
            kind,
            uuid: element.attr("uuid").unwrap().to_ascii_lowercase(),
            name: element
                .path(&["Properties", "Name"])
                .map(|name| name.text.clone())
                .unwrap_or_default(),
            path: Path::new("test.xml"),
        }
    }

    #[test]
    fn numerator_matches_the_stored_row() {
        let xml = format!(
            r#"<MetaDataObject {NAMESPACES} version="2.20"><DocumentNumerator uuid="5c85fe94-66e5-42be-852a-9c90f6242257"><Properties><Name>СчетаФактурыВыданные</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Счета-фактуры выданные</v8:content></v8:item><v8:item><v8:lang>en</v8:lang><v8:content>Issued tax invoices</v8:content></v8:item></Synonym><Comment/><NumberType>String</NumberType><NumberLength>12</NumberLength><NumberAllowedLength>Fixed</NumberAllowedLength><NumberPeriodicity>Year</NumberPeriodicity><CheckUnique>false</CheckUnique></Properties></DocumentNumerator></MetaDataObject>"#
        );
        let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
        let tree = compile(
            &object(&doc, "DocumentNumerator"),
            &context("Version8_3_27"),
        )
        .unwrap();
        assert_eq!(
            serialize(&tree),
            "{1,\r\n{3,\r\n{3,\r\n{1,0,5c85fe94-66e5-42be-852a-9c90f6242257},\"СчетаФактурыВыданные\",\r\n{2,\"ru\",\"Счета-фактуры выданные\",\"en\",\"Issued tax invoices\"},\"\",0,0,00000000-0000-0000-0000-000000000000,0},1,12,1,0,0},0}"
        );
    }

    #[test]
    fn standard_attribute_bag_follows_the_compatibility_mode() {
        let xml = format!(
            r#"<MetaDataObject {NAMESPACES} version="2.20"><InformationRegister uuid="9706f479-a13c-4fed-b046-9fa602b3a01e"><Properties><Name>R</Name><StandardAttributes><xr:StandardAttribute name="Period"><xr:LinkByType/><xr:FillChecking>ShowError</xr:FillChecking><xr:MultiLine>false</xr:MultiLine><xr:FillFromFillingValue>false</xr:FillFromFillingValue><xr:CreateOnInput>Auto</xr:CreateOnInput><xr:TypeReductionMode>TransformValues</xr:TypeReductionMode><xr:MaxValue xsi:nil="true"/><xr:ToolTip><v8:item><v8:lang>ru</v8:lang><v8:content>Дата</v8:content></v8:item></xr:ToolTip><xr:ExtendedEdit>false</xr:ExtendedEdit><xr:Format/><xr:ChoiceForm/><xr:QuickChoice>Auto</xr:QuickChoice><xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput><xr:EditFormat/><xr:PasswordMode>false</xr:PasswordMode><xr:DataHistory>Use</xr:DataHistory><xr:MarkNegatives>false</xr:MarkNegatives><xr:MinValue xsi:nil="true"/><xr:Synonym/><xr:Comment/><xr:FullTextSearch>Use</xr:FullTextSearch><xr:ChoiceParameterLinks/><xr:FillValue xsi:nil="true"/><xr:Mask/><xr:ChoiceParameters/></xr:StandardAttribute></StandardAttributes></Properties></InformationRegister></MetaDataObject>"#
        );
        let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
        let object = object(&doc, "InformationRegister");
        for (mode, header, keys) in [("Version8_3_24", "13", "24"), ("Version8_3_27", "14", "25")] {
            let tree = StandardAttributes::from_xml(&object, &context(mode), |name| {
                ibcmd_format_schema::information_register::STANDARD_ATTRIBUTES
                    .iter()
                    .find_map(|(n, v)| (*n == name).then(|| brace_list![Brace::num(*v)]))
            })
            .unwrap()
            .to_brace();
            // {1,{1,1,{-2},510405d3-...,<bag>}}
            assert_eq!(tree.at(&[1, 2]), Some(&brace_list![Brace::num(-2)]));
            let bag = tree.at(&[1, 4]).unwrap();
            assert_eq!(bag.at(&[0]).and_then(Brace::as_atom), Some(header));
            assert_eq!(bag.at(&[1]).and_then(Brace::as_atom), Some(keys));
            let items = bag.as_list().unwrap();
            let tool_tip = items
                .iter()
                .position(|item| item.as_atom() == Some("4690ff70-e3fa-4914-9127-6a9acc5fc949"))
                .unwrap();
            assert_eq!(
                items[tool_tip + 1],
                brace_list![
                    Brace::str("#"),
                    Brace::atom("87024738-fc2a-4436-ada1-df79d395c424"),
                    brace_list![Brace::num(1), Brace::str("ru"), Brace::str("Дата")],
                ]
            );
        }
    }

    #[test]
    fn shortcuts_sum_the_modifiers() {
        use super::parts::shortcut;
        assert_eq!(serialize(&shortcut("Ctrl+Shift+S").unwrap()), "{0,83,12}");
        assert_eq!(serialize(&shortcut("F5").unwrap()), "{0,116,0}");
        assert_eq!(serialize(&shortcut("").unwrap()), "{0,0,0}");
        assert!(shortcut("Ctrl+Space").is_err());
    }

    fn storage_resource_case(
        platform: &str,
        version: &str,
    ) -> (Brace, crate::metadata_model::export::ExportContext) {
        use crate::metadata_model::export::{ExportContext, NameIndex};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(platform)
            .join("corpus-defined-type-resource/native");
        let path = root.join("InformationRegisters/CovDefinedResourceTemplate.xml");
        let source = std::fs::read(&path).unwrap();
        let descriptor = DescriptorContext::new(&root, version).unwrap();
        let row = crate::metadata_model::compile_descriptor(
            "InformationRegister",
            &path,
            &source,
            &descriptor,
        )
        .unwrap();
        let context = ExportContext {
            names: NameIndex::from_config_index(&descriptor.index),
            version: version.to_owned(),
            compat: crate::metadata_model::objects::parts::compatibility(&descriptor),
        };
        (
            crate::metadata_model::brace::parse_row(&row).unwrap(),
            context,
        )
    }

    fn first_resource(row: &mut Brace) -> &mut Vec<Brace> {
        first_field(row, IR_RESOURCES)
    }

    fn first_field<'a>(row: &'a mut Brace, class: &str) -> &'a mut Vec<Brace> {
        let collection = row
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find(|node| node.at(&[0]).and_then(Brace::as_atom) == Some(class))
            .unwrap()
            .as_list_mut()
            .unwrap();
        collection[2].as_list_mut().unwrap()[0]
            .as_list_mut()
            .unwrap()
    }

    #[test]
    fn information_register_resource_compiles_native_binary_storage_location() {
        for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
            let (mut row, _) = storage_resource_case(platform, version);
            // The pinned platform-proven ValueStorage resource stores DontUse
            // in its wrapper, independently of the common attribute body.
            assert_eq!(first_resource(&mut row)[5], Brace::num(1), "{platform}");
        }
    }

    #[test]
    fn information_register_resource_exports_native_binary_storage_location() {
        for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
            let (mut row, context) = storage_resource_case(platform, version);
            // Keep the native wrapper value even while testing a compiler
            // that does not yet preserve it, so the reader fails independently.
            first_resource(&mut row)[5] = Brace::num(1);
            let exported =
                crate::metadata_model::export::decode_object("InformationRegister", &row, &context)
                    .unwrap();
            let properties = exported
                .path(&["ChildObjects", "Resource", "Properties"])
                .unwrap();
            assert_eq!(
                properties.child_text("BinaryDataStorageLocationUse"),
                Some("DontUse"),
                "{platform}"
            );
            assert_eq!(
                properties.children.last().unwrap().name,
                "BinaryDataStorageLocationUse"
            );

            first_resource(&mut row)[5] = Brace::num(0);
            let absent =
                crate::metadata_model::export::decode_object("InformationRegister", &row, &context)
                    .unwrap();
            assert!(
                absent
                    .path(&[
                        "ChildObjects",
                        "Resource",
                        "Properties",
                        "BinaryDataStorageLocationUse"
                    ])
                    .is_none()
            );

            first_resource(&mut row)[5] = Brace::num(2);
            assert!(
                crate::metadata_model::export::decode_object("InformationRegister", &row, &context)
                    .is_err()
            );
        }
    }

    #[test]
    fn information_register_attribute_preserves_the_shared_storage_tail() {
        for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(platform)
                .join("corpus-defined-type-resource/native");
            let path = root.join("InformationRegisters/CovDefinedResourceTemplate.xml");
            let mut document = MetadataXml::parse(&std::fs::read(path).unwrap()).unwrap();
            let children = document.root.children[0]
                .children
                .iter_mut()
                .find(|node| node.name == "ChildObjects")
                .unwrap();
            // Synthetic Attribute witness: reuse the native ValueStorage
            // field body in the Attribute's existing shared-tail profile.
            // No fresh native Attribute measurement is claimed.
            children.children.retain(|node| node.name != "Attribute");
            children
                .children
                .iter_mut()
                .find(|node| node.name == "Resource")
                .unwrap()
                .name = "Attribute".to_owned();
            let descriptor = DescriptorContext::new(&root, version).unwrap();
            let mut row = compile(&object(&document, "InformationRegister"), &descriptor).unwrap();
            let field = first_field(&mut row, IR_ATTRIBUTES);
            assert_eq!(field[0], Brace::num(5));
            assert_eq!(field[5], Brace::num(1));
            let context = crate::metadata_model::export::ExportContext {
                names: crate::metadata_model::export::NameIndex::from_config_index(
                    &descriptor.index,
                ),
                version: version.to_owned(),
                compat: crate::metadata_model::objects::parts::compatibility(&descriptor),
            };
            let exported =
                crate::metadata_model::export::decode_object("InformationRegister", &row, &context)
                    .unwrap();
            assert_eq!(
                exported
                    .path(&["ChildObjects", "Attribute", "Properties"])
                    .unwrap()
                    .child_text("BinaryDataStorageLocationUse"),
                Some("DontUse")
            );
            first_field(&mut row, IR_ATTRIBUTES)[5] = Brace::num(0);
            let absent =
                crate::metadata_model::export::decode_object("InformationRegister", &row, &context)
                    .unwrap();
            assert!(
                absent
                    .path(&[
                        "ChildObjects",
                        "Attribute",
                        "Properties",
                        "BinaryDataStorageLocationUse"
                    ])
                    .is_none()
            );
        }
    }
}
