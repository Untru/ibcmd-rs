//! Clean-room regression tests for Batch 5:
//! - #1181: `--source-cfe` decoding promoted record versions (e.g. `80317` + Catalog v57)
//! - #1186: `--base-free` embedded spreadsheet `<mxl:format>` + `<mxl:r>` and
//!   `InformationRegisterRecordSet.Filter` (`-60001`)
//! - #1293: 4 adopted object properties (`ChartOfAccounts.DescriptionLength`,
//!   `Resource.Balance`, `Task.ObjectModule`, `AccountingRegister.ManagerModule`)
//!   and explicit diagnostic reporting when `extension_root_xml` rejects a root
//! - #1294: all 7 `SettingsComposer.Settings.DataParameters` / `OutputParameters`
//!   columns (`10000..=10006`: `Use`, `Parameter`, `ValuePicture`, `Value`,
//!   `Date`, `StartDate`, `EndDate`)
//! - #1296: clean `BrokenPipe` handling on stdout and `mssql-activate-staged-extension`
//!   `--dry-run` bypassing `--allow-non-lab`

use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::process::{Command, Stdio};

use ibcmd_cf::{
    archive::decode_archive_uniform,
    payload::{PayloadEncoding, encode_payload},
};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance};
use ibcmd_format_schema::extension_properties::{Meaning, guid_for, meaning};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::{Brace, parse_row, serialize_row},
    compile_descriptor,
    export::{ExportContext, NameIndex, export_descriptor},
    objects::parts::Compat,
    xml::MetadataXml,
};
use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
use serde_json::Value;

use crate::common;

pub(crate) const HEAD: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
    "xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" ",
    "xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" ",
    "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
    "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
    "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" ",
    "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
    "version=\"2.20\">",
);

const EXT_CFG_UUID: &str = "a1000000-0000-4000-8000-000000000001";
const EXT_MOD_GROUP_UUID: &str = "a1000000-0000-4000-8000-000000000002";
const EXT_LANG_UUID: &str = "a1000000-0000-4000-8000-000000000010";
const BASE_LANG_UUID: &str = "b1000000-0000-4000-8000-000000000010";
const EXT_CAT_UUID: &str = "a1000000-0000-4000-8000-000000000020";
const BASE_CAT_UUID: &str = "b1000000-0000-4000-8000-000000000020";

const EXTENDED_OBJECT_GUID: &str = "9595ddd6-e72c-47ad-a156-672db811628c";
const DESCRIPTION_LENGTH_GUID: &str = "37f2fa9f-b276-11d4-9435-004095e12fc7";
const BALANCE_GUID: &str = "3ea6b350-4e3e-431e-a01b-42c34ee6d55c";
const OBJECT_MODULE_GUID: &str = "a637f77f-3840-441d-a1c3-699c8c5cb7e0";
const MANAGER_MODULE_GUID: &str = "d1b64a2c-8078-4982-8190-8f81aefda192";

fn ibcmd_rs_cmd() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    cmd.env("IBCMD_RS_REPORT_ISSUE", "0")
        .env("IBCMD_RS_TELEMETRY", "0");
    cmd
}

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

fn adopted_tail(extended_uuid: &str, props: &[(&str, i64)]) -> Vec<Brace> {
    let mut out = Vec::with_capacity(4 + props.len() * 2);
    out.push(Brace::num(1));
    out.push(Brace::num(props.len() as i64));
    for (guid, state) in props {
        out.push(Brace::uuid(guid));
        out.push(Brace::num(*state));
    }
    out.push(Brace::uuid(extended_uuid));
    out.push(Brace::num(0));
    out
}

fn generated_type_xml(name: &str, category: &str, type_id: &str, value_id: &str) -> String {
    format!(
        "<xr:GeneratedType name=\"{name}\" category=\"{category}\"><xr:TypeId>{type_id}</xr:TypeId><xr:ValueId>{value_id}</xr:ValueId></xr:GeneratedType>"
    )
}

