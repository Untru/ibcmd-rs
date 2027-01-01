//! Shared identity and body references for schema-driven application descriptors.

#[path = "objects_parts.rs"]
#[doc(hidden)]
pub mod parts;

use anyhow::{Context, Result, ensure};
use ibcmd_schema::business_task as task_layout;
use ibcmd_schema::metadata_kind as kind_name;
use uuid::Uuid;

use super::brace::Brace;
use super::{DescriptorContext, ObjectXml};
pub(crate) use ibcmd_restructure::descriptor::*;

/// Inspect the native Task tag/layout's two reserved UUID positions. Their
/// atoms are preserved in the original CF descriptor; callers admitting a
/// closed configuration must also exclude collisions with published IDs.
pub fn task_reserved_uuids(row: &Brace) -> Result<Vec<Uuid>> {
    let fields = row.as_list().context("Task descriptor is not a list")?;
    let [version, owner, ..] = fields else {
        anyhow::bail!("invalid Task descriptor envelope")
    };
    let owner = owner
        .as_list()
        .context("Task descriptor owner is not a list")?;
    ensure!(
        version == &Brace::num(1)
            && owner.len() == task_layout::TASK_OWNER_FIELDS
            && owner.first() == Some(&Brace::num(task_layout::TASK_OWNER_TAG)),
        "unmeasured Task reserved UUID layout"
    );
    let mut values = Vec::new();
    for slot in task_layout::TASK_RESERVED_UUID_SLOTS {
        let text = owner[slot]
            .as_atom()
            .context("Task reserved UUID is not an atom")?;
        let id = Uuid::parse_str(text).context("invalid Task reserved UUID")?;
        ensure!(
            id.hyphenated().to_string() == text,
            "noncanonical Task reserved UUID spelling"
        );
        if !id.is_nil() {
            values.push(id);
        }
    }
    Ok(values)
}

/// Compare the complete typed Task descriptor after projecting only the two
/// measured dormant CF positions to the nil values of its XML compiler.
/// No stored descriptor bytes are changed; namespace collisions are checked
/// by the complete first-publication planner before returning its result.
pub fn matches_native_task_projection(stored: &Brace, rebuilt: &Brace) -> Result<bool> {
    if stored == rebuilt {
        return Ok(true);
    }
    task_reserved_uuids(stored)?;
    ensure!(
        task_reserved_uuids(rebuilt)?.is_empty(),
        "Task XML reconstruction has a nonnil reserved UUID"
    );
    let mut projected = stored.clone();
    let owner = projected
        .as_list_mut()
        .and_then(|fields| fields.get_mut(1))
        .and_then(Brace::as_list_mut)
        .context("Task descriptor owner is not a list")?;
    for slot in task_layout::TASK_RESERVED_UUID_SLOTS {
        owner[slot] = Brace::nil_uuid();
    }
    Ok(projected == *rebuilt)
}

pub fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    let codec = super::ir_codec::for_kind(object.kind).context("unregistered object descriptor")?;
    super::ir_codec::compile_row_from_object(codec, object, context)
}

/// Body-owning collection identities from the existing typed layouts.
/// This reader does not alter encoding or admit a new dynamic body family.
#[doc(hidden)]
pub fn owned_body_classes(kind: &str) -> Option<Vec<(&'static str, &'static str)>> {
    if let Some(layout) = layout(kind) {
        return Some(
            layout
                .collections
                .iter()
                .filter_map(|(class, role)| match role {
                    Coll::Forms => Some((*class, "Form")),
                    Coll::Templates => Some((*class, "Template")),
                    Coll::Commands(_)
                        if matches!(
                            kind,
                            kind_name::CATALOG_KIND
                                | kind_name::DOCUMENT_KIND
                                | kind_name::REPORT_KIND
                                | kind_name::DATA_PROCESSOR_KIND
                                | kind_name::TASK_KIND
                        ) =>
                    {
                        Some((*class, ibcmd_schema::metadata_kind::COMMAND_KIND))
                    }
                    _ => None,
                })
                .collect(),
        );
    }
    super::registers::owned_body_classes(kind).or_else(|| super::simple::owned_body_classes(kind))
}

