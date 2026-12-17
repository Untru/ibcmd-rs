//! End-to-end regression tests for preserving uncontrolled native properties of
//! adopted metadata objects during `cf export` -> `cf bootstrap` with
//! `--source-cfe`, simultaneous explicit overrides and child edits, extension
//! membership verification, and explicit limitation warnings when `--source-cfe`
//! is unavailable.

use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::process::Command;

use ibcmd_cf::{
    archive::decode_archive_uniform,
    payload::{PayloadEncoding, encode_payload},
};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance};
use ibcmd_dump_readers::extension::adoption;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::{Brace, parse_row, serialize_row},
    compile_descriptor,
    export::{ExportContext, NameIndex, export_descriptor, object_names},
    objects::parts::Compat,
    xml::MetadataXml,
};
use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
use serde_json::Value;

use crate::common;

const HEAD: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
    "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
    "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
    "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
    "version=\"2.20\">",
);

const EXT_CFG_UUID: &str = "11111111-1111-4111-8111-111111111111";
const FOREIGN_EXT_CFG_UUID: &str = "99999999-9999-4999-8999-999999999999";
const EXT_MOD_GROUP_UUID: &str = "11111111-1111-4111-8111-111111111112";
const LANG_UUID: &str = "22222222-2222-4222-8222-222222222221";
const BASE_LANG_UUID: &str = "22222222-2222-4222-8222-222222222222";
const CAT_UUID: &str = "33333333-3333-4333-8333-333333333331";
const BASE_CAT_UUID: &str = "33333333-3333-4333-8333-333333333332";
const OWN_ATTR_UUID: &str = "33333333-3333-4333-8333-333333333341";
const ADOPTED_ATTR_UUID: &str = "33333333-3333-4333-8333-333333333342";
const BASE_ADOPTED_ATTR_UUID: &str = "33333333-3333-4333-8333-333333333343";
const NEW_ATTR_UUID: &str = "33333333-3333-4333-8333-333333333344";
const DOC_UUID: &str = "44444444-4444-4444-8444-444444444441";
const BASE_DOC_UUID: &str = "44444444-4444-4444-8444-444444444442";
const NEW_ADOPTED_CAT_UUID: &str = "55555555-5555-4555-8555-555555555551";
const BASE_NEW_ADOPTED_CAT_UUID: &str = "55555555-5555-4555-8555-555555555552";

const EXTENDED_OBJECT_PROP_GUID: &str = "9595ddd6-e72c-47ad-a156-672db811628c";
const DESCRIPTION_LENGTH_PROP_GUID: &str = "37f2fa9f-b276-11d4-9435-004095e12fc7";
const CODE_LENGTH_PROP_GUID: &str = "37f2fa9d-b276-11d4-9435-004095e12fc7";

fn deflate(bytes: &[u8]) -> Vec<u8> {
    encode_payload(
        PayloadEncoding::RawDeflate,
        bytes,
        ResourceLimits::default(),
    )
    .unwrap()
}

fn sha1_base64(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};

    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digest = Sha1::digest(bytes);
    let mut out = String::with_capacity(28);
    for chunk in digest.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let b2 = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn replace_header_tail(row: &mut Brace, target_uuid: &str, tail: &[Brace]) {
    let Some(fields) = row.as_list_mut() else {
        return;
    };
    if fields.first().and_then(Brace::as_atom) == Some("3")
        && fields
            .get(1)
            .and_then(|n| n.at(&[0]))
            .and_then(Brace::as_atom)
            == Some("1")
        && fields
            .get(1)
            .and_then(|n| n.at(&[2]))
            .and_then(Brace::as_atom)
            .is_some_and(|uuid| uuid.eq_ignore_ascii_case(target_uuid))
    {
        fields.truncate(5);
        fields.extend(tail.iter().cloned());
        return;
    }
    for field in fields {
        replace_header_tail(field, target_uuid, tail);
    }
}

fn adopted_tail(extended_uuid: &str, controlled_props: &[(&str, i64)]) -> Vec<Brace> {
    let mut tail = vec![Brace::num(1), Brace::num(controlled_props.len() as i64)];
    for &(guid, state) in controlled_props {
        tail.push(Brace::uuid(guid));
        tail.push(Brace::num(state));
    }
    tail.push(Brace::uuid(extended_uuid));
    tail.push(Brace::num(0));
    tail
}

fn generated_type_xml(name: &str, category: &str, type_id: &str, value_id: &str) -> String {
    format!(
        "<xr:GeneratedType name=\"{name}\" category=\"{category}\">\
         <xr:TypeId>{type_id}</xr:TypeId><xr:ValueId>{value_id}</xr:ValueId>\
         </xr:GeneratedType>"
    )
}

const CATALOG_SECTION: u128 = 10_000;
const DOCUMENT_SECTION: u128 = 20_000;

#[derive(Clone, Copy)]
struct SectionStorage {
    adopted: bool,
    digits: i64,
}

fn sample_section(owner: &str, id: u128, usage: &str) -> String {
    let uuid = uuid::Uuid::from_u128;
    let table = generated_type_xml(
        &format!("{owner}.Rows"),
        "TabularSection",
        &uuid(id + 1).to_string(),
        &uuid(id + 2).to_string(),
    );
    let row = generated_type_xml(
        &format!("{owner}.Rows"),
        "TabularSectionRow",
        &uuid(id + 3).to_string(),
        &uuid(id + 4).to_string(),
    );
    format!(
        "<TabularSection uuid=\"{}\"><InternalInfo>{table}{row}</InternalInfo>\
         <Properties><Name>Rows</Name><Synonym/><Comment>Section marker</Comment>\
         <FillChecking>DontCheck</FillChecking>{usage}<LineNumberLength>7</LineNumberLength>\
         </Properties><ChildObjects/></TabularSection>",
        uuid(id)
    )
}

fn set_section_storage(row: &mut Brace, id: u128, storage: SectionStorage) {
    fn replace_length(tree: &mut Brace, id: &str, digits: i64) -> bool {
        let Some(fields) = tree.as_list_mut() else {
            return false;
        };
        if fields.first().and_then(Brace::as_atom) == Some("2")
            && fields
                .get(1)
                .and_then(|record| record.at(&[0]))
                .and_then(Brace::as_atom)
                == Some("11")
            && fields
                .get(1)
                .and_then(|record| record.at(&[5, 1, 1, 2]))
                .and_then(Brace::as_atom)
                == Some(id)
        {
            let length = fields.last_mut().unwrap();
            assert_eq!(length.as_atom(), Some("7"));
            *length = Brace::num(digits);
            return true;
        }
        fields
            .iter_mut()
            .any(|field| replace_length(field, id, digits))
    }

    let section = uuid::Uuid::from_u128(id).to_string();
    assert!(replace_length(row, &section, storage.digits));
    if storage.adopted {
        let extended = uuid::Uuid::from_u128(id + 5).to_string();
        replace_header_tail(
            row,
            &section,
            &adopted_tail(&extended, &[(EXTENDED_OBJECT_PROP_GUID, 2)]),
        );
    }
}

/// Builds a valid `.cfe` archive whose adopted Catalog and Document store
/// explicit non-default uncontrolled native properties (omitted when exported
/// to 1C extension XML).
fn build_reference_cfe(scratch: &Path, cfg_uuid: &str, output_cfe: &Path) {
    build_reference_cfe_with_sections(scratch, cfg_uuid, output_cfe, None);
}