fn write_cfe_archive(
    output_cfe: &Path,
    cfg_uuid: &str,
    storage_format: u32,
    packed_rows: BTreeMap<String, Vec<u8>>,
) {
    let mut manifest_entries = String::new();
    for (name, bytes) in &packed_rows {
        manifest_entries.push_str(&format!(",\"{name}\",{}", sha1_base64(bytes)));
    }
    let configinfo = format!(
        "\u{feff}{{0,{{216,0,{{{storage_format},0}}}}}},{{2,{cfg_uuid},}},{{{}{manifest_entries}}}",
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

fn read_archive_entry_text(archive_path: &Path, entry_name: &str) -> String {
    let bytes = fs::read(archive_path).unwrap();
    let archive = decode_archive_uniform(
        Cursor::new(&bytes),
        ResourceLimits::for_input_bytes(bytes.len() as u64),
        StorageProfileId::parse("storage:test-inspect").unwrap(),
        StorageProvenance::new("test inspect").unwrap(),
        PayloadEncoding::RawDeflate,
    )
    .unwrap();
    let entry = archive.entry(entry_name).unwrap_or_else(|| {
        panic!(
            "entry `{entry_name}` not found in {}",
            archive_path.display()
        )
    });
    String::from_utf8(entry.unpacked_payload().to_vec()).unwrap()
}

pub(crate) fn minimal_config_xml(cfg_uuid: &str, name: &str, children_xml: &str) -> String {
    format!(
        r#"{HEAD}
	<Configuration uuid="{cfg_uuid}">
		<InternalInfo>
			<xr:ContainedObject>
				<xr:ClassId>9cd510cd-abfc-11d4-9434-004095e12fc7</xr:ClassId>
				<xr:ObjectId>{EXT_MOD_GROUP_UUID}</xr:ObjectId>
			</xr:ContainedObject>
			<xr:ContainedObject>
				<xr:ClassId>9fcd25a0-4822-11d4-9414-008048da11f9</xr:ClassId>
				<xr:ObjectId>a1000000-0000-4000-8000-000000000003</xr:ObjectId>
			</xr:ContainedObject>
			<xr:ContainedObject>
				<xr:ClassId>e3687481-0a87-462c-a166-9f34594f9bba</xr:ClassId>
				<xr:ObjectId>a1000000-0000-4000-8000-000000000004</xr:ObjectId>
			</xr:ContainedObject>
			<xr:ContainedObject>
				<xr:ClassId>9de14907-ec23-4a07-96f0-85521cb6b53b</xr:ClassId>
				<xr:ObjectId>a1000000-0000-4000-8000-000000000005</xr:ObjectId>
			</xr:ContainedObject>
			<xr:ContainedObject>
				<xr:ClassId>51f2d5d8-ea4d-4064-8892-82951750031e</xr:ClassId>
				<xr:ObjectId>a1000000-0000-4000-8000-000000000006</xr:ObjectId>
			</xr:ContainedObject>
			<xr:ContainedObject>
				<xr:ClassId>e68182ea-4237-4383-967f-90c1e3370bc7</xr:ClassId>
				<xr:ObjectId>a1000000-0000-4000-8000-000000000007</xr:ObjectId>
			</xr:ContainedObject>
			<xr:ContainedObject>
				<xr:ClassId>fb282519-d103-4dd3-bc12-cb271d631dfc</xr:ClassId>
				<xr:ObjectId>a1000000-0000-4000-8000-000000000008</xr:ObjectId>
			</xr:ContainedObject>
		</InternalInfo>
		<Properties>
			<Name>{name}</Name>
			<Synonym/>
			<Comment/>
			<NamePrefix/>
			<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>
			<DefaultRunMode>ManagedApplication</DefaultRunMode>
			<UsePurposes>
				<v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value>
			</UsePurposes>
			<ScriptVariant>Russian</ScriptVariant>
			<DefaultRoles/>
			<Vendor/>
			<Version/>
			<DefaultLanguage>Language.Russian</DefaultLanguage>
			<DataLockControlMode>Managed</DataLockControlMode>
			<ModalityUseMode>DontUse</ModalityUseMode>
			<InterfaceCompatibilityMode>Taxi</InterfaceCompatibilityMode>
			<CompatibilityMode>Version8_3_27</CompatibilityMode>
		</Properties>
		<ChildObjects>
			<Language>Russian</Language>
{children_xml}
		</ChildObjects>
	</Configuration>
</MetaDataObject>"#
    )
}

pub(crate) fn minimal_language_xml(uuid: &str) -> String {
    format!(
        r#"{HEAD}
	<Language uuid="{uuid}">
		<Properties>
			<Name>Russian</Name>
			<Synonym/>
			<Comment/>
			<LanguageCode>ru</LanguageCode>
		</Properties>
	</Language>
</MetaDataObject>"#
    )
}

fn minimal_catalog_xml(uuid: &str, code_len: u32, desc_len: u32) -> String {
    format!(
        r#"{HEAD}
	<Catalog uuid="{uuid}">
		<InternalInfo>
			{}
			{}
			{}
			{}
			{}
		</InternalInfo>
		<Properties>
			<Name>CleanItems</Name>
			<Synonym/>
			<Comment/>
			<Hierarchical>false</Hierarchical>
			<HierarchyType>HierarchyFoldersAndItems</HierarchyType>
			<LimitLevelCount>false</LimitLevelCount>
			<LevelCount>2</LevelCount>
			<FoldersOnTop>true</FoldersOnTop>
			<UseStandardCommands>true</UseStandardCommands>
			<Owners/>
			<SubordinationUse>ToItems</SubordinationUse>
			<CodeLength>{code_len}</CodeLength>
			<DescriptionLength>{desc_len}</DescriptionLength>
			<CodeType>String</CodeType>
			<CodeAllowedLength>Variable</CodeAllowedLength>
			<CodeSeries>WholeCatalog</CodeSeries>
			<CheckUnique>false</CheckUnique>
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
		<ChildObjects/>
	</Catalog>
</MetaDataObject>"#,
        generated_type_xml(
            "CatalogObject.CleanItems",
            "Object",
            "a1000020-0001-4000-8000-000000000001",
            "a1000020-0001-4000-8000-000000000002",
        ),
        generated_type_xml(
            "CatalogRef.CleanItems",
            "Ref",
            "a1000020-0002-4000-8000-000000000001",
            "a1000020-0002-4000-8000-000000000002",
        ),
        generated_type_xml(
            "CatalogSelection.CleanItems",
            "Selection",
            "a1000020-0003-4000-8000-000000000001",
            "a1000020-0003-4000-8000-000000000002",
        ),
        generated_type_xml(
            "CatalogList.CleanItems",
            "List",
            "a1000020-0004-4000-8000-000000000001",
            "a1000020-0004-4000-8000-000000000002",
        ),
        generated_type_xml(
            "CatalogManager.CleanItems",
            "Manager",
            "a1000020-0005-4000-8000-000000000001",
            "a1000020-0005-4000-8000-000000000002",
        ),
    )
}

#[test]
fn issue_1181_source_cfe_decodes_promoted_record_version_and_rejects_corrupt() {
    let scratch = common::temp_dir("v009-issue-1181-promoted-cfe");
    fs::create_dir_all(&scratch).unwrap();

    // Seed XML compiled as 8.3.27 so the Catalog descriptor gets record version 57.
    let seed = scratch.join("seed");
    fs::create_dir_all(seed.join("Languages")).unwrap();
    fs::create_dir_all(seed.join("Catalogs")).unwrap();
    let cfg_xml = minimal_config_xml(
        EXT_CFG_UUID,
        "PromotedExt",
        "\t\t\t<Catalog>CleanItems</Catalog>",
    );
    let lang_xml = minimal_language_xml(EXT_LANG_UUID);
    let cat_xml = minimal_catalog_xml(EXT_CAT_UUID, 15, 60);
    fs::write(seed.join("Configuration.xml"), &cfg_xml).unwrap();
    fs::write(seed.join("Languages/Russian.xml"), &lang_xml).unwrap();
    fs::write(seed.join("Catalogs/CleanItems.xml"), &cat_xml).unwrap();

    let ctx = DescriptorContext::new(&seed, "2.20").unwrap();
    let mut cfg_row = parse_row(
        &compile_descriptor(
            "Configuration",
            &seed.join("Configuration.xml"),
            cfg_xml.as_bytes(),
            &ctx,
        )
        .unwrap(),
    )
    .unwrap();
    {
        let fields = cfg_row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        fields[42] = Brace::str("Ext_");
        fields[43] = Brace::num(80327);
        fields[44] = Brace::num(0); // Patch
        fields[49] = Brace::flag(true);
    }
    replace_header_tail(
        &mut cfg_row,
        EXT_MOD_GROUP_UUID,
        &adopted_tail(
            "00000000-0000-0000-0000-000000000000",
            &[
                ("c6c6cdec-9de1-431f-b17a-e442eebf86c1", 2),
                ("da648ef9-2f12-418f-8e2f-8956bc10a66f", 2),
            ],
        ),
    );

    let mut lang_row = parse_row(
        &compile_descriptor(
            "Language",
            &seed.join("Languages/Russian.xml"),
            lang_xml.as_bytes(),
            &ctx,
        )
        .unwrap(),
    )
    .unwrap();
    replace_header_tail(
        &mut lang_row,
        EXT_LANG_UUID,
        &adopted_tail(BASE_LANG_UUID, &[(EXTENDED_OBJECT_GUID, 2)]),
    );

    let mut cat_row = parse_row(
        &compile_descriptor(
            "Catalog",
            &seed.join("Catalogs/CleanItems.xml"),
            cat_xml.as_bytes(),
            &ctx,
        )
        .unwrap(),
    )
    .unwrap();
    // Confirm the compiled Catalog row uses promoted record version 57.
    assert_eq!(cat_row.at(&[1, 0]).and_then(Brace::as_atom), Some("57"));
    replace_header_tail(
        &mut cat_row,
        EXT_CAT_UUID,
        &adopted_tail(BASE_CAT_UUID, &[(EXTENDED_OBJECT_GUID, 2)]),
    );

    // Pack into a .cfe whose configinfo declares storage_format = 80317 (which
    // expects Catalog record version 56) while the Catalog row itself is promoted to 57.
    let promoted_cfe = scratch.join("promoted-80317.cfe");
    let mut rows = BTreeMap::new();
    rows.insert(EXT_CFG_UUID.to_owned(), deflate(&serialize_row(&cfg_row)));
    rows.insert(EXT_LANG_UUID.to_owned(), deflate(&serialize_row(&lang_row)));
    rows.insert(EXT_CAT_UUID.to_owned(), deflate(&serialize_row(&cat_row)));
    write_cfe_archive(&promoted_cfe, EXT_CFG_UUID, 80317, rows);

    // Export the promoted CFE to XML, then prepare a base configuration XML.
    let ext_xml = scratch.join("ext-xml");
    let export_out = ibcmd_rs_cmd()
        .args(["cf", "export"])
        .arg(&promoted_cfe)
        .arg(&ext_xml)
        .output()
        .unwrap();
    assert!(
        export_out.status.success(),
        "cf export failed: {}",
        String::from_utf8_lossy(&export_out.stderr)
    );

    let base_src = scratch.join("base-src");
    fs::create_dir_all(base_src.join("Languages")).unwrap();
    fs::create_dir_all(base_src.join("Catalogs")).unwrap();
    fs::write(
        base_src.join("Configuration.xml"),
        minimal_config_xml(
            "b1000000-0000-4000-8000-000000000001",
            "BaseCfg",
            "\t\t\t<Catalog>CleanItems</Catalog>",
        ),
    )
    .unwrap();
    fs::write(
        base_src.join("Languages/Russian.xml"),
        minimal_language_xml(BASE_LANG_UUID),
    )
    .unwrap();
    fs::write(
        base_src.join("Catalogs/CleanItems.xml"),
        minimal_catalog_xml(BASE_CAT_UUID, 9, 25),
    )
    .unwrap();

    // Positive: bootstrap with --source-cfe decodes the promoted v57 Catalog row
    // inside the 80317 archive and preserves uncontrolled CodeLength=15, DescriptionLength=60.
    let built_cfe = scratch.join("built.cfe");
    let boot_out = ibcmd_rs_cmd()
        .args(["cf", "bootstrap", "--platform", "8.3.27", "--base-source"])
        .arg(&base_src)
        .arg("--source-cfe")
        .arg(&promoted_cfe)
        .arg(&ext_xml)
        .arg(&built_cfe)
        .output()
        .unwrap();
    assert!(
        boot_out.status.success(),
        "cf bootstrap with promoted --source-cfe failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&boot_out.stdout),
        String::from_utf8_lossy(&boot_out.stderr)
    );

    let built_cat = read_archive_entry_text(&built_cfe, EXT_CAT_UUID);
    let normalized =
        ibcmd_dump::mssql_dump::extension::normalize_adopted_descriptor_text(&built_cat).unwrap();
    let decoded_xml = export_descriptor(
        "Catalog",
        normalized.as_bytes(),
        &ExportContext {
            names: NameIndex::default(),
            version: "2.20".to_owned(),
            compat: Compat(8, 3, 27),
        },
    )
    .unwrap();
    let doc = MetadataXml::parse(decoded_xml.as_bytes()).unwrap();
    let obj = doc.object().unwrap();
    assert_eq!(obj.path(&["Properties", "CodeLength"]).unwrap().text, "15");
    assert_eq!(
        obj.path(&["Properties", "DescriptionLength"]).unwrap().text,
        "60"
    );

    // Negative: corrupt Catalog record version (99) must still fail closed.
    let mut corrupt_cat_row = cat_row;
    corrupt_cat_row.as_list_mut().unwrap()[1]
        .as_list_mut()
        .unwrap()[0] = Brace::num(99);
    let corrupt_cfe = scratch.join("corrupt-80317.cfe");
    let mut corrupt_rows = BTreeMap::new();
    corrupt_rows.insert(EXT_CFG_UUID.to_owned(), deflate(&serialize_row(&cfg_row)));
    corrupt_rows.insert(EXT_LANG_UUID.to_owned(), deflate(&serialize_row(&lang_row)));
    corrupt_rows.insert(
        EXT_CAT_UUID.to_owned(),
        deflate(&serialize_row(&corrupt_cat_row)),
    );
    write_cfe_archive(&corrupt_cfe, EXT_CFG_UUID, 80317, corrupt_rows);

    let corrupt_out = scratch.join("corrupt-built.cfe");
    let bad_boot = ibcmd_rs_cmd()
        .args(["cf", "bootstrap", "--platform", "8.3.27", "--base-source"])
        .arg(&base_src)
        .arg("--source-cfe")
        .arg(&corrupt_cfe)
        .arg(&ext_xml)
        .arg(&corrupt_out)
        .output()
        .unwrap();
    assert!(
        !bad_boot.status.success(),
        "corrupt record version 99 must be rejected"
    );
    let err_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&bad_boot.stdout),
        String::from_utf8_lossy(&bad_boot.stderr)
    );
    assert!(
        err_text.contains("record version 99"),
        "expected record version 99 error, got:\n{err_text}"
    );
}