/// A command's descriptor lives inside its typed parent's collection.
#[doc(hidden)]
pub fn owned_command_id<'a>(parent_kind: &str, class: &str, item: &'a Brace) -> Option<&'a str> {
    let wrapper = if let Some(layout) = layout(parent_kind) {
        let (_, Coll::Commands(wrapper)) =
            layout.collections.iter().find(|(id, _)| *id == class)?
        else {
            return None;
        };
        *wrapper
    } else if super::registers::owned_command_collection(parent_kind) == Some(class) {
        CommandWrapper::Bare
    } else {
        return None;
    };
    let [inner, tail] = item.as_list()? else {
        return None;
    };
    let [lead, payload] = inner.as_list()? else {
        return None;
    };
    if lead.as_atom() != Some("0") || tail.as_atom() != Some("0") {
        return None;
    }
    let body = match wrapper {
        CommandWrapper::Bare => payload,
        CommandWrapper::Owner => {
            let [a, b, c, body] = payload.as_list()? else {
                return None;
            };
            if [a, b, c].iter().any(|field| field.as_atom() != Some("0")) {
                return None;
            }
            body
        }
    };
    let [lead, identity, record] = body.as_list()? else {
        return None;
    };
    let [identity_tag, id, value_class] = identity.as_list()? else {
        return None;
    };
    let record = record.as_list()?;
    let id = id.as_atom()?;
    let header = super::export::values::header(record.get(9)?).ok()?;
    (lead.as_atom() == Some("1")
        && identity_tag.as_atom() == Some("2")
        && parts::is_command_value_class(value_class)
        && record.len() == 13
        && record[0].as_atom() == Some("9")
        && header.uuid == id)
        .then_some(id)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::brace::parse_row;
    use super::super::{DescriptorContext, compile_descriptor, compile_patch_descriptor};

    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">"#;

    #[test]
    fn report_writer_layout_on_a_legacy_compatibility_configuration() -> anyhow::Result<()> {
        use super::super::{matches_report_writer_layout, root::ConfigurationShape};
        use std::{path::Path, sync::Arc};
        let dir = Path::new("report-writer-layout");
        let path = dir.join("Reports/CovUseStandardCommands_false.xml");
        let xml=fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1150/combined-stored-command-panels/native/Reports/CovUseStandardCommands_false.xml"))?;
        let xml = xml.as_slice();
        let configuration=format!(r#"{HEAD}<Configuration uuid="11111111-1111-1111-1111-111111111111"><Properties><Name>C</Name><CompatibilityMode>Version8_3_27</CompatibilityMode></Properties></Configuration></MetaDataObject>"#).replace("2.20","2.21");
        let files = [
            (
                dir.join("Configuration.xml"),
                Arc::new(configuration.into_bytes()),
            ),
            (path.clone(), Arc::new(xml.to_vec())),
        ];
        let cx =
            DescriptorContext::with_closed_files(dir, "2.21", &files, ConfigurationShape::V76)?;
        let compatibility = parse_row(&compile_descriptor("Report", &path, xml, &cx)?)?;
        assert_eq!(
            compatibility.at(&[1, 0]).and_then(|n| n.as_atom()),
            Some("19")
        );
        let writer = DescriptorContext::standalone("2.21");
        let stored = parse_row(&compile_descriptor("Report", &path, xml, &writer)?)?;
        assert_eq!(stored.at(&[1, 0]).and_then(|n| n.as_atom()), Some("20"));
        assert!(matches_report_writer_layout(&stored, &path, xml, &cx)?);
        Ok(())
    }

    #[test]
    fn patch_catalog_uses_writer_layout_in_older_compatibility() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join(format!("ibcmd-patch-catalog-{}", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir(&root)?;
        let configuration = format!(
            "{HEAD}<Configuration uuid=\"11111111-1111-1111-1111-111111111111\"><Properties><Name>C</Name><CompatibilityMode>Version8_3_24</CompatibilityMode></Properties></Configuration></MetaDataObject>"
        );
        fs::write(root.join("Configuration.xml"), configuration)?;
        let folder = root.join("Catalogs");
        fs::create_dir(&folder)?;
        let path = folder.join("ДемоНовыйСправочник.xml");
        // An explicit Owner.Deny selects the native import layout even in
        // compatibility mode. Leave it implicit to exercise the 56 -> 57 path.
        let source = include_str!("../../../../scripts/restructure-lab/s1k/skeleton_catalog.xml");
        let implicit = source.replace("<xr:TypeReductionMode>Deny</xr:TypeReductionMode>", "");
        let xml = implicit.as_bytes();
        fs::write(&path, xml)?;
        let context = DescriptorContext::new(&root, "2.20")?;
        let tag_of = |row: Vec<u8>| {
            parse_row(&row)
                .unwrap()
                .at(&[1, 0])
                .unwrap()
                .as_atom()
                .unwrap()
                .to_string()
        };
        assert_eq!(
            tag_of(compile_descriptor("Catalog", &path, xml, &context)?),
            "56"
        );
        assert_eq!(
            tag_of(compile_patch_descriptor("Catalog", &path, xml, &context)?),
            "57"
        );
        assert_eq!(
            tag_of(compile_descriptor(
                "Catalog",
                &path,
                source.as_bytes(),
                &context
            )?),
            "57"
        );
        Ok(())
    }

    /// An enum compiles to its stored row with no base: owner record,
    /// generated types, the four collections, the value records; the
    /// 8.5.1 compatibility adds the value colour.
    #[test]
    fn compiles_an_enum_without_a_base_row() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-objects-enum-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir_all(root.join("Enums")).unwrap();
        let enum_xml = format!(
            r#"{HEAD}
<Enum uuid="0D2189F1-306C-4236-836A-1A4BFC0CFF13">
<InternalInfo>
<xr:GeneratedType name="EnumRef.E" category="Ref"><xr:TypeId>e4253022-3bfb-430b-bd60-e507622d28c9</xr:TypeId><xr:ValueId>2b90a755-c5f0-4075-b543-5eaf9c0f9b54</xr:ValueId></xr:GeneratedType>
<xr:GeneratedType name="EnumManager.E" category="Manager"><xr:TypeId>6a120ac5-26bf-4c49-b7e5-37917a0c787e</xr:TypeId><xr:ValueId>e8eb2b7a-fbde-45c9-9e8a-1a2a0a0832bf</xr:ValueId></xr:GeneratedType>
<xr:GeneratedType name="EnumList.E" category="List"><xr:TypeId>3a7ddce0-9165-4ff2-ab59-f91506e04201</xr:TypeId><xr:ValueId>6d76ebe3-a08e-4c5e-ad5d-c9f739008a98</xr:ValueId></xr:GeneratedType>
</InternalInfo>
<Properties><Name>E</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Два
строки</v8:content></v8:item></Synonym><Comment/>
<UseStandardCommands>false</UseStandardCommands><Characteristics/><QuickChoice>true</QuickChoice>
<ChoiceMode>BothWays</ChoiceMode><DefaultListForm/><DefaultChoiceForm/><AuxiliaryListForm/><AuxiliaryChoiceForm/>
<ListPresentation/><ExtendedListPresentation/><Explanation/><ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput></Properties>
<ChildObjects><EnumValue uuid="a03d3535-090a-46f5-a411-3567c8c12bc1"><Properties><Name>V</Name><Synonym/><Comment/><Color>pal:Red</Color></Properties></EnumValue></ChildObjects>
</Enum></MetaDataObject>"#
        );
        let path = root.join("Enums").join("E.xml");
        fs::write(&path, &enum_xml).unwrap();
        let compile = |mode: &str| {
            fs::write(
                root.join("Configuration.xml"),
                format!(
                    "{HEAD}<Configuration uuid=\"11111111-1111-1111-1111-111111111111\"><Properties><Name>C</Name><CompatibilityMode>{mode}</CompatibilityMode></Properties></Configuration></MetaDataObject>"
                ),
            )
            .unwrap();
            let context = DescriptorContext::new(&root, "2.20").unwrap();
            let row = compile_descriptor("Enum", &path, enum_xml.as_bytes(), &context).unwrap();
            String::from_utf8(row).unwrap()
        };
        let row = compile("Version8_3_24");
        let nil = "00000000-0000-0000-0000-000000000000";
        let expected = format!(
            "\u{feff}{{1,{{20,e4253022-3bfb-430b-bd60-e507622d28c9,2b90a755-c5f0-4075-b543-5eaf9c0f9b54,\
             6a120ac5-26bf-4c49-b7e5-37917a0c787e,e8eb2b7a-fbde-45c9-9e8a-1a2a0a0832bf,\
             {{0,{{3,{{1,0,0d2189f1-306c-4236-836a-1a4bfc0cff13}},\"E\",{{1,\"ru\",\"Два\r\nстроки\"}},\"\",0,0,{nil},0}}}},\
             0,3a7ddce0-9165-4ff2-ab59-f91506e04201,6d76ebe3-a08e-4c5e-ad5d-c9f739008a98,{nil},{nil},2,1,{nil},{nil},\
             {{0}},{{0}},{{0}},{{0}},{{0,{{0}}}},0}},4,\
             {{33f2e54b-37ce-4a7a-a569-b648d7aa4634,0}},{{3daea016-69b7-4ed4-9453-127911372fe6,0}},\
             {{6d8d73a7-ba29-401d-9032-3872ec2d6433,0}},\
             {{bee0a08c-07eb-40c0-8544-5c364c171465,1,{{{{0,{{3,{{1,0,a03d3535-090a-46f5-a411-3567c8c12bc1}},\"V\",{{0}},\"\",0,0,{nil},0}}}},0}}}}}}"
        );
        // Layout breaks aside (they follow the one serializer rule), the
        // row is the stored one.
        assert_eq!(strip_layout(&row), expected);
        // The 8.5.1 compatibility spells the value colour.
        let row = compile("Version8_5_1");
        assert!(row.contains("{1,\r\n{3,\r\n{1,0,a03d3535-090a-46f5-a411-3567c8c12bc1}"));
        assert!(strip_layout(&row).contains(&format!("{nil},0}},{{4,4,{{2}},5}}}},0}}")));
        // Native 8.5.1.1529 Coverage stores palette Violet at index eight.
        let violet = enum_xml.replace("pal:Red", "pal:Violet");
        fs::write(&path, &violet).unwrap();
        let context = DescriptorContext::new(&root, "2.21").unwrap();
        let row = compile_descriptor("Enum", &path, violet.as_bytes(), &context).unwrap();
        assert!(strip_layout(std::str::from_utf8(&row).unwrap()).contains("{4,4,{8},5}"));
        let tree = super::super::brace::parse_row(&row).unwrap();
        let context = super::super::export::ExportContext {
            names: super::super::export::NameIndex::default(),
            version: "2.21".into(),
            compat: super::parts::Compat(8, 5, 1),
        };
        let decoded = super::super::export::decode_object("Enum", &tree, &context).unwrap();
        let xml = super::super::export::write_document(&decoded, "2.21");
        assert!(xml.contains("<Color>pal:Violet</Color>"));
    }

    #[test]
    fn report_v854_round_trips_main_analytics_system_schema() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-objects-report-854-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let root = root.as_path();
        fs::create_dir_all(root.join("Reports/Sales/Templates")).unwrap();
        fs::write(
            root.join("Configuration.xml"),
            r#"<MetaDataObject version="2.22"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>Test</Name><CompatibilityMode>Version8_5_4</CompatibilityMode></Properties><ChildObjects><Report>Sales</Report></ChildObjects></Configuration></MetaDataObject>"#,
        )
        .unwrap();
        let template_xml = r#"<MetaDataObject version="2.22"><Template uuid="20000000-0000-4000-8000-000000000099"><Properties><Name>MainSchema</Name><Synonym/><Comment/><TemplateType>DataCompositionSchema</TemplateType></Properties></Template></MetaDataObject>"#;
        fs::write(
            root.join("Reports/Sales/Templates/MainSchema.xml"),
            template_xml,
        )
        .unwrap();

        let report_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.22">
	<Report uuid="20000000-0000-4000-8000-000000000001">
		<InternalInfo>
			<xr:GeneratedType name="ReportObject.Sales" category="Object">
				<xr:TypeId>20000000-0000-4000-8000-000000000002</xr:TypeId>
				<xr:ValueId>20000000-0000-4000-8000-000000000003</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ReportManager.Sales" category="Manager">
				<xr:TypeId>20000000-0000-4000-8000-000000000004</xr:TypeId>
				<xr:ValueId>20000000-0000-4000-8000-000000000005</xr:ValueId>
			</xr:GeneratedType>
		</InternalInfo>
		<Properties>
			<Name>Sales</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<DefaultForm/>
			<AuxiliaryForm/>
			<MainDataCompositionSchema/>
			<MainAnalyticsSystemSchema>Report.Sales.Template.MainSchema</MainAnalyticsSystemSchema>
			<DefaultSettingsForm/>
			<AuxiliarySettingsForm/>
			<DefaultVariantForm/>
			<AuxiliaryVariantForm/>
			<VariantsStorage/>
			<SettingsStorage/>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<ExtendedPresentation/>
			<Explanation/>
		</Properties>
		<ChildObjects>
			<Template>MainSchema</Template>
		</ChildObjects>
	</Report>
</MetaDataObject>"#;
        let path = root.join("Reports/Sales.xml");
        fs::write(&path, report_xml).unwrap();
        let context = DescriptorContext::new(root, "2.22").unwrap();
        let row = compile_descriptor("Report", &path, report_xml.as_bytes(), &context).unwrap();
        let tree = super::super::brace::parse_row(&row).unwrap();
        let owner = tree.at(&[1]).unwrap().as_list().unwrap();
        assert_eq!(owner[0].as_atom(), Some("21"));
        assert_eq!(owner.len(), 20);
        assert_eq!(
            owner[19].as_atom(),
            Some("20000000-0000-4000-8000-000000000099")
        );
        let export_ctx = super::super::export::ExportContext {
            names: super::super::export::NameIndex::from_config_index(&context.index),
            version: "2.22".into(),
            compat: super::parts::Compat(8, 5, 4),
        };
        let xml = super::super::export::export_descriptor("Report", &row, &export_ctx).unwrap();
        assert!(xml.contains(
            "<MainAnalyticsSystemSchema>Report.Sales.Template.MainSchema</MainAnalyticsSystemSchema>"
        ));
    }

    #[test]
    fn queue_v854_round_trips_descriptor_and_children() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-objects-queue-854-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let root = root.as_path();
        fs::create_dir_all(root.join("Queues")).unwrap();
        fs::write(
            root.join("Configuration.xml"),
            r#"<MetaDataObject version="2.22"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>Test</Name><CompatibilityMode>Version8_5_4</CompatibilityMode></Properties><ChildObjects><Queue>Orders</Queue></ChildObjects></Configuration></MetaDataObject>"#,
        )
        .unwrap();
        let queue_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="2.22">
	<Queue uuid="30000000-0000-4000-8000-000000000001">
		<InternalInfo>
			<xr:GeneratedType name="QueueMessage.Orders" category="Record">
				<xr:TypeId>30000000-0000-4000-8000-000000000002</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-000000000003</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="QueueManager.Orders" category="Manager">
				<xr:TypeId>30000000-0000-4000-8000-000000000004</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-000000000005</xr:ValueId>
			</xr:GeneratedType>
		</InternalInfo>
		<Properties>
			<Name>Orders</Name>
			<Synonym/>
			<Comment/>
			<Transactioned>false</Transactioned>
			<ProcessingPortionSize>250</ProcessingPortionSize>
			<AutoProcessing>false</AutoProcessing>
		</Properties>
		<ChildObjects>
			<Dimension uuid="30000000-0000-4000-8000-000000000010">
				<Properties>
					<Name>Channel</Name>
					<Synonym/>
					<Comment/>
					<Type>
						<v8:Type>xs:string</v8:Type>
						<v8:StringQualifiers>
							<v8:Length>20</v8:Length>
							<v8:AllowedLength>Variable</v8:AllowedLength>
						</v8:StringQualifiers>
					</Type>
				</Properties>
			</Dimension>
			<Attribute uuid="30000000-0000-4000-8000-000000000011">
				<Properties>
					<Name>Payload</Name>
					<Synonym/>
					<Comment/>
					<Type>
						<v8:Type>xs:decimal</v8:Type>
						<v8:NumberQualifiers>
							<v8:Digits>10</v8:Digits>
							<v8:FractionDigits>0</v8:FractionDigits>
							<v8:AllowedSign>Any</v8:AllowedSign>
						</v8:NumberQualifiers>
					</Type>
				</Properties>
			</Attribute>
		</ChildObjects>
	</Queue>