fn build_reference_cfe_with_sections(
    scratch: &Path,
    cfg_uuid: &str,
    output_cfe: &Path,
    section_storage: Option<SectionStorage>,
) {
    let src = scratch.join(format!("seed-{cfg_uuid}"));
    fs::create_dir_all(src.join("Languages")).unwrap();
    fs::create_dir_all(src.join("Catalogs")).unwrap();
    fs::create_dir_all(src.join("Documents")).unwrap();

    let external_data_source = r#"
		<xr:ContainedObject>
			<xr:ClassId>e68182ea-4237-4383-967f-90c1e3370bc7</xr:ClassId>
			<xr:ObjectId>11111111-1111-4111-8111-111111111118</xr:ObjectId>
		</xr:ContainedObject>"#;
    let default_run_mode = "c6c6cdec-9de1-431f-b17a-e442eebf86c1";
    let use_purposes = "da648ef9-2f12-418f-8e2f-8956bc10a66f";
    let block_separator = if section_storage.is_some() {
        ",\r\n"
    } else {
        ","
    };

    let cfg_xml = format!(
        r#"{HEAD}
<Configuration uuid="{cfg_uuid}">
	<InternalInfo>
		<xr:ContainedObject>
			<xr:ClassId>9cd510cd-abfc-11d4-9434-004095e12fc7</xr:ClassId>
			<xr:ObjectId>{EXT_MOD_GROUP_UUID}</xr:ObjectId>
		</xr:ContainedObject>
		<xr:ContainedObject>
			<xr:ClassId>9fcd25a0-4822-11d4-9414-008048da11f9</xr:ClassId>
			<xr:ObjectId>11111111-1111-4111-8111-111111111113</xr:ObjectId>
		</xr:ContainedObject>
		<xr:ContainedObject>
			<xr:ClassId>e3687481-0a87-462c-a166-9f34594f9bba</xr:ClassId>
			<xr:ObjectId>11111111-1111-4111-8111-111111111114</xr:ObjectId>
		</xr:ContainedObject>
		<xr:ContainedObject>
			<xr:ClassId>9de14907-ec23-4a07-96f0-85521cb6b53b</xr:ClassId>
			<xr:ObjectId>11111111-1111-4111-8111-111111111115</xr:ObjectId>
		</xr:ContainedObject>
		<xr:ContainedObject>
			<xr:ClassId>51f2d5d8-ea4d-4064-8892-82951750031e</xr:ClassId>
			<xr:ObjectId>11111111-1111-4111-8111-111111111116</xr:ObjectId>
		</xr:ContainedObject>{external_data_source}
		<xr:ContainedObject>
			<xr:ClassId>fb282519-d103-4dd3-bc12-cb271d631dfc</xr:ClassId>
			<xr:ObjectId>11111111-1111-4111-8111-111111111117</xr:ObjectId>
		</xr:ContainedObject>
	</InternalInfo>
	<Properties>
		<Name>SampleExt</Name>
		<Synonym/>
		<Comment/>
		<DefaultRunMode>ManagedApplication</DefaultRunMode>
		<UsePurposes>
			<v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value>
		</UsePurposes>
		<ScriptVariant>Russian</ScriptVariant>
		<CompatibilityMode>Version8_3_27</CompatibilityMode>
		<DefaultLanguage>Language.Russian</DefaultLanguage>
	</Properties>
	<ChildObjects>
		<Language>Russian</Language>
		<Catalog>SampleItems</Catalog>
		<Document>SampleReceipt</Document>
	</ChildObjects>
</Configuration>
</MetaDataObject>"#
    );
    let lang_xml = format!(
        r#"{HEAD}
<Language uuid="{LANG_UUID}">
	<Properties>
		<Name>Russian</Name>
		<Synonym/>
		<Comment/>
		<LanguageCode>ru</LanguageCode>
	</Properties>
</Language>
</MetaDataObject>"#
    );
    // Catalog with intentionally NON-STANDARD uncontrolled properties:
    // CodeLength=15, DescriptionLength=60, CodeType=Number, CodeAllowedLength=Fixed,
    // Hierarchical=true, LimitLevelCount=true, LevelCount=3, FoldersOnTop=false.
    // Plus an own attribute (string length 12) and an adopted attribute with
    // non-default uncontrolled Indexing=Index and FullTextSearch=DontUse.
    let catalog_xml = format!(
        r#"{HEAD}
<Catalog uuid="{CAT_UUID}">
	<InternalInfo>
		{}
		{}
		{}
		{}
		{}
	</InternalInfo>
	<Properties>
		<Name>SampleItems</Name>
		<Synonym/>
		<Comment/>
		<Hierarchical>true</Hierarchical>
		<HierarchyType>HierarchyFoldersAndItems</HierarchyType>
		<LimitLevelCount>true</LimitLevelCount>
		<LevelCount>3</LevelCount>
		<FoldersOnTop>false</FoldersOnTop>
		<UseStandardCommands>true</UseStandardCommands>
		<Owners/>
		<SubordinationUse>ToItems</SubordinationUse>
		<CodeLength>15</CodeLength>
		<DescriptionLength>60</DescriptionLength>
		<CodeType>Number</CodeType>
		<CodeAllowedLength>Fixed</CodeAllowedLength>
		<CodeSeries>WholeCatalog</CodeSeries>
		<CheckUnique>true</CheckUnique>
		<Autonumbering>true</Autonumbering>
		<DefaultPresentation>AsDescription</DefaultPresentation>
		<Characteristics/>
		<PredefinedDataUpdate>Auto</PredefinedDataUpdate>
		<EditType>InDialog</EditType>
		<QuickChoice>false</QuickChoice>
		<ChoiceMode>BothWays</ChoiceMode>
		<InputByString/>
		<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>
		<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>
		<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>
		<DefaultObjectForm/>
		<DefaultFolderForm/>
		<DefaultListForm/>
		<DefaultChoiceForm/>
		<DefaultFolderChoiceForm/>
		<AuxiliaryObjectForm/>
		<AuxiliaryFolderForm/>
		<AuxiliaryListForm/>
		<AuxiliaryChoiceForm/>
		<AuxiliaryFolderChoiceForm/>
		<IncludeHelpInContents>false</IncludeHelpInContents>
		<BasedOn/>
		<DataLockFields/>
		<DataLockControlMode>Managed</DataLockControlMode>
		<FullTextSearch>Use</FullTextSearch>
		<ObjectPresentation/>
		<ExtendedObjectPresentation/>
		<ListPresentation/>
		<ExtendedListPresentation/>
		<Explanation/>
		<CreateOnInput>Use</CreateOnInput>
		<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
		<DataHistory>DontUse</DataHistory>
		<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>
		<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>
	</Properties>
	<ChildObjects>
		<Attribute uuid="{OWN_ATTR_UUID}">
			<Properties>
				<Name>ExtOwnAttr</Name>
				<Synonym/>
				<Comment/>
				<Type>
					<v8:Type>xs:string</v8:Type>
					<v8:StringQualifiers>
						<v8:Length>12</v8:Length>
						<v8:AllowedLength>Variable</v8:AllowedLength>
					</v8:StringQualifiers>
				</Type>
				<PasswordMode>false</PasswordMode>
				<Format/>
				<EditFormat/>
				<ToolTip/>
				<MarkNegatives>false</MarkNegatives>
				<Mask/>
				<MultiLine>false</MultiLine>
				<ExtendedEdit>false</ExtendedEdit>
				<MinValue xsi:nil="true"/>
				<MaxValue xsi:nil="true"/>
				<FillFromFillingValue>false</FillFromFillingValue>
				<FillValue xsi:type="xs:string"/>
				<FillChecking>DontCheck</FillChecking>
				<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>
				<ChoiceParameterLinks/>
				<ChoiceParameters/>
				<QuickChoice>Auto</QuickChoice>
				<CreateOnInput>Auto</CreateOnInput>
				<ChoiceForm/>
				<LinkByType/>
				<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
				<Use>ForItem</Use>
				<Indexing>DontIndex</Indexing>
				<FullTextSearch>Use</FullTextSearch>
				<DataHistory>Use</DataHistory>
			</Properties>
		</Attribute>
		<Attribute uuid="{ADOPTED_ATTR_UUID}">
			<Properties>
				<Name>BaseAdoptedAttr</Name>
				<Synonym/>
				<Comment/>
				<Type>
					<v8:Type>xs:string</v8:Type>
					<v8:StringQualifiers>
						<v8:Length>30</v8:Length>
						<v8:AllowedLength>Fixed</v8:AllowedLength>
					</v8:StringQualifiers>
				</Type>
				<PasswordMode>false</PasswordMode>
				<Format/>
				<EditFormat/>
				<ToolTip/>
				<MarkNegatives>false</MarkNegatives>
				<Mask/>
				<MultiLine>false</MultiLine>
				<ExtendedEdit>false</ExtendedEdit>
				<MinValue xsi:nil="true"/>
				<MaxValue xsi:nil="true"/>
				<FillFromFillingValue>false</FillFromFillingValue>
				<FillValue xsi:type="xs:string"/>
				<FillChecking>DontCheck</FillChecking>
				<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>
				<ChoiceParameterLinks/>
				<ChoiceParameters/>
				<QuickChoice>Auto</QuickChoice>
				<CreateOnInput>Auto</CreateOnInput>
				<ChoiceForm/>
				<LinkByType/>
				<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
				<Use>ForItem</Use>
				<Indexing>Index</Indexing>
				<FullTextSearch>DontUse</FullTextSearch>
				<DataHistory>Use</DataHistory>
			</Properties>
		</Attribute>
	</ChildObjects>
</Catalog>
</MetaDataObject>"#,
        generated_type_xml(
            "CatalogObject.SampleItems",
            "Object",
            "33333333-0001-4333-8333-333333333331",
            "33333333-0001-4333-8333-333333333332",
        ),
        generated_type_xml(
            "CatalogRef.SampleItems",
            "Ref",
            "33333333-0002-4333-8333-333333333331",
            "33333333-0002-4333-8333-333333333332",
        ),
        generated_type_xml(
            "CatalogSelection.SampleItems",
            "Selection",
            "33333333-0003-4333-8333-333333333331",
            "33333333-0003-4333-8333-333333333332",
        ),
        generated_type_xml(
            "CatalogList.SampleItems",
            "List",
            "33333333-0004-4333-8333-333333333331",
            "33333333-0004-4333-8333-333333333332",
        ),
        generated_type_xml(
            "CatalogManager.SampleItems",
            "Manager",
            "33333333-0005-4333-8333-333333333331",
            "33333333-0005-4333-8333-333333333332",
        ),
    );
    // Document with intentionally NON-STANDARD uncontrolled properties:
    // NumberType=Number, NumberLength=14, NumberAllowedLength=Fixed,
    // NumberPeriodicity=Year, CheckUnique=false.
    let document_xml = format!(
        r#"{HEAD}
<Document uuid="{DOC_UUID}">
	<InternalInfo>
		{}
		{}
		{}
		{}
		{}
	</InternalInfo>
	<Properties>
		<Name>SampleReceipt</Name>
		<Synonym/>
		<Comment/>
		<UseStandardCommands>true</UseStandardCommands>
		<Numerator/>
		<NumberType>Number</NumberType>
		<NumberLength>14</NumberLength>
		<NumberAllowedLength>Fixed</NumberAllowedLength>
		<NumberPeriodicity>Year</NumberPeriodicity>
		<CheckUnique>false</CheckUnique>
		<Autonumbering>true</Autonumbering>
		<Characteristics/>
		<BasedOn/>
		<InputByString/>
		<CreateOnInput>Use</CreateOnInput>
		<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>
		<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>
		<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>
		<DefaultObjectForm/>
		<DefaultListForm/>
		<DefaultChoiceForm/>
		<AuxiliaryObjectForm/>
		<AuxiliaryListForm/>
		<AuxiliaryChoiceForm/>
		<Posting>Allow</Posting>
		<RealTimePosting>Allow</RealTimePosting>
		<RegisterRecordsDeletion>AutoDeleteOnUnpost</RegisterRecordsDeletion>
		<RegisterRecordsWritingOnPost>WriteSelected</RegisterRecordsWritingOnPost>
		<SequenceFilling>AutoFill</SequenceFilling>
		<RegisterRecords/>
		<PostInPrivilegedMode>true</PostInPrivilegedMode>
		<UnpostInPrivilegedMode>true</UnpostInPrivilegedMode>
		<IncludeHelpInContents>false</IncludeHelpInContents>
		<DataLockFields/>
		<DataLockControlMode>Managed</DataLockControlMode>
		<FullTextSearch>Use</FullTextSearch>
		<ObjectPresentation/>
		<ExtendedObjectPresentation/>
		<ListPresentation/>
		<ExtendedListPresentation/>
		<Explanation/>
		<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
		<DataHistory>DontUse</DataHistory>
		<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>
		<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>
	</Properties>
	<ChildObjects/>
</Document>
</MetaDataObject>"#,
        generated_type_xml(
            "DocumentObject.SampleReceipt",
            "Object",
            "44444444-0001-4444-8444-444444444441",
            "44444444-0001-4444-8444-444444444442",
        ),
        generated_type_xml(
            "DocumentRef.SampleReceipt",
            "Ref",
            "44444444-0002-4444-8444-444444444441",
            "44444444-0002-4444-8444-444444444442",
        ),
        generated_type_xml(
            "DocumentSelection.SampleReceipt",
            "Selection",
            "44444444-0003-4444-8444-444444444441",
            "44444444-0003-4444-8444-444444444442",
        ),
        generated_type_xml(
            "DocumentList.SampleReceipt",
            "List",
            "44444444-0004-4444-8444-444444444441",
            "44444444-0004-4444-8444-444444444442",
        ),
        generated_type_xml(
            "DocumentManager.SampleReceipt",
            "Manager",
            "44444444-0005-4444-8444-444444444441",
            "44444444-0005-4444-8444-444444444442",
        ),
    );

    let cfg_path = src.join("Configuration.xml");
    let lang_path = src.join("Languages/Russian.xml");
    let cat_path = src.join("Catalogs/SampleItems.xml");
    let doc_path = src.join("Documents/SampleReceipt.xml");
    let (catalog_xml, document_xml) = if section_storage.is_some() {
        let catalog = sample_section("Catalog.SampleItems", CATALOG_SECTION, "<Use>ForItem</Use>");
        let document = sample_section("Document.SampleReceipt", DOCUMENT_SECTION, "");
        (
            catalog_xml.replace(
                "\n\t</ChildObjects>\n</Catalog>",
                &format!("{catalog}\n\t</ChildObjects>\n</Catalog>"),
            ),
            document_xml.replace(
                "\n\t<ChildObjects/>\n</Document>",
                &format!("<ChildObjects>{document}</ChildObjects>\n</Document>"),
            ),
        )
    } else {
        (catalog_xml, document_xml)
    };
    fs::write(&cfg_path, &cfg_xml).unwrap();
    fs::write(&lang_path, &lang_xml).unwrap();
    fs::write(&cat_path, &catalog_xml).unwrap();
    fs::write(&doc_path, &document_xml).unwrap();

    let ctx = DescriptorContext::new(&src, "2.20").unwrap();

    // Compile Configuration root and apply extension fields + adopted header.
    let mut cfg_row = parse_row(
        &compile_descriptor("Configuration", &cfg_path, cfg_xml.as_bytes(), &ctx).unwrap(),
    )
    .unwrap();
    {
        let fields = cfg_row
            .as_list_mut()
            .unwrap()
            .get_mut(3)
            .unwrap()
            .as_list_mut()
            .unwrap()
            .get_mut(1)
            .unwrap()
            .as_list_mut()
            .unwrap()
            .get_mut(1)
            .unwrap()
            .as_list_mut()
            .unwrap();
        fields[42] = Brace::str("Ext_");
        fields[43] = Brace::num(80327);
        fields[44] = Brace::num(1); // Customization
        fields[49] = Brace::flag(true);
    }
    replace_header_tail(
        &mut cfg_row,
        EXT_MOD_GROUP_UUID,
        &adopted_tail(
            "00000000-0000-0000-0000-000000000000",
            &[(default_run_mode, 2), (use_purposes, 2)],
        ),
    );

    // Compile Language as Adopted (controls only ExtendedConfigurationObject).
    let mut lang_row =
        parse_row(&compile_descriptor("Language", &lang_path, lang_xml.as_bytes(), &ctx).unwrap())
            .unwrap();
    replace_header_tail(
        &mut lang_row,
        LANG_UUID,
        &adopted_tail(BASE_LANG_UUID, &[(EXTENDED_OBJECT_PROP_GUID, 2)]),
    );

    // Compile Catalog as Adopted (controls ONLY ExtendedConfigurationObject, so
    // CodeLength=15, DescriptionLength=60, CodeType=Number, CodeAllowedLength=Fixed,
    // Hierarchical=true, etc. are ALL uncontrolled!).
    let mut cat_row =
        parse_row(&compile_descriptor("Catalog", &cat_path, catalog_xml.as_bytes(), &ctx).unwrap())
            .unwrap();
    replace_header_tail(
        &mut cat_row,
        CAT_UUID,
        &adopted_tail(BASE_CAT_UUID, &[(EXTENDED_OBJECT_PROP_GUID, 2)]),
    );
    replace_header_tail(
        &mut cat_row,
        ADOPTED_ATTR_UUID,
        &adopted_tail(BASE_ADOPTED_ATTR_UUID, &[(EXTENDED_OBJECT_PROP_GUID, 2)]),
    );

    // Compile Document as Adopted (controls ONLY ExtendedConfigurationObject, so
    // NumberType=Number, NumberLength=14, NumberAllowedLength=Fixed,
    // NumberPeriodicity=Year, CheckUnique=false are ALL uncontrolled!).
    let mut doc_row = parse_row(
        &compile_descriptor("Document", &doc_path, document_xml.as_bytes(), &ctx).unwrap(),
    )
    .unwrap();
    replace_header_tail(
        &mut doc_row,
        DOC_UUID,
        &adopted_tail(BASE_DOC_UUID, &[(EXTENDED_OBJECT_PROP_GUID, 2)]),
    );
    if let Some(storage) = section_storage {
        set_section_storage(&mut cat_row, CATALOG_SECTION, storage);
        set_section_storage(&mut doc_row, DOCUMENT_SECTION, storage);
    }

    let mut packed_rows = BTreeMap::<String, Vec<u8>>::new();
    packed_rows.insert(cfg_uuid.to_owned(), deflate(&serialize_row(&cfg_row)));
    packed_rows.insert(LANG_UUID.to_owned(), deflate(&serialize_row(&lang_row)));
    packed_rows.insert(CAT_UUID.to_owned(), deflate(&serialize_row(&cat_row)));
    packed_rows.insert(DOC_UUID.to_owned(), deflate(&serialize_row(&doc_row)));

    let mut manifest_entries = String::new();
    for (name, bytes) in &packed_rows {
        manifest_entries.push_str(&format!(",\"{name}\",{}", sha1_base64(bytes)));
    }
    let configinfo = format!(
        "\u{feff}{{0,{{216,0,{{80327,0}}}}}}{block_separator}{{2,{cfg_uuid},}}{block_separator}{{{}{manifest_entries}}}",
        packed_rows.len()
    );

    let mut elements = Vec::new();
    for (name, bytes) in packed_rows {
        elements.push(Format15Element::named(&name, Some(bytes)));
    }
    elements.push(Format15Element::named(
        "configinfo",
        Some(deflate(configinfo.as_bytes())),
    ));
    let bytes = write_format15_to_vec(&Format15Document::new(5, elements)).unwrap();
    fs::write(output_cfe, bytes).unwrap();
}