#[test]
fn issue_1186_and_1294_base_free_forms_round_trip_spreadsheet_filter_and_dataparameters() {
    let scratch = common::temp_dir("v009-issue-1186-1294-forms");
    let src = scratch.join("src");
    fs::create_dir_all(src.join("Languages")).unwrap();
    fs::create_dir_all(src.join("Documents")).unwrap();
    fs::create_dir_all(src.join("InformationRegisters")).unwrap();
    fs::create_dir_all(src.join("CommonForms/FormSheet/Ext")).unwrap();
    fs::create_dir_all(src.join("CommonForms/FormFilter/Ext")).unwrap();
    fs::create_dir_all(src.join("CommonForms/FormDcs/Ext")).unwrap();

    fs::write(
        src.join("Configuration.xml"),
        minimal_config_xml(
            "c1000000-0000-4000-8000-000000000001",
            "CleanFormsCfg",
            "\t\t\t<CommonForm>FormSheet</CommonForm>\n\
             \t\t\t<CommonForm>FormFilter</CommonForm>\n\
             \t\t\t<CommonForm>FormDcs</CommonForm>\n\
             \t\t\t<Document>CleanDoc</Document>\n\
             \t\t\t<InformationRegister>CleanSubReg</InformationRegister>\n\
             \t\t\t<InformationRegister>CleanIndepReg</InformationRegister>",
        ),
    )
    .unwrap();
    fs::write(
        src.join("Languages/Russian.xml"),
        minimal_language_xml("c1000000-0000-4000-8000-000000000010"),
    )
    .unwrap();

    // Document + subordinate & independent InformationRegisters for #1186(b).
    fs::write(
        src.join("Documents/CleanDoc.xml"),
        format!(
            r#"{HEAD}
	<Document uuid="c1000000-0000-4000-8000-000000000020">
		<InternalInfo>
			{}
			{}
			{}
			{}
			{}
		</InternalInfo>
		<Properties>
			<Name>CleanDoc</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<Numerator/>
			<NumberType>String</NumberType>
			<NumberLength>9</NumberLength>
			<NumberAllowedLength>Variable</NumberAllowedLength>
			<NumberPeriodicity>Nonperiodical</NumberPeriodicity>
			<CheckUnique>true</CheckUnique>
			<Autonumbering>true</Autonumbering>
			<Characteristics/>
			<BasedOn/>
			<InputByString>
				<xr:Field>Document.CleanDoc.StandardAttribute.Number</xr:Field>
			</InputByString>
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
			<RegisterRecords>
				<xr:Item xsi:type="xr:MDObjectRef">InformationRegister.CleanSubReg</xr:Item>
			</RegisterRecords>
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
                "DocumentObject.CleanDoc",
                "Object",
                "c1000020-0001-4000-8000-000000000001",
                "c1000020-0001-4000-8000-000000000002"
            ),
            generated_type_xml(
                "DocumentRef.CleanDoc",
                "Ref",
                "c1000020-0002-4000-8000-000000000001",
                "c1000020-0002-4000-8000-000000000002"
            ),
            generated_type_xml(
                "DocumentSelection.CleanDoc",
                "Selection",
                "c1000020-0003-4000-8000-000000000001",
                "c1000020-0003-4000-8000-000000000002"
            ),
            generated_type_xml(
                "DocumentList.CleanDoc",
                "List",
                "c1000020-0004-4000-8000-000000000001",
                "c1000020-0004-4000-8000-000000000002"
            ),
            generated_type_xml(
                "DocumentManager.CleanDoc",
                "Manager",
                "c1000020-0005-4000-8000-000000000001",
                "c1000020-0005-4000-8000-000000000002"
            ),
        ),
    )
    .unwrap();

    for (reg_name, reg_uuid, prefix, periodicity, write_mode) in [
        (
            "CleanSubReg",
            "c1000000-0000-4000-8000-000000000030",
            "c1000030",
            "RecorderPosition",
            "RecorderSubordinate",
        ),
        (
            "CleanIndepReg",
            "c1000000-0000-4000-8000-000000000040",
            "c1000040",
            "Nonperiodical",
            "Independent",
        ),
    ] {
        fs::write(
            src.join(format!("InformationRegisters/{reg_name}.xml")),
            format!(
                r#"{HEAD}
	<InformationRegister uuid="{reg_uuid}">
		<InternalInfo>
			{}
			{}
			{}
			{}
			{}
			{}
			{}
		</InternalInfo>
		<Properties>
			<Name>{reg_name}</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<EditType>InDialog</EditType>
			<DefaultRecordForm/>
			<DefaultListForm/>
			<AuxiliaryRecordForm/>
			<AuxiliaryListForm/>
			<InformationRegisterPeriodicity>{periodicity}</InformationRegisterPeriodicity>
			<WriteMode>{write_mode}</WriteMode>
			<MainFilterOnPeriod>false</MainFilterOnPeriod>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<DataLockControlMode>Managed</DataLockControlMode>
			<FullTextSearch>DontUse</FullTextSearch>
			<EnableTotalsSliceFirst>false</EnableTotalsSliceFirst>
			<EnableTotalsSliceLast>false</EnableTotalsSliceLast>
			<RecordPresentation/>
			<ExtendedRecordPresentation/>
			<ListPresentation/>
			<ExtendedListPresentation/>
			<Explanation/>
			<DataHistory>DontUse</DataHistory>
			<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>
			<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>
		</Properties>
		<ChildObjects/>
	</InformationRegister>
</MetaDataObject>"#,
                generated_type_xml(
                    &format!("InformationRegisterRecord.{reg_name}"),
                    "Record",
                    &format!("{prefix}-0001-4000-8000-000000000001"),
                    &format!("{prefix}-0001-4000-8000-000000000002")
                ),
                generated_type_xml(
                    &format!("InformationRegisterManager.{reg_name}"),
                    "Manager",
                    &format!("{prefix}-0002-4000-8000-000000000001"),
                    &format!("{prefix}-0002-4000-8000-000000000002")
                ),
                generated_type_xml(
                    &format!("InformationRegisterSelection.{reg_name}"),
                    "Selection",
                    &format!("{prefix}-0003-4000-8000-000000000001"),
                    &format!("{prefix}-0003-4000-8000-000000000002")
                ),
                generated_type_xml(
                    &format!("InformationRegisterList.{reg_name}"),
                    "List",
                    &format!("{prefix}-0004-4000-8000-000000000001"),
                    &format!("{prefix}-0004-4000-8000-000000000002")
                ),
                generated_type_xml(
                    &format!("InformationRegisterRecordSet.{reg_name}"),
                    "RecordSet",
                    &format!("{prefix}-0005-4000-8000-000000000001"),
                    &format!("{prefix}-0005-4000-8000-000000000002")
                ),
                generated_type_xml(
                    &format!("InformationRegisterRecordKey.{reg_name}"),
                    "RecordKey",
                    &format!("{prefix}-0006-4000-8000-000000000001"),
                    &format!("{prefix}-0006-4000-8000-000000000002")
                ),
                generated_type_xml(
                    &format!("InformationRegisterRecordManager.{reg_name}"),
                    "RecordManager",
                    &format!("{prefix}-0007-4000-8000-000000000001"),
                    &format!("{prefix}-0007-4000-8000-000000000002")
                ),
            ),
        )
        .unwrap();
    }

    let form_sheet_uuid = "c1000000-0000-4000-8000-000000000050";
    let form_filter_uuid = "c1000000-0000-4000-8000-000000000060";
    let form_dcs_uuid = "c1000000-0000-4000-8000-000000000070";
    for (name, uuid) in [
        ("FormSheet", form_sheet_uuid),
        ("FormFilter", form_filter_uuid),
        ("FormDcs", form_dcs_uuid),
    ] {
        fs::write(
            src.join(format!("CommonForms/{name}.xml")),
            format!(
                r#"{HEAD}
	<CommonForm uuid="{uuid}">
		<Properties>
			<Name>{name}</Name>
			<Synonym/>
			<Comment/>
			<FormType>Managed</FormType>
		</Properties>
	</CommonForm>
</MetaDataObject>"#
            ),
        )
        .unwrap();
    }

    // Form 1 (#1186a): embedded spreadsheet with all 8 mxl:format children + mxl:r.
    fs::write(
        src.join("CommonForms/FormSheet/Ext/Form.xml"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:mxl="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<SpreadSheetDocumentField name="SheetField" id="1">
			<DataPath>Sheet</DataPath>
			<ContextMenu name="SheetFieldContextMenu" id="2"/>
			<ExtendedTooltip name="SheetFieldExtendedTooltip" id="3"/>
		</SpreadSheetDocumentField>
	</ChildItems>
	<Attributes>
		<Attribute name="Sheet" id="1">
			<Type>
				<v8:Type>mxl:SpreadsheetDocument</v8:Type>
			</Type>
			<Settings xsi:type="mxl:SpreadsheetDocument">
				<mxl:languageSettings>
					<mxl:currentLanguage>ru</mxl:currentLanguage>
					<mxl:defaultLanguage>ru</mxl:defaultLanguage>
					<mxl:languageInfo>
						<mxl:id>ru</mxl:id>
						<mxl:code>Русский</mxl:code>
						<mxl:description>Русский</mxl:description>
					</mxl:languageInfo>
				</mxl:languageSettings>
				<mxl:columns>
					<mxl:size>2</mxl:size>
					<mxl:columnsItem>
						<mxl:index>0</mxl:index>
						<mxl:column>
							<mxl:formatIndex>1</mxl:formatIndex>
						</mxl:column>
					</mxl:columnsItem>
				</mxl:columns>
				<mxl:rowsItem>
					<mxl:index>0</mxl:index>
					<mxl:row>
						<mxl:c>
							<mxl:c>
								<mxl:f>2</mxl:f>
								<mxl:tl>
									<v8:item>
										<v8:lang>ru</v8:lang>
										<v8:content>Header</v8:content>
									</v8:item>
								</mxl:tl>
							</mxl:c>
						</mxl:c>
						<mxl:c>
							<mxl:c>
								<mxl:f>3</mxl:f>
								<mxl:tl>
									<v8:item>
										<v8:lang>ru</v8:lang>
										<v8:content>Amount</v8:content>
									</v8:item>
								</mxl:tl>
								<mxl:r>0</mxl:r>
							</mxl:c>
						</mxl:c>
					</mxl:row>
				</mxl:rowsItem>
				<mxl:defaultFormatIndex>4</mxl:defaultFormatIndex>
				<mxl:height>1</mxl:height>
				<mxl:vgRows>1</mxl:vgRows>
				<mxl:line width="1" gap="false">
					<v8ui:style xsi:type="v8ui:SpreadsheetDocumentCellLineType">Solid</v8ui:style>
				</mxl:line>
				<mxl:font faceName="Arial" height="10" bold="true" italic="false" underline="false" strikeout="false" kind="Absolute" scale="100"/>
				<mxl:format>
					<mxl:width>102</mxl:width>
				</mxl:format>
				<mxl:format>
					<mxl:font>0</mxl:font>
					<mxl:border>0</mxl:border>
					<mxl:borderColor>style:ReportLineColor</mxl:borderColor>
					<mxl:width>96</mxl:width>
					<mxl:verticalAlignment>Top</mxl:verticalAlignment>
					<mxl:backColor>style:ReportHeaderBackColor</mxl:backColor>
					<mxl:textPlacement>Wrap</mxl:textPlacement>
					<mxl:columnSizeChange>QuickChange</mxl:columnSizeChange>
				</mxl:format>
				<mxl:format>
					<mxl:font>0</mxl:font>
					<mxl:border>0</mxl:border>
					<mxl:borderColor>#112233</mxl:borderColor>
					<mxl:width>96</mxl:width>
					<mxl:horizontalAlignment>Right</mxl:horizontalAlignment>
					<mxl:verticalAlignment>Center</mxl:verticalAlignment>
					<mxl:backColor>web:AliceBlue</mxl:backColor>
					<mxl:textPlacement>Cut</mxl:textPlacement>
					<mxl:format>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>ЧЦ=15; ЧДЦ=2</v8:content>
						</v8:item>
					</mxl:format>
					<mxl:indent>2</mxl:indent>
					<mxl:columnSizeChange>Normal</mxl:columnSizeChange>
				</mxl:format>
				<mxl:format>
					<mxl:width>72</mxl:width>
				</mxl:format>
			</Settings>
		</Attribute>
	</Attributes>
</Form>"#,
    )
    .unwrap();

    // Form 2 (#1186b): InformationRegisterRecordSet.Filter on both subordinate & independent registers.
    fs::write(
        src.join("CommonForms/FormFilter/Ext/Form.xml"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Table name="SubTable" id="1">
			<DataPath>RecSetSub</DataPath>
			<ContextMenu name="SubTableContextMenu" id="2"/>
			<AutoCommandBar name="SubTableCommandBar" id="3"/>
			<ExtendedTooltip name="SubTableExtendedTooltip" id="4"/>
			<SearchStringAddition name="SubTableSearchString" id="101">
				<AdditionSource>
					<Item>SubTable</Item>
					<Type>SearchStringRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="SubTableSearchStringContextMenu" id="102"/>
				<ExtendedTooltip name="SubTableSearchStringExtendedTooltip" id="103"/>
			</SearchStringAddition>
			<ViewStatusAddition name="SubTableViewStatus" id="104">
				<AdditionSource>
					<Item>SubTable</Item>
					<Type>ViewStatusRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="SubTableViewStatusContextMenu" id="105"/>
				<ExtendedTooltip name="SubTableViewStatusExtendedTooltip" id="106"/>
			</ViewStatusAddition>
			<SearchControlAddition name="SubTableSearchControl" id="107">
				<AdditionSource>
					<Item>SubTable</Item>
					<Type>SearchControl</Type>
				</AdditionSource>
				<ContextMenu name="SubTableSearchControlContextMenu" id="108"/>
				<ExtendedTooltip name="SubTableSearchControlExtendedTooltip" id="109"/>
			</SearchControlAddition>
			<ChildItems>
				<InputField name="SubFilter" id="5">
					<DataPath>RecSetSub.Filter</DataPath>
					<ContextMenu name="SubFilterContextMenu" id="6"/>
					<ExtendedTooltip name="SubFilterExtendedTooltip" id="7"/>
				</InputField>
				<InputField name="SubRecorder" id="8">
					<DataPath>RecSetSub.Recorder</DataPath>
					<ContextMenu name="SubRecorderContextMenu" id="9"/>
					<ExtendedTooltip name="SubRecorderExtendedTooltip" id="10"/>
				</InputField>
				<CheckBoxField name="SubActive" id="11">
					<DataPath>RecSetSub.Active</DataPath>
					<CheckBoxType>Auto</CheckBoxType>
					<ContextMenu name="SubActiveContextMenu" id="12"/>
					<ExtendedTooltip name="SubActiveExtendedTooltip" id="13"/>
				</CheckBoxField>
			</ChildItems>
		</Table>
		<Table name="IndepTable" id="20">
			<DataPath>RecSetIndep</DataPath>
			<ContextMenu name="IndepTableContextMenu" id="21"/>
			<AutoCommandBar name="IndepTableCommandBar" id="22"/>
			<ExtendedTooltip name="IndepTableExtendedTooltip" id="23"/>
			<SearchStringAddition name="IndepTableSearchString" id="111">
				<AdditionSource>
					<Item>IndepTable</Item>
					<Type>SearchStringRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="IndepTableSearchStringContextMenu" id="112"/>
				<ExtendedTooltip name="IndepTableSearchStringExtendedTooltip" id="113"/>
			</SearchStringAddition>
			<ViewStatusAddition name="IndepTableViewStatus" id="114">
				<AdditionSource>
					<Item>IndepTable</Item>
					<Type>ViewStatusRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="IndepTableViewStatusContextMenu" id="115"/>
				<ExtendedTooltip name="IndepTableViewStatusExtendedTooltip" id="116"/>
			</ViewStatusAddition>
			<SearchControlAddition name="IndepTableSearchControl" id="117">
				<AdditionSource>
					<Item>IndepTable</Item>
					<Type>SearchControl</Type>
				</AdditionSource>
				<ContextMenu name="IndepTableSearchControlContextMenu" id="118"/>
				<ExtendedTooltip name="IndepTableSearchControlExtendedTooltip" id="119"/>
			</SearchControlAddition>
			<ChildItems>
				<InputField name="IndepFilter" id="24">
					<DataPath>RecSetIndep.Filter</DataPath>
					<ContextMenu name="IndepFilterContextMenu" id="25"/>
					<ExtendedTooltip name="IndepFilterExtendedTooltip" id="26"/>
				</InputField>
			</ChildItems>
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="RecSetSub" id="1">
			<Type>
				<v8:Type>cfg:InformationRegisterRecordSet.CleanSubReg</v8:Type>
			</Type>
		</Attribute>
		<Attribute name="RecSetIndep" id="2">
			<Type>
				<v8:Type>cfg:InformationRegisterRecordSet.CleanIndepReg</v8:Type>
			</Type>
		</Attribute>
	</Attributes>
</Form>"#,
    )
    .unwrap();

    // Form 3 (#1294): SettingsComposer DataParameters + OutputParameters with all 7 columns.
    fs::write(
        src.join("CommonForms/FormDcs/Ext/Form.xml"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings" version="2.20">
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Table name="DataParamsTable" id="1">
			<DataPath>Composer.Settings.DataParameters</DataPath>
			<ContextMenu name="DataParamsTableContextMenu" id="2"/>
			<AutoCommandBar name="DataParamsTableCommandBar" id="3"/>
			<ExtendedTooltip name="DataParamsTableExtendedTooltip" id="4"/>
			<SearchStringAddition name="DataParamsTableSearchString" id="101">
				<AdditionSource>
					<Item>DataParamsTable</Item>
					<Type>SearchStringRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="DataParamsTableSearchStringContextMenu" id="102"/>
				<ExtendedTooltip name="DataParamsTableSearchStringExtendedTooltip" id="103"/>
			</SearchStringAddition>
			<ViewStatusAddition name="DataParamsTableViewStatus" id="104">
				<AdditionSource>
					<Item>DataParamsTable</Item>
					<Type>ViewStatusRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="DataParamsTableViewStatusContextMenu" id="105"/>
				<ExtendedTooltip name="DataParamsTableViewStatusExtendedTooltip" id="106"/>
			</ViewStatusAddition>
			<SearchControlAddition name="DataParamsTableSearchControl" id="107">
				<AdditionSource>
					<Item>DataParamsTable</Item>
					<Type>SearchControl</Type>
				</AdditionSource>
				<ContextMenu name="DataParamsTableSearchControlContextMenu" id="108"/>
				<ExtendedTooltip name="DataParamsTableSearchControlExtendedTooltip" id="109"/>
			</SearchControlAddition>
			<ChildItems>
				<CheckBoxField name="DpUse" id="10">
					<DataPath>Composer.Settings.DataParameters.Use</DataPath>
					<CheckBoxType>Auto</CheckBoxType>
					<ContextMenu name="DpUseContextMenu" id="11"/>
					<ExtendedTooltip name="DpUseExtendedTooltip" id="12"/>
				</CheckBoxField>
				<InputField name="DpParameter" id="13">
					<DataPath>Composer.Settings.DataParameters.Parameter</DataPath>
					<ContextMenu name="DpParameterContextMenu" id="14"/>
					<ExtendedTooltip name="DpParameterExtendedTooltip" id="15"/>
				</InputField>
				<PictureField name="DpValuePicture" id="16">
					<DataPath>Composer.Settings.DataParameters.ValuePicture</DataPath>
					<ContextMenu name="DpValuePictureContextMenu" id="17"/>
					<ExtendedTooltip name="DpValuePictureExtendedTooltip" id="18"/>
				</PictureField>
				<InputField name="DpValue" id="19">
					<DataPath>Composer.Settings.DataParameters.Value</DataPath>
					<ContextMenu name="DpValueContextMenu" id="20"/>
					<ExtendedTooltip name="DpValueExtendedTooltip" id="21"/>
				</InputField>
				<InputField name="DpDate" id="22">
					<DataPath>Composer.Settings.DataParameters.Date</DataPath>
					<ContextMenu name="DpDateContextMenu" id="23"/>
					<ExtendedTooltip name="DpDateExtendedTooltip" id="24"/>
				</InputField>
				<InputField name="DpStartDate" id="25">
					<DataPath>Composer.Settings.DataParameters.StartDate</DataPath>
					<ContextMenu name="DpStartDateContextMenu" id="26"/>
					<ExtendedTooltip name="DpStartDateExtendedTooltip" id="27"/>
				</InputField>
				<InputField name="DpEndDate" id="28">
					<DataPath>Composer.Settings.DataParameters.EndDate</DataPath>
					<ContextMenu name="DpEndDateContextMenu" id="29"/>
					<ExtendedTooltip name="DpEndDateExtendedTooltip" id="30"/>
				</InputField>
			</ChildItems>
		</Table>
		<Table name="OutputParamsTable" id="40">
			<DataPath>Composer.Settings.OutputParameters</DataPath>
			<ContextMenu name="OutputParamsTableContextMenu" id="41"/>
			<AutoCommandBar name="OutputParamsTableCommandBar" id="42"/>
			<ExtendedTooltip name="OutputParamsTableExtendedTooltip" id="43"/>
			<SearchStringAddition name="OutputParamsTableSearchString" id="111">
				<AdditionSource>
					<Item>OutputParamsTable</Item>
					<Type>SearchStringRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="OutputParamsTableSearchStringContextMenu" id="112"/>
				<ExtendedTooltip name="OutputParamsTableSearchStringExtendedTooltip" id="113"/>
			</SearchStringAddition>
			<ViewStatusAddition name="OutputParamsTableViewStatus" id="114">
				<AdditionSource>
					<Item>OutputParamsTable</Item>
					<Type>ViewStatusRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="OutputParamsTableViewStatusContextMenu" id="115"/>
				<ExtendedTooltip name="OutputParamsTableViewStatusExtendedTooltip" id="116"/>
			</ViewStatusAddition>
			<SearchControlAddition name="OutputParamsTableSearchControl" id="117">
				<AdditionSource>
					<Item>OutputParamsTable</Item>
					<Type>SearchControl</Type>
				</AdditionSource>
				<ContextMenu name="OutputParamsTableSearchControlContextMenu" id="118"/>
				<ExtendedTooltip name="OutputParamsTableSearchControlExtendedTooltip" id="119"/>
			</SearchControlAddition>
			<ChildItems>
				<CheckBoxField name="OpUse" id="50">
					<DataPath>Composer.Settings.OutputParameters.Use</DataPath>
					<CheckBoxType>Auto</CheckBoxType>
					<ContextMenu name="OpUseContextMenu" id="51"/>
					<ExtendedTooltip name="OpUseExtendedTooltip" id="52"/>
				</CheckBoxField>
				<InputField name="OpParameter" id="53">
					<DataPath>Composer.Settings.OutputParameters.Parameter</DataPath>
					<ContextMenu name="OpParameterContextMenu" id="54"/>
					<ExtendedTooltip name="OpParameterExtendedTooltip" id="55"/>
				</InputField>
				<PictureField name="OpValuePicture" id="56">
					<DataPath>Composer.Settings.OutputParameters.ValuePicture</DataPath>
					<ContextMenu name="OpValuePictureContextMenu" id="57"/>
					<ExtendedTooltip name="OpValuePictureExtendedTooltip" id="58"/>
				</PictureField>
				<InputField name="OpValue" id="59">
					<DataPath>Composer.Settings.OutputParameters.Value</DataPath>
					<ContextMenu name="OpValueContextMenu" id="60"/>
					<ExtendedTooltip name="OpValueExtendedTooltip" id="61"/>
				</InputField>
				<InputField name="OpDate" id="62">
					<DataPath>Composer.Settings.OutputParameters.Date</DataPath>
					<ContextMenu name="OpDateContextMenu" id="63"/>
					<ExtendedTooltip name="OpDateExtendedTooltip" id="64"/>
				</InputField>
				<InputField name="OpStartDate" id="65">
					<DataPath>Composer.Settings.OutputParameters.StartDate</DataPath>
					<ContextMenu name="OpStartDateContextMenu" id="66"/>
					<ExtendedTooltip name="OpStartDateExtendedTooltip" id="67"/>
				</InputField>
				<InputField name="OpEndDate" id="68">
					<DataPath>Composer.Settings.OutputParameters.EndDate</DataPath>
					<ContextMenu name="OpEndDateContextMenu" id="69"/>
					<ExtendedTooltip name="OpEndDateExtendedTooltip" id="70"/>
				</InputField>
			</ChildItems>
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="Composer" id="1">
			<Type>
				<v8:Type>dcsset:SettingsComposer</v8:Type>
			</Type>
		</Attribute>
	</Attributes>
</Form>"#,
    )
    .unwrap();

    let cf_path = scratch.join("out.cf");
    let boot = ibcmd_rs_cmd()
        .args(["cf", "bootstrap", "--base-free", "--platform", "8.3.27"])
        .arg(&src)
        .arg(&cf_path)
        .output()
        .unwrap();
    assert!(
        boot.status.success(),
        "cf bootstrap --base-free failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&boot.stdout),
        String::from_utf8_lossy(&boot.stderr)
    );

    // Verify exact native 8.3.27.2214 markers in the compiled binary form bodies.
    let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let filter_body = compact(&read_archive_entry_text(
        &cf_path,
        &format!("{form_filter_uuid}.0"),
    ));
    assert!(
        filter_body.contains("{2,{1},{-60001}}"),
        "expected RecSetSub.Filter -> -60001 in {filter_body}"
    );
    assert!(
        filter_body.contains("{2,{2},{-60001}}"),
        "expected RecSetIndep.Filter -> -60001 in {filter_body}"
    );

    let dcs_body = compact(&read_archive_entry_text(
        &cf_path,
        &format!("{form_dcs_uuid}.0"),
    ));
    for code in 10000..=10006 {
        let dp_tok = format!("{{4,{{1}},{{0}},{{0}},{{{code}}}}}");
        let op_tok = format!("{{4,{{1}},{{0}},{{5}},{{{code}}}}}");
        assert!(
            dcs_body.contains(&dp_tok),
            "missing DataParameters token {dp_tok}"
        );
        assert!(
            dcs_body.contains(&op_tok),
            "missing OutputParameters token {op_tok}"
        );
    }

    // Export back to XML and confirm full round-trip parity.
    let exported = scratch.join("exported");
    let exp = ibcmd_rs_cmd()
        .args(["cf", "export"])
        .arg(&cf_path)
        .arg(&exported)
        .output()
        .unwrap();
    assert!(
        exp.status.success(),
        "cf export failed: {}",
        String::from_utf8_lossy(&exp.stderr)
    );

    let exported_sheet =
        fs::read_to_string(exported.join("CommonForms/FormSheet/Ext/Form.xml")).unwrap();
    for needle in [
        "<mxl:borderColor>style:ReportLineColor</mxl:borderColor>",
        "<mxl:backColor>style:ReportHeaderBackColor</mxl:backColor>",
        "<mxl:horizontalAlignment>Right</mxl:horizontalAlignment>",
        "<mxl:verticalAlignment>Top</mxl:verticalAlignment>",
        "<mxl:textPlacement>Wrap</mxl:textPlacement>",
        "<mxl:columnSizeChange>QuickChange</mxl:columnSizeChange>",
        "<mxl:indent>2</mxl:indent>",
        "<v8:content>ЧЦ=15; ЧДЦ=2</v8:content>",
        "<mxl:r>0</mxl:r>",
    ] {
        assert!(
            exported_sheet.contains(needle),
            "exported FormSheet missing `{needle}`:\n{exported_sheet}"
        );
    }

    let exported_filter =
        fs::read_to_string(exported.join("CommonForms/FormFilter/Ext/Form.xml")).unwrap();
    assert!(
        exported_filter.contains("<DataPath>RecSetSub.Filter</DataPath>"),
        "{exported_filter}"
    );
    assert!(
        exported_filter.contains("<DataPath>RecSetIndep.Filter</DataPath>"),
        "{exported_filter}"
    );

    let exported_dcs =
        fs::read_to_string(exported.join("CommonForms/FormDcs/Ext/Form.xml")).unwrap();
    for member in [
        "Use",
        "Parameter",
        "ValuePicture",
        "Value",
        "Date",
        "StartDate",
        "EndDate",
    ] {
        let dp = format!("<DataPath>Composer.Settings.DataParameters.{member}</DataPath>");
        let op = format!("<DataPath>Composer.Settings.OutputParameters.{member}</DataPath>");
        assert!(
            exported_dcs.contains(&dp),
            "missing `{dp}` in:\n{exported_dcs}"
        );
        assert!(
            exported_dcs.contains(&op),
            "missing `{op}` in:\n{exported_dcs}"
        );
    }
}

#[test]
fn issue_1293_adopted_properties_schema_and_extension_root_rejection_diagnostics() {
    // (a) Schema bidirectional verification for all 4 newly added adopted properties.
    let expected = [
        (
            "ChartOfAccounts",
            DESCRIPTION_LENGTH_GUID,
            Meaning::PropertyWithState("DescriptionLength"),
            "DescriptionLength",
        ),
        (
            "Resource",
            BALANCE_GUID,
            Meaning::Property("Balance"),
            "Balance",
        ),
        (
            "Task",
            OBJECT_MODULE_GUID,
            Meaning::Block("ObjectModule"),
            "ObjectModule",
        ),
        (
            "AccountingRegister",
            MANAGER_MODULE_GUID,
            Meaning::Block("ManagerModule"),
            "ManagerModule",
        ),
    ];
    for (element, guid, expected_meaning, name) in expected {
        assert_eq!(meaning(element, guid), Some(expected_meaning));
        assert_eq!(guid_for(element, name), Some(guid));
    }

    // Also prove end-to-end `cf export` of a clean-room .cfe adopting
    // ChartOfAccounts (DescriptionLength), AccountingRegister (ManagerModule)
    // + Resource (Balance), and Task (ObjectModule).
    let adopt_scratch = common::temp_dir("v009-issue-1293-adopted-export");
    let adopt_seed = adopt_scratch.join("seed");
    fs::create_dir_all(adopt_seed.join("Languages")).unwrap();
    fs::create_dir_all(adopt_seed.join("ChartsOfAccounts")).unwrap();
    fs::create_dir_all(adopt_seed.join("AccountingRegisters")).unwrap();
    fs::create_dir_all(adopt_seed.join("Tasks")).unwrap();

    let coa_uuid = "d1000000-0000-4000-8000-000000000020";
    let acc_uuid = "d1000000-0000-4000-8000-000000000030";
    let res_uuid = "d1000000-0000-4000-8000-000000000039";
    let task_uuid = "d1000000-0000-4000-8000-000000000040";
    let adopt_cfg_xml = minimal_config_xml(
        EXT_CFG_UUID,
        "AdoptedFourPropsExt",
        "\t\t\t<ChartOfAccounts>CleanCoa</ChartOfAccounts>\n\
         \t\t\t<AccountingRegister>CleanAccReg</AccountingRegister>\n\
         \t\t\t<Task>CleanTask</Task>",
    );
    let adopt_lang_xml = minimal_language_xml(EXT_LANG_UUID);
    let coa_xml = format!(
        r#"{HEAD}
	<ChartOfAccounts uuid="{coa_uuid}">
		<InternalInfo>
			{}
			{}
			{}
			{}
			{}
			{}
			{}
		</InternalInfo>
		<Properties>
			<Name>CleanCoa</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<BasedOn/>
			<ExtDimensionTypes/>
			<MaxExtDimensionCount>0</MaxExtDimensionCount>
			<CodeMask/>
			<CodeLength>8</CodeLength>
			<DescriptionLength>60</DescriptionLength>
			<CodeSeries>WholeChartOfAccounts</CodeSeries>
			<CheckUnique>false</CheckUnique>
			<DefaultPresentation>AsDescription</DefaultPresentation>
			<PredefinedDataUpdate>Auto</PredefinedDataUpdate>
			<EditType>InDialog</EditType>
			<QuickChoice>false</QuickChoice>
			<ChoiceMode>BothWays</ChoiceMode>
			<InputByString>
				<xr:Field>ChartOfAccounts.CleanCoa.StandardAttribute.Description</xr:Field>
				<xr:Field>ChartOfAccounts.CleanCoa.StandardAttribute.Code</xr:Field>
			</InputByString>
			<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>
			<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>
			<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>
			<CreateOnInput>DontUse</CreateOnInput>
			<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
			<DefaultObjectForm/>
			<DefaultListForm/>
			<DefaultChoiceForm/>
			<AuxiliaryObjectForm/>
			<AuxiliaryListForm/>
			<AuxiliaryChoiceForm/>
			<AutoOrderByCode>true</AutoOrderByCode>
			<OrderLength>5</OrderLength>
			<DataLockFields/>
			<DataLockControlMode>Automatic</DataLockControlMode>
			<FullTextSearch>Use</FullTextSearch>
			<DataHistory>DontUse</DataHistory>
			<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>
			<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>
			<ObjectPresentation/>
			<ExtendedObjectPresentation/>
			<ListPresentation/>
			<ExtendedListPresentation/>
			<Explanation/>
		</Properties>
		<ChildObjects/>
	</ChartOfAccounts>
</MetaDataObject>"#,
        generated_type_xml(
            "ChartOfAccountsObject.CleanCoa",
            "Object",
            "d1000020-0001-4000-8000-000000000001",
            "d1000020-0001-4000-8000-000000000002"
        ),
        generated_type_xml(
            "ChartOfAccountsRef.CleanCoa",
            "Ref",
            "d1000020-0002-4000-8000-000000000001",
            "d1000020-0002-4000-8000-000000000002"
        ),
        generated_type_xml(
            "ChartOfAccountsSelection.CleanCoa",
            "Selection",
            "d1000020-0003-4000-8000-000000000001",
            "d1000020-0003-4000-8000-000000000002"
        ),
        generated_type_xml(
            "ChartOfAccountsList.CleanCoa",
            "List",
            "d1000020-0004-4000-8000-000000000001",
            "d1000020-0004-4000-8000-000000000002"
        ),
        generated_type_xml(
            "ChartOfAccountsManager.CleanCoa",
            "Manager",
            "d1000020-0005-4000-8000-000000000001",
            "d1000020-0005-4000-8000-000000000002"
        ),
        generated_type_xml(
            "ChartOfAccountsExtDimensionTypes.CleanCoa",
            "ExtDimensionTypes",
            "d1000020-0006-4000-8000-000000000001",
            "d1000020-0006-4000-8000-000000000002"
        ),
        generated_type_xml(
            "ChartOfAccountsExtDimensionTypesRow.CleanCoa",
            "ExtDimensionTypesRow",
            "d1000020-0007-4000-8000-000000000001",
            "d1000020-0007-4000-8000-000000000002"
        ),
    );
    let acc_xml = format!(
        r#"{HEAD}
	<AccountingRegister uuid="{acc_uuid}">
		<InternalInfo>
			{}
			{}
			{}
			{}
			{}
			{}
			{}
		</InternalInfo>
		<Properties>
			<Name>CleanAccReg</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<ChartOfAccounts>ChartOfAccounts.CleanCoa</ChartOfAccounts>
			<Correspondence>false</Correspondence>
			<PeriodAdjustmentLength>0</PeriodAdjustmentLength>
			<DefaultListForm/>
			<AuxiliaryListForm/>
			<DataLockControlMode>Managed</DataLockControlMode>
			<EnableTotalsSplitting>true</EnableTotalsSplitting>
			<FullTextSearch>DontUse</FullTextSearch>
			<ListPresentation/>
			<ExtendedListPresentation/>
			<Explanation/>
		</Properties>
		<ChildObjects>
			<Resource uuid="{res_uuid}">
				<Properties>
					<Name>Amount</Name>
					<Synonym/>
					<Comment/>
					<Type>
						<v8:Type>xs:decimal</v8:Type>
						<v8:NumberQualifiers>
							<v8:Digits>15</v8:Digits>
							<v8:FractionDigits>2</v8:FractionDigits>
							<v8:AllowedSign>Any</v8:AllowedSign>
						</v8:NumberQualifiers>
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
					<FillChecking>DontCheck</FillChecking>
					<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>
					<ChoiceParameterLinks/>
					<ChoiceParameters/>
					<QuickChoice>Auto</QuickChoice>
					<CreateOnInput>Auto</CreateOnInput>
					<ChoiceForm/>
					<LinkByType/>
					<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
					<Balance>true</Balance>
					<AccountingFlag/>
					<ExtDimensionAccountingFlag/>
					<FullTextSearch>Use</FullTextSearch>
				</Properties>
			</Resource>
		</ChildObjects>
	</AccountingRegister>
</MetaDataObject>"#,
        generated_type_xml(
            "AccountingRegisterRecord.CleanAccReg",
            "Record",
            "d1000030-0001-4000-8000-000000000001",
            "d1000030-0001-4000-8000-000000000002"
        ),
        generated_type_xml(
            "AccountingRegisterExtDimensions.CleanAccReg",
            "ExtDimensions",
            "d1000030-0002-4000-8000-000000000001",
            "d1000030-0002-4000-8000-000000000002"
        ),
        generated_type_xml(
            "AccountingRegisterRecordSet.CleanAccReg",
            "RecordSet",
            "d1000030-0003-4000-8000-000000000001",
            "d1000030-0003-4000-8000-000000000002"
        ),
        generated_type_xml(
            "AccountingRegisterRecordKey.CleanAccReg",
            "RecordKey",
            "d1000030-0004-4000-8000-000000000001",
            "d1000030-0004-4000-8000-000000000002"
        ),
        generated_type_xml(
            "AccountingRegisterSelection.CleanAccReg",
            "Selection",
            "d1000030-0005-4000-8000-000000000001",
            "d1000030-0005-4000-8000-000000000002"
        ),
        generated_type_xml(
            "AccountingRegisterList.CleanAccReg",
            "List",
            "d1000030-0006-4000-8000-000000000001",
            "d1000030-0006-4000-8000-000000000002"
        ),
        generated_type_xml(
            "AccountingRegisterManager.CleanAccReg",
            "Manager",
            "d1000030-0007-4000-8000-000000000001",
            "d1000030-0007-4000-8000-000000000002"
        ),
    );
    let task_xml = format!(
        r#"{HEAD}
	<Task uuid="{task_uuid}">
		<InternalInfo>
			{}
			{}
			{}
			{}
			{}
		</InternalInfo>
		<Properties>
			<Name>CleanTask</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<NumberType>String</NumberType>
			<NumberLength>9</NumberLength>
			<NumberAllowedLength>Variable</NumberAllowedLength>
			<CheckUnique>true</CheckUnique>
			<Autonumbering>true</Autonumbering>
			<TaskNumberAutoPrefix>DontUse</TaskNumberAutoPrefix>
			<DescriptionLength>25</DescriptionLength>
			<Addressing/>
			<MainAddressingAttribute/>
			<CurrentPerformer/>
			<BasedOn/>
			<Characteristics/>
			<DefaultPresentation>AsDescription</DefaultPresentation>
			<EditType>InDialog</EditType>
			<InputByString>
				<xr:Field>Task.CleanTask.StandardAttribute.Description</xr:Field>
				<xr:Field>Task.CleanTask.StandardAttribute.Number</xr:Field>
			</InputByString>
			<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>
			<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>
			<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>
			<CreateOnInput>DontUse</CreateOnInput>
			<DefaultObjectForm/>
			<DefaultListForm/>
			<DefaultChoiceForm/>
			<AuxiliaryObjectForm/>
			<AuxiliaryListForm/>
			<AuxiliaryChoiceForm/>
			<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<DataLockFields/>
			<DataLockControlMode>Managed</DataLockControlMode>
			<FullTextSearch>Use</FullTextSearch>
			<ObjectPresentation/>
			<ExtendedObjectPresentation/>
			<ListPresentation/>
			<ExtendedListPresentation/>
			<Explanation/>
			<DataHistory>DontUse</DataHistory>
			<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>
			<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>
		</Properties>
		<ChildObjects/>
	</Task>
</MetaDataObject>"#,
        generated_type_xml(
            "TaskObject.CleanTask",
            "Object",
            "d1000040-0001-4000-8000-000000000001",
            "d1000040-0001-4000-8000-000000000002"
        ),
        generated_type_xml(
            "TaskRef.CleanTask",
            "Ref",
            "d1000040-0002-4000-8000-000000000001",
            "d1000040-0002-4000-8000-000000000002"
        ),
        generated_type_xml(
            "TaskSelection.CleanTask",
            "Selection",
            "d1000040-0003-4000-8000-000000000001",
            "d1000040-0003-4000-8000-000000000002"
        ),
        generated_type_xml(
            "TaskList.CleanTask",
            "List",
            "d1000040-0004-4000-8000-000000000001",
            "d1000040-0004-4000-8000-000000000002"
        ),
        generated_type_xml(
            "TaskManager.CleanTask",
            "Manager",
            "d1000040-0005-4000-8000-000000000001",
            "d1000040-0005-4000-8000-000000000002"
        ),
    );
    fs::write(adopt_seed.join("Configuration.xml"), &adopt_cfg_xml).unwrap();
    fs::write(adopt_seed.join("Languages/Russian.xml"), &adopt_lang_xml).unwrap();
    fs::write(adopt_seed.join("ChartsOfAccounts/CleanCoa.xml"), &coa_xml).unwrap();
    fs::write(
        adopt_seed.join("AccountingRegisters/CleanAccReg.xml"),
        &acc_xml,
    )
    .unwrap();
    fs::write(adopt_seed.join("Tasks/CleanTask.xml"), &task_xml).unwrap();

    let adopt_ctx = DescriptorContext::new(&adopt_seed, "2.20").unwrap();
    let mut adopt_cfg_row = parse_row(
        &compile_descriptor(
            "Configuration",
            &adopt_seed.join("Configuration.xml"),
            adopt_cfg_xml.as_bytes(),
            &adopt_ctx,
        )
        .unwrap(),
    )
    .unwrap();
    {
        let fields = adopt_cfg_row.as_list_mut().unwrap()[3]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        fields[42] = Brace::str("Ext_");
        fields[43] = Brace::num(80327);
        fields[44] = Brace::num(2); // AddOn
        fields[49] = Brace::flag(true);
    }
    replace_header_tail(
        &mut adopt_cfg_row,
        EXT_MOD_GROUP_UUID,
        &adopted_tail(
            "00000000-0000-0000-0000-000000000000",
            &[("c6c6cdec-9de1-431f-b17a-e442eebf86c1", 2)],
        ),
    );
    let mut adopt_lang_row = parse_row(
        &compile_descriptor(
            "Language",
            &adopt_seed.join("Languages/Russian.xml"),
            adopt_lang_xml.as_bytes(),
            &adopt_ctx,
        )
        .unwrap(),
    )
    .unwrap();
    replace_header_tail(
        &mut adopt_lang_row,
        EXT_LANG_UUID,
        &adopted_tail(BASE_LANG_UUID, &[(EXTENDED_OBJECT_GUID, 2)]),
    );
    let mut coa_row = parse_row(
        &compile_descriptor(
            "ChartOfAccounts",
            &adopt_seed.join("ChartsOfAccounts/CleanCoa.xml"),
            coa_xml.as_bytes(),
            &adopt_ctx,
        )
        .unwrap(),
    )
    .unwrap();
    replace_header_tail(
        &mut coa_row,
        coa_uuid,
        &adopted_tail(
            "e1000000-0000-4000-8000-000000000020",
            &[(EXTENDED_OBJECT_GUID, 2), (DESCRIPTION_LENGTH_GUID, 2)],
        ),
    );
    let mut acc_row = parse_row(
        &compile_descriptor(
            "AccountingRegister",
            &adopt_seed.join("AccountingRegisters/CleanAccReg.xml"),
            acc_xml.as_bytes(),
            &adopt_ctx,
        )
        .unwrap(),
    )
    .unwrap();
    replace_header_tail(
        &mut acc_row,
        acc_uuid,
        &adopted_tail(
            "e1000000-0000-4000-8000-000000000030",
            &[(EXTENDED_OBJECT_GUID, 2), (MANAGER_MODULE_GUID, 3)],
        ),
    );
    replace_header_tail(
        &mut acc_row,
        res_uuid,
        &adopted_tail(
            "e1000000-0000-4000-8000-000000000039",
            &[(EXTENDED_OBJECT_GUID, 2), (BALANCE_GUID, 2)],
        ),
    );
    let mut task_row = parse_row(
        &compile_descriptor(
            "Task",
            &adopt_seed.join("Tasks/CleanTask.xml"),
            task_xml.as_bytes(),
            &adopt_ctx,
        )
        .unwrap(),
    )
    .unwrap();
    replace_header_tail(
        &mut task_row,
        task_uuid,
        &adopted_tail(
            "e1000000-0000-4000-8000-000000000040",
            &[(EXTENDED_OBJECT_GUID, 2), (OBJECT_MODULE_GUID, 3)],
        ),
    );

    let adopt_cfe = adopt_scratch.join("adopted-four-props.cfe");
    let mut adopt_rows = BTreeMap::new();
    adopt_rows.insert(
        EXT_CFG_UUID.to_owned(),
        deflate(&serialize_row(&adopt_cfg_row)),
    );
    adopt_rows.insert(
        EXT_LANG_UUID.to_owned(),
        deflate(&serialize_row(&adopt_lang_row)),
    );
    adopt_rows.insert(coa_uuid.to_owned(), deflate(&serialize_row(&coa_row)));
    adopt_rows.insert(acc_uuid.to_owned(), deflate(&serialize_row(&acc_row)));
    adopt_rows.insert(task_uuid.to_owned(), deflate(&serialize_row(&task_row)));
    write_cfe_archive(&adopt_cfe, EXT_CFG_UUID, 80327, adopt_rows);

    let adopt_out = adopt_scratch.join("exported");
    let adopt_exp = ibcmd_rs_cmd()
        .args(["cf", "export"])
        .arg(&adopt_cfe)
        .arg(&adopt_out)
        .output()
        .unwrap();
    assert!(
        adopt_exp.status.success(),
        "cf export of 4 adopted properties failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&adopt_exp.stdout),
        String::from_utf8_lossy(&adopt_exp.stderr)
    );
    let exported_coa = fs::read_to_string(adopt_out.join("ChartsOfAccounts/CleanCoa.xml")).unwrap();
    assert!(exported_coa.contains("<DescriptionLength>60</DescriptionLength>"));
    let exported_acc =
        fs::read_to_string(adopt_out.join("AccountingRegisters/CleanAccReg.xml")).unwrap();
    assert!(exported_acc.contains("<xr:Property>ManagerModule</xr:Property>"));
    assert!(exported_acc.contains("<Balance>true</Balance>"));
    let exported_task = fs::read_to_string(adopt_out.join("Tasks/CleanTask.xml")).unwrap();
    assert!(exported_task.contains("<xr:Property>ObjectModule</xr:Property>"));

    // (b) Explicit diagnostic reporting when extension_root_xml rejects a root
    // record (invalid ConfigurationExtensionPurpose = 99 in field[44]).
    let scratch = common::temp_dir("v009-issue-1293-root-diag");
    let seed = scratch.join("seed");
    fs::create_dir_all(seed.join("Languages")).unwrap();
    let cfg_xml = minimal_config_xml(EXT_CFG_UUID, "BrokenRootExt", "");
    let lang_xml = minimal_language_xml(EXT_LANG_UUID);
    fs::write(seed.join("Configuration.xml"), &cfg_xml).unwrap();
    fs::write(seed.join("Languages/Russian.xml"), &lang_xml).unwrap();

    let ctx = DescriptorContext::new(&seed, "2.20").unwrap();
    let mut cfg_row = parse_row(
        &compile_descriptor(
            "Configuration",
            &seed.join("Configuration.xml"),
            cfg_xml.as_bytes(),
            &ctx,
        )
        .unwrap(),
    )
    .unwrap();
    {
        let fields = cfg_row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        fields[42] = Brace::str("Ext_");
        fields[43] = Brace::num(80327);
        fields[44] = Brace::num(99); // Invalid ConfigurationExtensionPurpose
        fields[49] = Brace::flag(true);
    }
    replace_header_tail(
        &mut cfg_row,
        EXT_MOD_GROUP_UUID,
        &adopted_tail(
            "00000000-0000-0000-0000-000000000000",
            &[("c6c6cdec-9de1-431f-b17a-e442eebf86c1", 2)],
        ),
    );
    let mut lang_row = parse_row(
        &compile_descriptor(
            "Language",
            &seed.join("Languages/Russian.xml"),
            lang_xml.as_bytes(),
            &ctx,
        )
        .unwrap(),
    )
    .unwrap();
    replace_header_tail(
        &mut lang_row,
        EXT_LANG_UUID,
        &adopted_tail(BASE_LANG_UUID, &[(EXTENDED_OBJECT_GUID, 2)]),
    );

    let broken_cfe = scratch.join("broken-root.cfe");
    let mut rows = BTreeMap::new();
    rows.insert(EXT_CFG_UUID.to_owned(), deflate(&serialize_row(&cfg_row)));
    rows.insert(EXT_LANG_UUID.to_owned(), deflate(&serialize_row(&lang_row)));
    write_cfe_archive(&broken_cfe, EXT_CFG_UUID, 80327, rows);

    let export_dir = scratch.join("exported");
    let exp = ibcmd_rs_cmd()
        .args(["cf", "export"])
        .arg(&broken_cfe)
        .arg(&export_dir)
        .output()
        .unwrap();
    let raw_report = if exp.stdout.is_empty() {
        String::from_utf8_lossy(&exp.stderr)
    } else {
        String::from_utf8_lossy(&exp.stdout)
    };
    let json: Value = serde_json::from_str(&raw_report).unwrap_or_else(|e| {
        panic!("expected JSON report from cf export, err={e}, output:\n{raw_report}")
    });
    let entries = json["export"]["storage"]["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("missing export.storage.entries in:\n{json}"));
    let root_entry = entries
        .iter()
        .find(|e| e["logical_name"].as_str() == Some(EXT_CFG_UUID))
        .expect("root entry must appear in storage report");
    let message = root_entry["message"]
        .as_str()
        .expect("rejected extension root must carry a diagnostic message");
    assert!(
        message.contains("ConfigurationExtensionPurpose") && message.contains("99"),
        "expected explicit root rejection reason, got: {message}\nfull entry: {root_entry}\nfull report: {json}"
    );
    assert!(
        !message.contains("object_code_missing"),
        "must not swallow root failure into opaque object_code_missing: {message}"
    );
}

#[test]
fn issue_1296_stdout_broken_pipe_does_not_panic_and_dry_run_skips_allow_non_lab() {
    // (a) Closing stdout early on a large output command (--help) must exit 0
    // without a Rust BrokenPipe panic (exit 101).
    let mut child = ibcmd_rs_cmd()
        .arg("--help")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Immediately close the read end of stdout so the child hits BrokenPipe.
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "closed stdout pipe must exit 0 instead of panicking; stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("panicked at") && !stderr.contains("The pipe is being closed"),
        "stdout BrokenPipe must not print a panic trace; stderr:\n{stderr}"
    );

    // Also test a subcommand that prints JSON via `println!` in `src/main.rs`
    // (`cf inspect`) with stdout closed immediately.
    let scratch = common::temp_dir("v009-issue-1296-broken-pipe");
    fs::create_dir_all(&scratch).unwrap();
    let sample_cfe = scratch.join("sample.cfe");
    let mut rows = BTreeMap::new();
    rows.insert(EXT_CFG_UUID.to_owned(), deflate(b"{1,{0}}"));
    write_cfe_archive(&sample_cfe, EXT_CFG_UUID, 80327, rows);

    let mut inspect = ibcmd_rs_cmd()
        .args(["cf", "inspect"])
        .arg(&sample_cfe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(inspect.stdout.take());
    let inspect_out = inspect.wait_with_output().unwrap();
    let inspect_stderr = String::from_utf8_lossy(&inspect_out.stderr);
    assert_eq!(
        inspect_out.status.code(),
        Some(0),
        "cf inspect with closed stdout pipe must exit 0; stderr:\n{inspect_stderr}"
    );
    assert!(
        !inspect_stderr.contains("panicked at")
            && !inspect_stderr.contains("The pipe is being closed"),
        "cf inspect BrokenPipe must not panic; stderr:\n{inspect_stderr}"
    );

    // (b) mssql-activate-staged-extension --dry-run must NOT require --allow-non-lab,
    // whereas omitting --dry-run MUST still refuse without --allow-non-lab.
    let dry_run = ibcmd_rs_cmd()
        .args([
            "mssql-activate-staged-extension",
            "--platform-profile",
            "platform-8.3.27.2342",
            "--cluster-id",
            "00000000-0000-0000-0000-000000000001",
            "--infobase-id",
            "00000000-0000-0000-0000-000000000002",
            "--rac",
            "missing-rac-binary-for-test",
            "--ras-endpoint",
            "localhost:1545",
            "--server",
            "localhost",
            "--database",
            "non_lab_db",
            "--extension",
            "CleanExt",
            "--mode",
            "online",
            "--dry-run",
        ])
        .output()
        .unwrap();
    let dry_stderr = String::from_utf8_lossy(&dry_run.stderr);
    assert!(
        !dry_stderr.contains("--allow-non-lab"),
        "--dry-run must bypass --allow-non-lab guard; stderr:\n{dry_stderr}"
    );

    let real_write = ibcmd_rs_cmd()
        .args([
            "mssql-activate-staged-extension",
            "--platform-profile",
            "platform-8.3.27.2342",
            "--cluster-id",
            "00000000-0000-0000-0000-000000000001",
            "--infobase-id",
            "00000000-0000-0000-0000-000000000002",
            "--rac",
            "missing-rac-binary-for-test",
            "--ras-endpoint",
            "localhost:1545",
            "--server",
            "localhost",
            "--database",
            "non_lab_db",
            "--extension",
            "CleanExt",
            "--mode",
            "online",
        ])
        .output()
        .unwrap();
    assert!(
        !real_write.status.success(),
        "real activation without --allow-non-lab must fail"
    );
    let write_stderr = String::from_utf8_lossy(&real_write.stderr);
    assert!(
        write_stderr.contains("direct extension writes require explicit --allow-non-lab"),
        "expected --allow-non-lab refusal for real write; stderr:\n{write_stderr}"
    );
}