</MetaDataObject>"#;
        let path = root.join("Queues/Orders.xml");
        fs::write(&path, queue_xml).unwrap();
        let context = DescriptorContext::new(root, "2.22").unwrap();
        let row = compile_descriptor("Queue", &path, queue_xml.as_bytes(), &context).unwrap();
        let tree = super::super::brace::parse_row(&row).unwrap();
        let owner = tree.at(&[1]).unwrap().as_list().unwrap();
        assert_eq!(owner[0].as_atom(), Some("0"));
        assert_eq!(owner.len(), 9);
        assert_eq!(owner[6].as_atom(), Some("0"));
        assert_eq!(owner[7].as_atom(), Some("250"));
        assert_eq!(owner[8].as_atom(), Some("0"));

        let names = super::super::export::object_names("Queue", &tree).unwrap();
        assert_eq!(names.full_name, "Queue.Orders");
        assert!(names.types.iter().any(|t| t.name == "QueueMessage.Orders"));
        assert!(names.types.iter().any(|t| t.name == "QueueManager.Orders"));

        let export_ctx = super::super::export::ExportContext {
            names: super::super::export::NameIndex::from_config_index(&context.index),
            version: "2.22".into(),
            compat: super::parts::Compat(8, 5, 4),
        };
        let xml = super::super::export::export_descriptor("Queue", &row, &export_ctx).unwrap();
        assert!(xml.contains("<Transactioned>false</Transactioned>"));
        assert!(xml.contains("<ProcessingPortionSize>250</ProcessingPortionSize>"));
        assert!(xml.contains("<AutoProcessing>false</AutoProcessing>"));
        assert!(xml.contains("<Name>Channel</Name>"));
        assert!(xml.contains("<Name>Payload</Name>"));
        let dim_pos = xml.find("<Dimension ").unwrap();
        let attr_pos = xml.find("<Attribute ").unwrap();
        assert!(dim_pos < attr_pos);
    }

    /// Drops the CRLF the serializer puts before nested lists and closing
    /// braces, keeping CRLF inside strings.
    fn strip_layout(row: &str) -> String {
        let mut out = String::with_capacity(row.len());
        let mut in_string = false;
        let mut chars = row.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '"' {
                in_string = !in_string;
            }
            if !in_string && ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
                continue;
            }
            out.push(ch);
        }
        out
    }
}