fn read_cfe(cfe_path: &Path) -> ibcmd_cf::archive::CfArchive {
    let bytes = fs::read(cfe_path).unwrap();
    decode_archive_uniform(
        Cursor::new(&bytes),
        ResourceLimits::for_input_bytes(bytes.len() as u64),
        StorageProfileId::parse("storage:test-inspect").unwrap(),
        StorageProvenance::new("test inspect").unwrap(),
        PayloadEncoding::RawDeflate,
    )
    .unwrap()
}

fn native_descriptor(cfe_path: &Path, uuid: &str) -> Vec<u8> {
    read_cfe(cfe_path)
        .entry(uuid)
        .unwrap_or_else(|| panic!("missing `{uuid}` in `{}`", cfe_path.display()))
        .unpacked_payload()
        .to_vec()
}

fn decode_native_object(cfe_path: &Path, kind: &str, uuid: &str) -> (String, Vec<u8>) {
    let plain = native_descriptor(cfe_path, uuid);
    let normalized = ibcmd_dump::mssql_dump::extension::normalize_adopted_descriptor_text(
        std::str::from_utf8(&plain).unwrap(),
    )
    .unwrap();
    let mut name_index = NameIndex::default();
    let tree = parse_row(normalized.as_bytes()).unwrap();
    if let Ok(names) = object_names(kind, &tree) {
        name_index.add(&names);
    }
    name_index.set_raw_unresolved_refs(true);
    let export_ctx = ExportContext {
        names: name_index,
        version: "2.20".to_owned(),
        compat: Compat(8, 3, 27),
    };
    let xml = export_descriptor(kind, normalized.as_bytes(), &export_ctx).unwrap();
    (xml, plain)
}

fn run_ibcmd(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .env("PATH", "")
        .output()
        .unwrap()
}

fn prop_text(xml: &str, path: &[&str]) -> Option<String> {
    let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
    let obj = doc.object().unwrap();
    obj.path(path).map(|e| e.text.trim().to_owned())
}

fn export_indexed_cfe(input: &Path, output: &Path) -> std::process::Output {
    run_ibcmd(&[
        "cf",
        "export",
        input.to_str().unwrap(),
        output.to_str().unwrap(),
        "--platform",
        "8.3.27.2214",
        "--index",
    ])
}

fn write_compact_cfe(original: &Path, cfg: &str, input: &Path, change: Option<(&str, &[u8])>) {
    let archive = read_cfe(original);
    let text =
        std::str::from_utf8(archive.entry("configinfo").unwrap().unpacked_payload()).unwrap();
    let mut compact = text.replacen(&format!("{{2,{cfg},}}"), &format!("{{2,{cfg}}}"), 1);
    assert_ne!(compact, text);
    let mut elements = Vec::new();
    for entry in archive.image().entries() {
        let key = entry.logical_key().as_str();
        if key == "configinfo" {
            continue;
        }
        let packed = match change {
            Some((target, bytes)) if target == key => {
                let packed = deflate(bytes);
                let old = sha1_base64(entry.packed_payload());
                assert!(compact.contains(&old));
                compact = compact.replacen(&old, &sha1_base64(&packed), 1);
                packed
            }
            _ => entry.packed_payload().to_vec(),
        };
        elements.push(Format15Element::named(key, Some(packed)));
    }
    elements.push(Format15Element::named(
        "configinfo",
        Some(deflate(compact.as_bytes())),
    ));
    fs::write(
        input,
        write_format15_to_vec(&Format15Document::new(
            archive.metadata().storage_version(),
            elements,
        ))
        .unwrap(),
    )
    .unwrap();
}

fn export_strict_pair(original: &Path, input: &Path, dir: &Path, platform: &str) {
    for (archive, output) in [(original, "control"), (input, "result")] {
        let export = run_ibcmd(&[
            "cf",
            "export",
            archive.to_str().unwrap(),
            dir.join(output).to_str().unwrap(),
            "--platform",
            platform,
            "--fail-on-opaque",
        ]);
        assert!(
            export.status.success(),
            "{output}: {}",
            String::from_utf8_lossy(&export.stderr)
        );
    }
}

// #1129: only the base identity is checked. Even when the main service
// uses AutoUse, neither session property belongs in the extension XML.
#[test]
fn adopted_web_service_bootstraps_without_controlling_session_settings() {
    for platform in ["8.3.27.2342", "8.5.1.1150"] {
        let coverage = Path::new("tests/fixtures/1c-fixtures/coverage").join(platform);
        let base = coverage.join("webservices/native");
        let template = coverage.join("extensions/basic/native/CovTemplate");
        let dir = common::temp_dir("cfe-adopted-web-service");
        let source = dir.join("source");
        let role = "Roles/ОсновнаяРоль.xml";
        let service = "WebServices/CovTemplate.xml";
        fs::create_dir_all(source.join("Roles")).unwrap();
        fs::create_dir_all(source.join("WebServices")).unwrap();
        fs::copy(template.join(role), source.join(role)).unwrap();
        let config = fs::read_to_string(template.join("Configuration.xml"))
            .unwrap()
            .replace(">AddOn<", ">Patch<")
            .replace("<Version/>", "<Version>1.0.0.1</Version>")
            .replace(
                "</Role>",
                "</Role>\r\n\t\t\t<WebService>CovTemplate</WebService>",
            );
        fs::write(source.join("Configuration.xml"), config).unwrap();
        let main = fs::read_to_string(base.join(service)).unwrap();
        assert!(main.contains("<ReuseSessions>AutoUse</ReuseSessions>"));
        let (head, rest) = main.split_once("\t<WebService uuid=\"").unwrap();
        let (main_id, _) = rest.split_once('"').unwrap();
        let uuid = "41111111-1111-4111-8111-111111111111";
        let xml = format!(
            "{head}\t<WebService uuid=\"{uuid}\">\r\n\
             \t\t<InternalInfo/>\r\n\
             \t\t<Properties>\r\n\
             \t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n\
             \t\t\t<Name>CovTemplate</Name>\r\n\
             \t\t\t<Comment/>\r\n\
             \t\t\t<ExtendedConfigurationObject>{main_id}</ExtendedConfigurationObject>\r\n\
             \t\t</Properties>\r\n\
             \t\t<ChildObjects/>\r\n\
             \t</WebService>\r\n\
             </MetaDataObject>"
        );
        fs::write(source.join(service), xml).unwrap();
        for with_base in [true, false] {
            let cfe = dir.join(format!("service-{with_base}.cfe"));
            let out = dir.join(format!("out-{with_base}"));
            let run = |original: &[&str]| {
                let mut args = original.to_vec();
                args.extend(["--platform", platform]);
                if with_base {
                    args.extend(["--base-source", base.to_str().unwrap()]);
                }
                let result = run_ibcmd(&args);
                assert!(
                    result.status.success(),
                    "{args:?}: {} {}",
                    String::from_utf8_lossy(&result.stdout),
                    String::from_utf8_lossy(&result.stderr)
                );
                result.stdout
            };
            let cfe = cfe.to_str().unwrap();
            let report = run(&["cf", "bootstrap", source.to_str().unwrap(), cfe]);
            let report: Value = serde_json::from_slice(&report).unwrap();
            assert!(
                report["warnings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|warning| {
                        warning["code"] == "adopted_properties_synthesized"
                            && warning["element"] == service
                            && warning["message"].as_str().is_some_and(|text| {
                                text.contains("ReuseSessions") && text.contains("SessionMaxAge")
                            })
                    })
            );
            assert!(run_ibcmd(&["cf", "verify", cfe]).status.success());
            let row = native_descriptor(Path::new(cfe), uuid);
            let header = adoption::header_of(std::str::from_utf8(&row).unwrap(), uuid).unwrap();
            let binding = adoption::parse(header).unwrap();
            assert!(binding.adopted);
            assert_eq!(binding.extended_object, main_id);
            assert_eq!(binding.properties, [(EXTENDED_OBJECT_PROP_GUID.into(), 2)]);
            run(&[
                "cf",
                "export",
                cfe,
                out.to_str().unwrap(),
                "--fail-on-opaque",
            ]);
            let mut exported = common::files(&out);
            exported.remove("ConfigDumpInfo.xml");
            assert_eq!(exported, common::files(&source), "{platform}");
        }
    }
}

#[test]
fn standalone_cfe_with_two_field_identity_exports_the_same_objects() {
    let dir = common::temp_dir("cfe-compact-configinfo");
    let original = dir.join("original.cfe");
    build_reference_cfe(&dir, EXT_CFG_UUID, &original);
    let input = dir.join("compact.cfe");
    write_compact_cfe(&original, EXT_CFG_UUID, &input, None);
    export_strict_pair(&original, &input, &dir, "8.3.27.2342");
    let expected = dir.join("control");
    for path in [
        "Configuration.xml",
        "Catalogs/SampleItems.xml",
        "Documents/SampleReceipt.xml",
    ] {
        assert!(expected.join(path).is_file(), "{path}");
    }
    common::assert_tree_eq(&expected, &dir.join("result"));
}

#[test]
fn compact_adopted_module_keeps_its_stream_and_inherits_uncontrolled_properties() {
    const CFG: &str = "00000000-0000-0000-0000-000000000014";
    const MODULE: &str = "e0000000-0000-4000-8000-000000000001";
    let original = common::fixture("adopted/module_all/input.cfe");
    let dir = common::Scratch::new("cfe-marker-two-module");
    let input = dir.join("module.cfe");
    let row = String::from_utf8(native_descriptor(&original, MODULE)).unwrap();
    let revised = row
        .replacen("{3,", "{2,", 1)
        .replacen(",1,9,07ddee68-", ",1,8,07ddee68-", 1)
        .replacen(
            "7792446d12b8,2,9595ddd6-e72c-47ad-a156-672db811628c,2,",
            "7792446d12b8,0,",
            1,
        )
        .replacen(
            "b0000000-0000-4000-8000-000000000001,0}",
            "b0000000-0000-4000-8000-000000000001}",
            1,
        );
    write_compact_cfe(&original, CFG, &input, Some((MODULE, revised.as_bytes())));
    for platform in ["8.3.27.2214", "8.5.1.1150"] {
        let root = dir.join(platform);
        fs::create_dir(&root).unwrap();
        export_strict_pair(&original, &input, &root, platform);
        let mut expected = common::files(&root.join("control"));
        let declaration = "CommonModules/ОбщийМодуль.xml";
        let text = std::str::from_utf8(&expected[declaration]).unwrap();
        assert!(text.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(
            text.contains("<ReturnValuesReuse>") && text.contains("<ExtendedConfigurationObject>")
        );
        assert!(!expected["CommonModules/ОбщийМодуль/Ext/Module.bsl"].is_empty());
        let inherited: String = text
            .split_inclusive('\n')
            .filter(|line| {
                !line.contains("<ReturnValuesReuse>")
                    && !line.contains("<ExtendedConfigurationObject>")
            })
            .collect();
        expected.insert(declaration.to_owned(), inherited.into_bytes());
        let result = common::files(&root.join("result"));
        assert!(expected.keys().eq(result.keys()));
        for (path, bytes) in expected {
            assert!(result[&path] == bytes, "{platform}: {path}");
        }
    }
}

fn bootstrap_with_reference(
    xml: &Path,
    original: &Path,
    output: &Path,
    platform: &str,
) -> std::process::Output {
    run_ibcmd(&[
        "cf",
        "bootstrap",
        xml.to_str().unwrap(),
        output.to_str().unwrap(),
        "--source-cfe",
        original.to_str().unwrap(),
        "--platform",
        platform,
    ])
}

#[test]
fn source_cfe_catalog_uses_its_own_record_format_before_target_compilation() {
    let dir = common::temp_dir("cfe-source-catalog-format");
    let original = dir.join("original.cfe");
    build_reference_cfe(&dir, EXT_CFG_UUID, &original);
    // Reuse the synthetic ordinary configuration with the base identities
    // referenced by the adopted descriptors in the extension.
    let base = dir.join(format!("seed-{EXT_CFG_UUID}"));
    for file in [
        "Configuration.xml",
        "Catalogs/SampleItems.xml",
        "Languages/Russian.xml",
        "Documents/SampleReceipt.xml",
    ] {
        let path = base.join(file);
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace(EXT_CFG_UUID, FOREIGN_EXT_CFG_UUID)
            .replace(LANG_UUID, BASE_LANG_UUID)
            .replace(CAT_UUID, BASE_CAT_UUID)
            .replace(ADOPTED_ATTR_UUID, BASE_ADOPTED_ATTR_UUID)
            .replace(DOC_UUID, BASE_DOC_UUID);
        fs::write(path, text).unwrap();
    }
    let xml = dir.join("xml");
    let export = |input: &Path, output: &Path| {
        let result = run_ibcmd(&[
            "cf",
            "export",
            "--platform",
            "8.3.27",
            input.to_str().unwrap(),
            output.to_str().unwrap(),
        ]);
        assert!(result.status.success(), "{result:?}");
    };
    export(&original, &xml);
    let config = xml.join("Configuration.xml");
    let root = fs::read_to_string(&config).unwrap();
    let build = |reference: &Path, output: &Path, mode: &str| {
        fs::write(&config, root.replace("Version8_3_27", mode)).unwrap();
        run_ibcmd(&[
            "cf",
            "bootstrap",
            "--platform",
            "8.3.27",
            "--base-source",
            base.to_str().unwrap(),
            "--source-cfe",
            reference.to_str().unwrap(),
            xml.to_str().unwrap(),
            output.to_str().unwrap(),
        ])
    };
    let older = dir.join("older.cfe");
    let result = build(&original, &older, "Version8_3_24");
    assert!(result.status.success(), "{result:?}");
    let returned = dir.join("returned.cfe");
    let result = build(&older, &returned, "Version8_3_27");
    assert!(result.status.success(), "{result:?}");
    let (catalog, _) = decode_native_object(&returned, "Catalog", CAT_UUID);
    assert_eq!(
        prop_text(&catalog, &["Properties", "CodeLength"]).as_deref(),
        Some("15")
    );
    for (archive, mode) in [(&older, "Version8_3_24"), (&returned, "Version8_3_27")] {
        let out = dir.join(mode);
        export(archive, &out);
        let configuration = fs::read_to_string(out.join("Configuration.xml")).unwrap();
        assert_eq!(
            prop_text(
                &configuration,
                &["Properties", "ConfigurationExtensionCompatibilityMode"]
            )
            .as_deref(),
            Some(mode)
        );
        let file = "Catalogs/SampleItems.xml";
        assert_eq!(
            fs::read(out.join(file)).unwrap(),
            fs::read(xml.join(file)).unwrap()
        );
    }
    // Combine a real writer-produced older row and a newer manifest.
    // Recompute the digest, leaving the descriptor and its version untouched.
    let mixed = dir.join("mixed.cfe");
    let row = native_descriptor(&older, CAT_UUID);
    write_compact_cfe(&original, EXT_CFG_UUID, &mixed, Some((CAT_UUID, &row)));
    for (reference, mode, reason) in [
        (
            &mixed,
            "Version8_3_24",
            "record version 56, the compatibility mode stores 57",
        ),
        (
            &original,
            "Version8_3_17",
            "unsupported storage format 80317",
        ),
    ] {
        let output = dir.join("refused.cfe");
        let result = build(reference, &output, mode);
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(reason),
            "{result:?}"
        );
        assert!(!output.exists());
    }
}

#[test]
fn source_cfe_preserves_implicit_module_mapping() {
    const CFG: &str = "00000000-0000-0000-0000-000000000014";
    const MODULE: &str = "e0000000-0000-4000-8000-000000000001";
    const BASE: &str = "b0000000-0000-4000-8000-000000000001";
    let original = common::fixture("adopted/module_all/input.cfe");
    let dir = common::Scratch::new("cfe-unprinted-base");
    let input = dir.join("module.cfe");
    let row = String::from_utf8(native_descriptor(&original, MODULE)).unwrap();
    let hidden = row
        .replacen(",1,9,07ddee68-", ",1,8,07ddee68-", 1)
        .replacen("9595ddd6-e72c-47ad-a156-672db811628c,2,", "", 1);
    let short = hidden.replacen("{3,", "{2,", 1).replacen(
        "b0000000-0000-4000-8000-000000000001,0}",
        "b0000000-0000-4000-8000-000000000001}",
        1,
    );
    for (spelling, descriptor) in [("current", hidden), ("compact", short)] {
        write_compact_cfe(
            &original,
            CFG,
            &input,
            Some((MODULE, descriptor.as_bytes())),
        );
        for platform in ["8.3.27.2214", "8.5.1.1150"] {
            let root = dir.join(format!("{platform}-{spelling}"));
            fs::create_dir(&root).unwrap();
            let export = root.join("result");
            let rebuilt = root.join("rebuilt.cfe");
            export_strict_pair(&original, &input, &root, platform);
            let declaration = export.join("CommonModules/ОбщийМодуль.xml");
            assert!(
                !fs::read_to_string(declaration)
                    .unwrap()
                    .contains("ExtendedConfigurationObject")
            );
            let build = bootstrap_with_reference(&export, &input, &rebuilt, platform);
            assert!(
                build.status.success(),
                "{} {}",
                String::from_utf8_lossy(&build.stdout),
                String::from_utf8_lossy(&build.stderr)
            );
            let text = String::from_utf8(native_descriptor(&rebuilt, MODULE)).unwrap();
            let header = adoption::parse(adoption::header_of(&text, MODULE).unwrap()).unwrap();
            assert_eq!(header.extended_object, BASE);
            assert_eq!(header.state(EXTENDED_OBJECT_PROP_GUID), None);
            let repeated = root.join("repeated");
            let reexport = run_ibcmd(&[
                "cf",
                "export",
                rebuilt.to_str().unwrap(),
                repeated.to_str().unwrap(),
                "--platform",
                platform,
                "--fail-on-opaque",
            ]);
            assert!(
                reexport.status.success(),
                "{}",
                String::from_utf8_lossy(&reexport.stderr)
            );
            common::assert_tree_eq(&export, &repeated);
        }
    }
}

#[test]
fn source_cfe_preserves_implicit_child_mapping_and_refuses_conflicts() {
    let dir = common::Scratch::new("cfe-unprinted-child");
    let original = dir.join("original.cfe");
    build_reference_cfe(&dir, EXT_CFG_UUID, &original);
    let mut catalog = parse_row(&native_descriptor(&original, CAT_UUID)).unwrap();
    replace_header_tail(
        &mut catalog,
        ADOPTED_ATTR_UUID,
        &adopted_tail(BASE_ADOPTED_ATTR_UUID, &[]),
    );
    let input = dir.join("implicit.cfe");
    write_compact_cfe(
        &original,
        EXT_CFG_UUID,
        &input,
        Some((CAT_UUID, &serialize_row(&catalog))),
    );
    let platform = "8.3.27.2214";
    export_strict_pair(&original, &input, &dir, platform);
    let xml = dir.join("result");
    let rebuilt = dir.join("rebuilt.cfe");
    let build = bootstrap_with_reference(&xml, &input, &rebuilt, platform);
    assert!(
        build.status.success(),
        "{} {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let text = String::from_utf8(native_descriptor(&rebuilt, CAT_UUID)).unwrap();
    let child = adoption::parse(adoption::header_of(&text, ADOPTED_ATTR_UUID).unwrap()).unwrap();
    assert_eq!(child.extended_object, BASE_ADOPTED_ATTR_UUID);
    assert_eq!(child.state(EXTENDED_OBJECT_PROP_GUID), None);
    let parent = adoption::parse(adoption::header_of(&text, CAT_UUID).unwrap()).unwrap();
    assert_eq!(parent.extended_object, BASE_CAT_UUID);
    assert_eq!(parent.state(EXTENDED_OBJECT_PROP_GUID), Some(2));

    // A removed explicit check is not a hidden binding from the reference.
    let cleared = dir.join("cleared.cfe");
    let clear = bootstrap_with_reference(&xml, &original, &cleared, platform);
    assert!(
        clear.status.success(),
        "{}",
        String::from_utf8_lossy(&clear.stderr)
    );
    let text = String::from_utf8(native_descriptor(&cleared, CAT_UUID)).unwrap();
    let child = adoption::parse(adoption::header_of(&text, ADOPTED_ATTR_UUID).unwrap()).unwrap();
    assert_eq!(child.extended_object, adoption::NIL_UUID);
    assert_eq!(child.state(EXTENDED_OBJECT_PROP_GUID), None);

    let path = xml.join("Catalogs/SampleItems.xml");
    let body = fs::read_to_string(&path).unwrap();
    let start = body.find(ADOPTED_ATTR_UUID).unwrap();
    let offset = start + body[start..].find("</Properties>").unwrap();
    let mut conflict = body;
    conflict.insert_str(
        offset,
        &format!("<ExtendedConfigurationObject>{BASE_DOC_UUID}</ExtendedConfigurationObject>"),
    );
    fs::write(path, conflict).unwrap();
    let rejected = dir.join("rejected.cfe");
    let error = bootstrap_with_reference(&xml, &input, &rejected, platform);
    assert!(!error.status.success());
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&error.stdout),
        String::from_utf8_lossy(&error.stderr)
    );
    assert!(message.contains("different base identity"), "{message}");
    assert!(!rejected.exists());
}

#[test]
fn borrowed_tabular_sections_with_inherited_precision_survive_unchanged_cfe_load() {
    let dir = common::temp_dir("cfe-adopted-tabular-inherited");
    let original = dir.join("original.cfe");
    let xml = dir.join("xml");
    let loaded = dir.join("loaded.cfe");
    let repeated = dir.join("repeated");
    build_reference_cfe_with_sections(
        &dir,
        EXT_CFG_UUID,
        &original,
        Some(SectionStorage {
            adopted: true,
            digits: 0,
        }),
    );
    let first = export_indexed_cfe(&original, &xml);
    let first_error = String::from_utf8_lossy(&first.stderr);
    let rejected_length: Vec<_> = first_error
        .lines()
        .filter(|line| line.contains("invalid tabular line-number length"))
        .collect();
    assert!(rejected_length.is_empty(), "{rejected_length:?}");
    assert!(first.status.success(), "{first_error}");
    for (path, parent, table) in [
        ("Catalogs/SampleItems.xml", BASE_CAT_UUID, CATALOG_SECTION),
        (
            "Documents/SampleReceipt.xml",
            BASE_DOC_UUID,
            DOCUMENT_SECTION,
        ),
    ] {
        let source = fs::read_to_string(xml.join(path)).unwrap();
        assert_eq!(
            prop_text(&source, &["Properties", "ObjectBelonging"]).as_deref(),
            Some("Adopted")
        );
        assert_eq!(
            prop_text(&source, &["Properties", "ExtendedConfigurationObject"]).as_deref(),
            Some(parent)
        );
        let expected_base_section = uuid::Uuid::from_u128(table + 5).to_string();
        let section_property = |name| {
            prop_text(
                &source,
                &["ChildObjects", "TabularSection", "Properties", name],
            )
        };
        assert_eq!(section_property("Name").as_deref(), Some("Rows"));
        assert_eq!(
            section_property("Comment").as_deref(),
            Some("Section marker")
        );
        assert_eq!(
            section_property("ObjectBelonging").as_deref(),
            Some("Adopted")
        );
        assert_eq!(
            section_property("ExtendedConfigurationObject").as_deref(),
            Some(expected_base_section.as_str())
        );
        assert_eq!(section_property("LineNumberLength"), None);
    }
    // A comment change on the root gives cf load an edit to apply while the
    // two tested descriptors must be retained exactly as they were.
    let configuration = xml.join("Configuration.xml");
    let root = fs::read_to_string(&configuration).unwrap();
    let edited_root = root.replacen("<Comment/>", "<Comment>Round trip</Comment>", 1);
    assert_ne!(root, edited_root);
    fs::write(configuration, edited_root).unwrap();
    let load = run_ibcmd(&[
        "cf",
        "load",
        xml.to_str().unwrap(),
        loaded.to_str().unwrap(),
        "--base",
        original.to_str().unwrap(),
        "--platform",
        "8.3.27.2214",
    ]);
    assert!(
        load.status.success(),
        "{}",
        String::from_utf8_lossy(&load.stderr)
    );
    for uuid in [CAT_UUID, DOC_UUID] {
        assert_eq!(
            native_descriptor(&original, uuid),
            native_descriptor(&loaded, uuid)
        );
    }
    let again = export_indexed_cfe(&loaded, &repeated);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    for path in ["Catalogs/SampleItems.xml", "Documents/SampleReceipt.xml"] {
        assert_eq!(
            fs::read(xml.join(path)).unwrap(),
            fs::read(repeated.join(path)).unwrap()
        );
    }
}

#[test]
fn invalid_tabular_section_precision_is_reported_in_cfe_export() {
    let dir = common::temp_dir("cfe-invalid-tabular-precision");
    for storage in [
        SectionStorage {
            adopted: false,
            digits: 0,
        },
        SectionStorage {
            adopted: true,
            digits: 4,
        },
    ] {
        let case = dir.join(storage.digits.to_string());
        let input = case.join("original.cfe");
        let output = case.join("xml");
        build_reference_cfe_with_sections(&case, EXT_CFG_UUID, &input, Some(storage));
        let export = export_indexed_cfe(&input, &output);
        let stderr = String::from_utf8_lossy(&export.stderr);
        for (uuid, path) in [
            (CAT_UUID, "Catalogs/SampleItems.xml"),
            (DOC_UUID, "Documents/SampleReceipt.xml"),
        ] {
            assert!(
                stderr.contains(&format!(
                    "model export: {uuid}: invalid tabular line-number length"
                )),
                "{stderr}"
            );
            assert!(!output.join(path).exists());
        }
    }
}

#[test]
fn cf_export_then_bootstrap_with_source_cfe_preserves_non_default_adopted_properties_overrides_and_child_edits()
 {
    let dir = common::temp_dir("cfe-adopted-preserve");
    let orig_cfe = dir.join("original.cfe");
    let exported_dir = dir.join("exported");
    let without_ref_cfe = dir.join("without-ref.cfe");
    let rebuilt_cfe = dir.join("rebuilt.cfe");

    build_reference_cfe(&dir, EXT_CFG_UUID, &orig_cfe);

    // 1. Export original.cfe via `cf export`.
    let exp = run_ibcmd(&[
        "cf",
        "export",
        orig_cfe.to_str().unwrap(),
        exported_dir.to_str().unwrap(),
        "--source-version",
        "2.20",
    ]);
    assert!(
        exp.status.success(),
        "cf export failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&exp.stdout),
        String::from_utf8_lossy(&exp.stderr)
    );

    // Confirm exported XML omits uncontrolled properties by 1C format design.
    let exported_cat_xml =
        fs::read_to_string(exported_dir.join("Catalogs/SampleItems.xml")).unwrap();
    let exported_doc_xml =
        fs::read_to_string(exported_dir.join("Documents/SampleReceipt.xml")).unwrap();
    for omitted in [
        "<CodeLength>",
        "<DescriptionLength>",
        "<CodeType>",
        "<CodeAllowedLength>",
        "<Hierarchical>",
    ] {
        assert!(
            !exported_cat_xml.contains(omitted),
            "exported Catalog XML should omit uncontrolled `{omitted}`:\n{exported_cat_xml}"
        );
    }
    for omitted in [
        "<NumberType>",
        "<NumberLength>",
        "<NumberAllowedLength>",
        "<CheckUnique>",
    ] {
        assert!(
            !exported_doc_xml.contains(omitted),
            "exported Document XML should omit uncontrolled `{omitted}`:\n{exported_doc_xml}"
        );
    }

    // 2. Rebuild WITHOUT --source-cfe -> must explicitly report the limitation in warnings.
    let no_ref = run_ibcmd(&[
        "cf",
        "bootstrap",
        exported_dir.to_str().unwrap(),
        without_ref_cfe.to_str().unwrap(),
        "--source-version",
        "2.20",
    ]);
    assert!(
        no_ref.status.success(),
        "cf bootstrap without --source-cfe failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&no_ref.stdout),
        String::from_utf8_lossy(&no_ref.stderr)
    );
    let no_ref_report: Value = serde_json::from_slice(&no_ref.stdout).unwrap();
    let warnings = no_ref_report["warnings"]
        .as_array()
        .expect("bootstrap without --source-cfe must report limitation warnings");
    for expected_path in ["Catalogs/SampleItems.xml", "Documents/SampleReceipt.xml"] {
        let warning = warnings
            .iter()
            .find(|w| {
                w["code"] == "adopted_properties_synthesized" && w["element"] == expected_path
            })
            .unwrap_or_else(|| {
                panic!("missing synthesized-properties warning for {expected_path}: {warnings:?}")
            });
        let msg = warning["message"].as_str().unwrap();
        assert!(
            msg.contains("--source-cfe"),
            "warning must guide the user to --source-cfe: {msg}"
        );
    }
    // Verify synthetic fallback occurred when source CFE was unavailable.
    let (no_ref_cat_xml, _) = decode_native_object(&without_ref_cfe, "Catalog", CAT_UUID);
    assert_eq!(
        prop_text(&no_ref_cat_xml, &["Properties", "CodeLength"]).as_deref(),
        Some("9")
    );
    assert_eq!(
        prop_text(&no_ref_cat_xml, &["Properties", "CodeType"]).as_deref(),
        Some("String")
    );

    // 3. Edit exported Catalog XML:
    //    - add explicit override `<DescriptionLength>80</DescriptionLength>`
    //    - modify own attribute ExtOwnAttr length from 12 -> 42
    //    - add a brand-new own attribute ExtAddedAttr (Number 10.2)
    //    while leaving uncontrolled properties omitted and adopted attribute BaseAdoptedAttr untouched.
    let edited_cat_xml = exported_cat_xml
        .replace(
            &format!("<ExtendedConfigurationObject>{BASE_CAT_UUID}</ExtendedConfigurationObject>"),
            &format!(
                "<ExtendedConfigurationObject>{BASE_CAT_UUID}</ExtendedConfigurationObject>\r\n\t\t\t<DescriptionLength>80</DescriptionLength>"
            ),
        )
        .replace("<v8:Length>12</v8:Length>", "<v8:Length>42</v8:Length>")
        .replace(
            "\t\t</ChildObjects>",
            &format!(
                "\t\t\t<Attribute uuid=\"{NEW_ATTR_UUID}\">\r\n\
                 \t\t\t\t<Properties>\r\n\
                 \t\t\t\t\t<Name>ExtAddedAttr</Name>\r\n\
                 \t\t\t\t\t<Synonym/>\r\n\
                 \t\t\t\t\t<Comment/>\r\n\
                 \t\t\t\t\t<Type>\r\n\
                 \t\t\t\t\t\t<v8:Type>xs:decimal</v8:Type>\r\n\
                 \t\t\t\t\t\t<v8:NumberQualifiers>\r\n\
                 \t\t\t\t\t\t\t<v8:Digits>10</v8:Digits>\r\n\
                 \t\t\t\t\t\t\t<v8:FractionDigits>2</v8:FractionDigits>\r\n\
                 \t\t\t\t\t\t\t<v8:AllowedSign>Any</v8:AllowedSign>\r\n\
                 \t\t\t\t\t\t</v8:NumberQualifiers>\r\n\
                 \t\t\t\t\t</Type>\r\n\
                 \t\t\t\t\t<PasswordMode>false</PasswordMode>\r\n\
                 \t\t\t\t\t<Format/>\r\n\
                 \t\t\t\t\t<EditFormat/>\r\n\
                 \t\t\t\t\t<ToolTip/>\r\n\
                 \t\t\t\t\t<MarkNegatives>false</MarkNegatives>\r\n\
                 \t\t\t\t\t<Mask/>\r\n\
                 \t\t\t\t\t<MultiLine>false</MultiLine>\r\n\
                 \t\t\t\t\t<ExtendedEdit>false</ExtendedEdit>\r\n\
                 \t\t\t\t\t<MinValue xsi:nil=\"true\"/>\r\n\
                 \t\t\t\t\t<MaxValue xsi:nil=\"true\"/>\r\n\
                 \t\t\t\t\t<FillFromFillingValue>false</FillFromFillingValue>\r\n\
                 \t\t\t\t\t<FillValue xsi:nil=\"true\"/>\r\n\
                 \t\t\t\t\t<FillChecking>DontCheck</FillChecking>\r\n\
                 \t\t\t\t\t<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\r\n\
                 \t\t\t\t\t<ChoiceParameterLinks/>\r\n\
                 \t\t\t\t\t<ChoiceParameters/>\r\n\
                 \t\t\t\t\t<QuickChoice>Auto</QuickChoice>\r\n\
                 \t\t\t\t\t<CreateOnInput>Auto</CreateOnInput>\r\n\
                 \t\t\t\t\t<ChoiceForm/>\r\n\
                 \t\t\t\t\t<LinkByType/>\r\n\
                 \t\t\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
                 \t\t\t\t\t<Use>ForItem</Use>\r\n\
                 \t\t\t\t\t<Indexing>DontIndex</Indexing>\r\n\
                 \t\t\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
                 \t\t\t\t\t<DataHistory>Use</DataHistory>\r\n\
                 \t\t\t\t</Properties>\r\n\
                 \t\t\t</Attribute>\r\n\
                 \t\t</ChildObjects>"
            ),
        );
    assert_ne!(edited_cat_xml, exported_cat_xml);
    fs::write(
        exported_dir.join("Catalogs/SampleItems.xml"),
        &edited_cat_xml,
    )
    .unwrap();

    // 4. Rebuild WITH --source-cfe original.cfe.
    let rebuilt = run_ibcmd(&[
        "cf",
        "bootstrap",
        exported_dir.to_str().unwrap(),
        rebuilt_cfe.to_str().unwrap(),
        "--source-cfe",
        orig_cfe.to_str().unwrap(),
        "--source-version",
        "2.20",
    ]);
    assert!(
        rebuilt.status.success(),
        "cf bootstrap with --source-cfe failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&rebuilt.stdout),
        String::from_utf8_lossy(&rebuilt.stderr)
    );
    let rebuilt_report: Value = serde_json::from_slice(&rebuilt.stdout).unwrap();
    assert_eq!(rebuilt_report["ok"], true);
    assert!(
        rebuilt_report.get("warnings").is_none(),
        "no synthesized-property warnings should be emitted when --source-cfe supplies all adopted objects: {rebuilt_report}"
    );

    // 5. Inspect native Catalog row in rebuilt.cfe:
    //    - original non-default uncontrolled properties preserved
    //    - explicit override applied AND marked controlled
    //    - child attribute edit + addition preserved
    //    - adopted child attribute uncontrolled properties preserved
    let (rebuilt_cat_xml, rebuilt_cat_plain) =
        decode_native_object(&rebuilt_cfe, "Catalog", CAT_UUID);
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "CodeLength"]).as_deref(),
        Some("15")
    );
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "CodeType"]).as_deref(),
        Some("Number")
    );
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "CodeAllowedLength"]).as_deref(),
        Some("Fixed")
    );
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "Hierarchical"]).as_deref(),
        Some("true")
    );
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "LimitLevelCount"]).as_deref(),
        Some("true")
    );
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "LevelCount"]).as_deref(),
        Some("3")
    );
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "FoldersOnTop"]).as_deref(),
        Some("false")
    );
    // Explicit override won:
    assert_eq!(
        prop_text(&rebuilt_cat_xml, &["Properties", "DescriptionLength"]).as_deref(),
        Some("80")
    );
    // Adoption header marks DescriptionLength controlled, and keeps CodeLength uncontrolled:
    let plain_text = std::str::from_utf8(&rebuilt_cat_plain).unwrap();
    let header = adoption::header_of(plain_text, CAT_UUID).unwrap();
    let parsed_adoption = adoption::parse(header).unwrap();
    assert!(parsed_adoption.adopted);
    assert_eq!(parsed_adoption.state(DESCRIPTION_LENGTH_PROP_GUID), Some(2));
    assert_eq!(parsed_adoption.state(CODE_LENGTH_PROP_GUID), None);

    // Child objects: edited own attr, added own attr, and adopted attr with preserved Indexing/FullTextSearch:
    let parsed_cat = MetadataXml::parse(rebuilt_cat_xml.as_bytes()).unwrap();
    let child_objects = parsed_cat.object().unwrap().child("ChildObjects").unwrap();
    let own_attr = child_objects
        .children
        .iter()
        .find(|c| {
            c.attr("uuid")
                .is_some_and(|u| u.eq_ignore_ascii_case(OWN_ATTR_UUID))
        })
        .expect("edited own attribute must exist");
    assert_eq!(
        own_attr
            .path(&["Properties", "Type", "StringQualifiers", "Length"])
            .map(|e| e.text.as_str()),
        Some("42")
    );
    let added_attr = child_objects
        .children
        .iter()
        .find(|c| {
            c.attr("uuid")
                .is_some_and(|u| u.eq_ignore_ascii_case(NEW_ATTR_UUID))
        })
        .expect("newly added own attribute must exist");
    assert_eq!(
        added_attr
            .path(&["Properties", "Type", "NumberQualifiers", "Digits"])
            .map(|e| e.text.as_str()),
        Some("10")
    );
    let adopted_attr = child_objects
        .children
        .iter()
        .find(|c| {
            c.attr("uuid")
                .is_some_and(|u| u.eq_ignore_ascii_case(ADOPTED_ATTR_UUID))
        })
        .expect("adopted child attribute must exist");
    assert_eq!(
        adopted_attr
            .path(&["Properties", "Indexing"])
            .map(|e| e.text.as_str()),
        Some("Index")
    );
    assert_eq!(
        adopted_attr
            .path(&["Properties", "FullTextSearch"])
            .map(|e| e.text.as_str()),
        Some("DontUse")
    );

    // 6. Inspect native Document row in rebuilt.cfe: all non-default uncontrolled properties preserved!
    let (rebuilt_doc_xml, _) = decode_native_object(&rebuilt_cfe, "Document", DOC_UUID);
    assert_eq!(
        prop_text(&rebuilt_doc_xml, &["Properties", "NumberType"]).as_deref(),
        Some("Number")
    );
    assert_eq!(
        prop_text(&rebuilt_doc_xml, &["Properties", "NumberLength"]).as_deref(),
        Some("14")
    );
    assert_eq!(
        prop_text(&rebuilt_doc_xml, &["Properties", "NumberAllowedLength"]).as_deref(),
        Some("Fixed")
    );
    assert_eq!(
        prop_text(&rebuilt_doc_xml, &["Properties", "NumberPeriodicity"]).as_deref(),
        Some("Year")
    );
    assert_eq!(
        prop_text(&rebuilt_doc_xml, &["Properties", "CheckUnique"]).as_deref(),
        Some("false")
    );
}

#[test]
fn cf_bootstrap_rejects_source_cfe_from_different_extension_and_warns_for_new_adopted_object() {
    let dir = common::temp_dir("cfe-adopted-membership");
    let orig_cfe = dir.join("original.cfe");
    let foreign_cfe = dir.join("foreign.cfe");
    let exported_dir = dir.join("exported");

    build_reference_cfe(&dir, EXT_CFG_UUID, &orig_cfe);
    build_reference_cfe(&dir, FOREIGN_EXT_CFG_UUID, &foreign_cfe);

    let exp = run_ibcmd(&[
        "cf",
        "export",
        orig_cfe.to_str().unwrap(),
        exported_dir.to_str().unwrap(),
        "--source-version",
        "2.20",
    ]);
    assert!(exp.status.success());

    // 1. Passing a CFE belonging to a different extension must fail closed before writing output.
    let rejected_out = dir.join("rejected.cfe");
    let foreign_run = run_ibcmd(&[
        "cf",
        "bootstrap",
        exported_dir.to_str().unwrap(),
        rejected_out.to_str().unwrap(),
        "--source-cfe",
        foreign_cfe.to_str().unwrap(),
        "--source-version",
        "2.20",
    ]);
    assert!(!foreign_run.status.success());
    let foreign_report: Value = serde_json::from_slice(&foreign_run.stderr).unwrap();
    assert_eq!(foreign_report["ok"], false);
    let err_msg = foreign_report["errors"][0]["message"].as_str().unwrap();
    assert!(
        err_msg.contains("different extension"),
        "expected extension ownership error, got: {err_msg}"
    );
    assert!(!rejected_out.exists());

    // 2. Adding a brand-new adopted Catalog absent from original.cfe preserves
    //    existing objects from original.cfe and emits an explicit warning ONLY
    //    for the newly added adopted object.
    let cfg_path = exported_dir.join("Configuration.xml");
    let cfg_xml = fs::read_to_string(&cfg_path).unwrap().replace(
        "<Catalog>SampleItems</Catalog>",
        "<Catalog>SampleItems</Catalog>\r\n\t\t\t<Catalog>NewAdoptedItems</Catalog>",
    );
    fs::write(&cfg_path, cfg_xml).unwrap();
    let new_cat_xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\
\t<Catalog uuid=\"{NEW_ADOPTED_CAT_UUID}\">\r\n\
\t\t<InternalInfo>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogObject.NewAdoptedItems\" category=\"Object\">\r\n\
\t\t\t\t<xr:TypeId>55555555-0001-4555-8555-555555555551</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>55555555-0001-4555-8555-555555555552</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogRef.NewAdoptedItems\" category=\"Ref\">\r\n\
\t\t\t\t<xr:TypeId>55555555-0002-4555-8555-555555555551</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>55555555-0002-4555-8555-555555555552</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogSelection.NewAdoptedItems\" category=\"Selection\">\r\n\
\t\t\t\t<xr:TypeId>55555555-0003-4555-8555-555555555551</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>55555555-0003-4555-8555-555555555552</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogList.NewAdoptedItems\" category=\"List\">\r\n\
\t\t\t\t<xr:TypeId>55555555-0004-4555-8555-555555555551</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>55555555-0004-4555-8555-555555555552</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogManager.NewAdoptedItems\" category=\"Manager\">\r\n\
\t\t\t\t<xr:TypeId>55555555-0005-4555-8555-555555555551</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>55555555-0005-4555-8555-555555555552</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t</InternalInfo>\r\n\
\t\t<Properties>\r\n\
\t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n\
\t\t\t<Name>NewAdoptedItems</Name>\r\n\
\t\t\t<Comment/>\r\n\
\t\t\t<ExtendedConfigurationObject>{BASE_NEW_ADOPTED_CAT_UUID}</ExtendedConfigurationObject>\r\n\
\t\t</Properties>\r\n\
\t\t<ChildObjects/>\r\n\
\t</Catalog>\r\n\
</MetaDataObject>"
    );
    fs::write(
        exported_dir.join("Catalogs/NewAdoptedItems.xml"),
        new_cat_xml,
    )
    .unwrap();

    let with_new_out = dir.join("with-new.cfe");
    let with_new = run_ibcmd(&[
        "cf",
        "bootstrap",
        exported_dir.to_str().unwrap(),
        with_new_out.to_str().unwrap(),
        "--source-cfe",
        orig_cfe.to_str().unwrap(),
        "--source-version",
        "2.20",
    ]);
    assert!(
        with_new.status.success(),
        "cf bootstrap with new adopted object failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&with_new.stdout),
        String::from_utf8_lossy(&with_new.stderr)
    );
    let report: Value = serde_json::from_slice(&with_new.stdout).unwrap();
    let warnings = report["warnings"].as_array().unwrap();
    assert_eq!(
        warnings.len(),
        1,
        "only NewAdoptedItems should warn: {warnings:?}"
    );
    assert_eq!(warnings[0]["code"], "adopted_properties_synthesized");
    assert_eq!(warnings[0]["element"], "Catalogs/NewAdoptedItems.xml");
    assert!(
        warnings[0]["message"]
            .as_str()
            .unwrap()
            .contains("absent from --source-cfe")
    );

    // SampleItems still preserved its non-default CodeLength=15 from original.cfe!
    let (preserved_cat_xml, _) = decode_native_object(&with_new_out, "Catalog", CAT_UUID);
    assert_eq!(
        prop_text(&preserved_cat_xml, &["Properties", "CodeLength"]).as_deref(),
        Some("15")
    );
}
