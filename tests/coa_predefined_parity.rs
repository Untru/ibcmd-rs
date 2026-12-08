//! Bidirectional `ChartOfAccounts/*/Ext/Predefined.xml` (`*.9`) parity tests
//! for 8.3.27 (XML 2.20) and 8.5.1 (XML 2.21) (Refs #932, #935).

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::read::GzDecoder;

use crate::common;

fn fixtures_root() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1c-fixtures");
    assert!(
        root.join("corpus-index.json").is_file(),
        "1c-fixtures is missing; run git submodule update --init --recursive"
    );
    root
}

fn file_ib_fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase")
}

fn decode_base64(source: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let (mut buffer, mut bits) = (0_u32, 0_u8);
    for &byte in source {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => panic!("invalid Base64 byte 0x{byte:02x}"),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xff) as u8);
            buffer &= (1_u32 << bits) - 1;
        }
    }
    output
}

fn ibcmd_rs() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
}

fn write_utf8_bom_crlf(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let normalized = content.replace("\r\n", "\n").replace('\n', "\r\n");
    let mut bytes = Vec::with_capacity(3 + normalized.len());
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(normalized.as_bytes());
    fs::write(path, bytes).unwrap();
}

#[test]
fn cf_export_legacy_coa_predefined_matches_native_8327_and_851() {
    let scratch = common::temp_dir("coa-predefined-cf-export");
    fs::create_dir_all(&*scratch).unwrap();

    for platform in ["8.3.27.2214", "8.5.1.1529"] {
        let set_dir = fixtures_root()
            .join("coverage")
            .join(platform)
            .join("corpus-legacy-compat81-configuration");
        let cf_path = scratch.join(format!("legacy-{platform}.cf"));
        fs::write(
            &cf_path,
            decode_base64(&fs::read(set_dir.join("configuration.cf.b64")).unwrap()),
        )
        .unwrap();

        let out_dir = scratch.join(format!("out-{platform}"));
        let export = ibcmd_rs()
            .args(["cf", "export", &format!("--platform={platform}")])
            .arg(&cf_path)
            .arg(&out_dir)
            .output()
            .unwrap();
        let exported = out_dir.join("ChartsOfAccounts/CovLegacyCoa/Ext/Predefined.xml");
        assert!(
            exported.is_file(),
            "{platform}: missing {}\nstdout:\n{}\nstderr:\n{}",
            exported.display(),
            String::from_utf8_lossy(&export.stdout),
            String::from_utf8_lossy(&export.stderr),
        );
        let native = set_dir.join("native/ChartsOfAccounts/CovLegacyCoa/Ext/Predefined.xml");
        assert_eq!(
            fs::read(&exported).unwrap(),
            fs::read(&native).unwrap(),
            "{platform}: ChartsOfAccounts/CovLegacyCoa/Ext/Predefined.xml must match native byte-for-byte"
        );
    }
}

#[test]
fn file_infobase_export_legacy_coa_predefined_matches_native() {
    let scratch = common::temp_dir("coa-predefined-file-ib");
    let gz_path = file_ib_fixtures_root().join("compat81-mixed-case.1CD.gz");
    assert!(gz_path.is_file(), "missing {}", gz_path.display());

    let ib_dir = scratch.join("ib");
    fs::create_dir_all(&ib_dir).unwrap();
    let mut decoder = GzDecoder::new(fs::File::open(&gz_path).unwrap());
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw).unwrap();
    fs::write(ib_dir.join("1Cv8.1CD"), &raw).unwrap();

    let out_xml = scratch.join("out-xml");
    let export = ibcmd_rs()
        .args([
            "infobase",
            "config",
            "export",
            &format!("--db-path={}", ib_dir.display()),
            "--platform=8.3.27.2214",
        ])
        .arg(&out_xml)
        .output()
        .unwrap();

    let exported = out_xml.join("ChartsOfAccounts/CovLegacyCoa/Ext/Predefined.xml");
    assert!(
        exported.is_file(),
        "missing {}\nstdout:\n{}\nstderr:\n{}",
        exported.display(),
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr),
    );
    let native = file_ib_fixtures_root()
        .join("compat81-mixed-case-xml/ChartsOfAccounts/CovLegacyCoa/Ext/Predefined.xml");
    assert_eq!(
        fs::read(&exported).unwrap(),
        fs::read(&native).unwrap(),
        "file infobase ChartsOfAccounts/CovLegacyCoa/Ext/Predefined.xml must match native byte-for-byte"
    );
}

fn build_coa_roundtrip_source(source_dir: &Path, base_fixture: &str, xml_version: &str) {
    let pal_ns = if xml_version == "2.21" {
        r#" xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette""#
    } else {
        ""
    };
    let base_dir = file_ib_fixtures_root().join(base_fixture);
    fs::create_dir_all(source_dir.join("Languages")).unwrap();
    fs::copy(
        base_dir.join("Languages/Русский.xml"),
        source_dir.join("Languages/Русский.xml"),
    )
    .unwrap();

    let config_xml = fs::read_to_string(base_dir.join("Configuration.xml")).unwrap();
    let injected = config_xml.replacen(
        "\t\t\t<Language>Русский</Language>",
        "\t\t\t<Language>Русский</Language>\r\n\
\t\t\t<ChartOfCharacteristicTypes>DimKinds</ChartOfCharacteristicTypes>\r\n\
\t\t\t<ChartOfAccounts>CoaNoExt</ChartOfAccounts>\r\n\
\t\t\t<ChartOfAccounts>CoaFull</ChartOfAccounts>\r\n\
\t\t\t<ChartOfAccounts>CoaExtNoDimFlags</ChartOfAccounts>",
        1,
    );
    assert_ne!(injected, config_xml, "failed to inject ChildObjects");
    fs::write(source_dir.join("Configuration.xml"), injected).unwrap();

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfCharacteristicTypes/DimKinds.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform"{pal_ns} xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{xml_version}">
	<ChartOfCharacteristicTypes uuid="30000000-0000-4000-8000-000000000001">
		<InternalInfo>
			<xr:GeneratedType name="ChartOfCharacteristicTypesObject.DimKinds" category="Object">
				<xr:TypeId>30000000-0000-4000-8000-000000000002</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-000000000003</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfCharacteristicTypesRef.DimKinds" category="Ref">
				<xr:TypeId>30000000-0000-4000-8000-000000000004</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-000000000005</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfCharacteristicTypesSelection.DimKinds" category="Selection">
				<xr:TypeId>30000000-0000-4000-8000-000000000006</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-000000000007</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfCharacteristicTypesList.DimKinds" category="List">
				<xr:TypeId>30000000-0000-4000-8000-000000000008</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-000000000009</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="Characteristic.DimKinds" category="Characteristic">
				<xr:TypeId>30000000-0000-4000-8000-00000000000a</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-00000000000b</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfCharacteristicTypesManager.DimKinds" category="Manager">
				<xr:TypeId>30000000-0000-4000-8000-00000000000c</xr:TypeId>
				<xr:ValueId>30000000-0000-4000-8000-00000000000d</xr:ValueId>
			</xr:GeneratedType>
		</InternalInfo>
		<Properties>
			<Name>DimKinds</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<CharacteristicExtValues/>
			<Type>
				<v8:Type>xs:string</v8:Type>
				<v8:StringQualifiers>
					<v8:Length>50</v8:Length>
					<v8:AllowedLength>Variable</v8:AllowedLength>
				</v8:StringQualifiers>
			</Type>
			<Hierarchical>false</Hierarchical>
			<FoldersOnTop>true</FoldersOnTop>
			<CodeLength>9</CodeLength>
			<CodeAllowedLength>Variable</CodeAllowedLength>
			<DescriptionLength>25</DescriptionLength>
			<CodeSeries>WholeCharacteristicKind</CodeSeries>
			<CheckUnique>true</CheckUnique>
			<Autonumbering>true</Autonumbering>
			<DefaultPresentation>AsDescription</DefaultPresentation>
			<Characteristics/>
			<PredefinedDataUpdate>Auto</PredefinedDataUpdate>
			<EditType>InDialog</EditType>
			<QuickChoice>false</QuickChoice>
			<ChoiceMode>BothWays</ChoiceMode>
			<InputByString>
				<xr:Field>ChartOfCharacteristicTypes.DimKinds.StandardAttribute.Description</xr:Field>
				<xr:Field>ChartOfCharacteristicTypes.DimKinds.StandardAttribute.Code</xr:Field>
			</InputByString>
			<CreateOnInput>DontUse</CreateOnInput>
			<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>
			<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>
			<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>
			<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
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
			<BasedOn/>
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
	</ChartOfCharacteristicTypes>
</MetaDataObject>"#
        ),
    );

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfCharacteristicTypes/DimKinds/Ext/Predefined.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<PredefinedData xmlns="http://v8.1c.ru/8.3/xcf/predef" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="PlanOfCharacteristicKindPredefinedItems" version="{xml_version}">
	<Item id="31000000-0000-4000-8000-000000000001">
		<Name>Party</Name>
		<Code>0001</Code>
		<Description>Party</Description>
		<Type>
			<v8:Type>xs:string</v8:Type>
			<v8:StringQualifiers>
				<v8:Length>50</v8:Length>
				<v8:AllowedLength>Variable</v8:AllowedLength>
			</v8:StringQualifiers>
		</Type>
		<IsFolder>false</IsFolder>
	</Item>
</PredefinedData>"#
        ),
    );

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfAccounts/CoaNoExt.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform"{pal_ns} xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{xml_version}">
	<ChartOfAccounts uuid="40000000-0000-4000-8000-000000000001">
		<InternalInfo>
			<xr:GeneratedType name="ChartOfAccountsObject.CoaNoExt" category="Object">
				<xr:TypeId>40000000-0000-4000-8000-000000000002</xr:TypeId>
				<xr:ValueId>40000000-0000-4000-8000-000000000003</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsRef.CoaNoExt" category="Ref">
				<xr:TypeId>40000000-0000-4000-8000-000000000004</xr:TypeId>
				<xr:ValueId>40000000-0000-4000-8000-000000000005</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsSelection.CoaNoExt" category="Selection">
				<xr:TypeId>40000000-0000-4000-8000-000000000006</xr:TypeId>
				<xr:ValueId>40000000-0000-4000-8000-000000000007</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsList.CoaNoExt" category="List">
				<xr:TypeId>40000000-0000-4000-8000-000000000008</xr:TypeId>
				<xr:ValueId>40000000-0000-4000-8000-000000000009</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsManager.CoaNoExt" category="Manager">
				<xr:TypeId>40000000-0000-4000-8000-00000000000a</xr:TypeId>
				<xr:ValueId>40000000-0000-4000-8000-00000000000b</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsExtDimensionTypes.CoaNoExt" category="ExtDimensionTypes">
				<xr:TypeId>40000000-0000-4000-8000-00000000000c</xr:TypeId>
				<xr:ValueId>40000000-0000-4000-8000-00000000000d</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsExtDimensionTypesRow.CoaNoExt" category="ExtDimensionTypesRow">
				<xr:TypeId>40000000-0000-4000-8000-00000000000e</xr:TypeId>
				<xr:ValueId>40000000-0000-4000-8000-00000000000f</xr:ValueId>
			</xr:GeneratedType>
		</InternalInfo>
		<Properties>
			<Name>CoaNoExt</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<BasedOn/>
			<ExtDimensionTypes/>
			<MaxExtDimensionCount>0</MaxExtDimensionCount>
			<CodeMask/>
			<CodeLength>9</CodeLength>
			<DescriptionLength>25</DescriptionLength>
			<CodeSeries>WholeChartOfAccounts</CodeSeries>
			<CheckUnique>true</CheckUnique>
			<DefaultPresentation>AsCode</DefaultPresentation>
			<Characteristics/>
			<PredefinedDataUpdate>Auto</PredefinedDataUpdate>
			<EditType>InDialog</EditType>
			<QuickChoice>false</QuickChoice>
			<ChoiceMode>BothWays</ChoiceMode>
			<InputByString>
				<xr:Field>ChartOfAccounts.CoaNoExt.StandardAttribute.Description</xr:Field>
				<xr:Field>ChartOfAccounts.CoaNoExt.StandardAttribute.Code</xr:Field>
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
			<AutoOrderByCode>false</AutoOrderByCode>
			<OrderLength>0</OrderLength>
			<DataLockFields/>
			<DataLockControlMode>Managed</DataLockControlMode>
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
</MetaDataObject>"#
        ),
    );

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfAccounts/CoaNoExt/Ext/Predefined.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<PredefinedData xmlns="http://v8.1c.ru/8.3/xcf/predef" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="ChartOfAccountsPredefinedItems" version="{xml_version}">
	<Item id="41000000-0000-4000-8000-000000000001">
		<Name>Cash</Name>
		<Code>50</Code>
		<Description>Cash</Description>
		<AccountType>Active</AccountType>
		<OffBalance>false</OffBalance>
		<Order/>
		<AccountingFlags/>
	</Item>
</PredefinedData>"#
        ),
    );

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfAccounts/CoaFull.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform"{pal_ns} xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{xml_version}">
	<ChartOfAccounts uuid="50000000-0000-4000-8000-000000000001">
		<InternalInfo>
			<xr:GeneratedType name="ChartOfAccountsObject.CoaFull" category="Object">
				<xr:TypeId>50000000-0000-4000-8000-000000000002</xr:TypeId>
				<xr:ValueId>50000000-0000-4000-8000-000000000003</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsRef.CoaFull" category="Ref">
				<xr:TypeId>50000000-0000-4000-8000-000000000004</xr:TypeId>
				<xr:ValueId>50000000-0000-4000-8000-000000000005</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsSelection.CoaFull" category="Selection">
				<xr:TypeId>50000000-0000-4000-8000-000000000006</xr:TypeId>
				<xr:ValueId>50000000-0000-4000-8000-000000000007</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsList.CoaFull" category="List">
				<xr:TypeId>50000000-0000-4000-8000-000000000008</xr:TypeId>
				<xr:ValueId>50000000-0000-4000-8000-000000000009</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsManager.CoaFull" category="Manager">
				<xr:TypeId>50000000-0000-4000-8000-00000000000a</xr:TypeId>
				<xr:ValueId>50000000-0000-4000-8000-00000000000b</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsExtDimensionTypes.CoaFull" category="ExtDimensionTypes">
				<xr:TypeId>50000000-0000-4000-8000-00000000000c</xr:TypeId>
				<xr:ValueId>50000000-0000-4000-8000-00000000000d</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsExtDimensionTypesRow.CoaFull" category="ExtDimensionTypesRow">
				<xr:TypeId>50000000-0000-4000-8000-00000000000e</xr:TypeId>
				<xr:ValueId>50000000-0000-4000-8000-00000000000f</xr:ValueId>
			</xr:GeneratedType>
		</InternalInfo>
		<Properties>
			<Name>CoaFull</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<BasedOn/>
			<ExtDimensionTypes>ChartOfCharacteristicTypes.DimKinds</ExtDimensionTypes>
			<MaxExtDimensionCount>3</MaxExtDimensionCount>
			<CodeMask/>
			<CodeLength>9</CodeLength>
			<DescriptionLength>25</DescriptionLength>
			<CodeSeries>WholeChartOfAccounts</CodeSeries>
			<CheckUnique>true</CheckUnique>
			<DefaultPresentation>AsCode</DefaultPresentation>
			<Characteristics/>
			<PredefinedDataUpdate>Auto</PredefinedDataUpdate>
			<EditType>InDialog</EditType>
			<QuickChoice>false</QuickChoice>
			<ChoiceMode>BothWays</ChoiceMode>
			<InputByString>
				<xr:Field>ChartOfAccounts.CoaFull.StandardAttribute.Description</xr:Field>
				<xr:Field>ChartOfAccounts.CoaFull.StandardAttribute.Code</xr:Field>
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
			<AutoOrderByCode>false</AutoOrderByCode>
			<OrderLength>5</OrderLength>
			<DataLockFields/>
			<DataLockControlMode>Managed</DataLockControlMode>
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
		<ChildObjects>
			<AccountingFlag uuid="51000000-0000-4000-8000-000000000001">
				<Properties>
					<Name>Currency</Name>
					<Synonym/>
					<Comment/>
					<Type>
						<v8:Type>xs:boolean</v8:Type>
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
					<FillValue xsi:nil="true"/>
					<FillChecking>DontCheck</FillChecking>
					<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>
					<ChoiceParameterLinks/>
					<ChoiceParameters/>
					<QuickChoice>Auto</QuickChoice>
					<CreateOnInput>Auto</CreateOnInput>
					<ChoiceForm/>
					<LinkByType/>
					<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
					<DataHistory>Use</DataHistory>
				</Properties>
			</AccountingFlag>
			<ExtDimensionAccountingFlag uuid="52000000-0000-4000-8000-000000000001">
				<Properties>
					<Name>Quantitative</Name>
					<Synonym/>
					<Comment/>
					<Type>
						<v8:Type>xs:boolean</v8:Type>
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
					<FillValue xsi:nil="true"/>
					<FillChecking>DontCheck</FillChecking>
					<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>
					<ChoiceParameterLinks/>
					<ChoiceParameters/>
					<QuickChoice>Auto</QuickChoice>
					<CreateOnInput>Auto</CreateOnInput>
					<ChoiceForm/>
					<LinkByType/>
					<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
					<DataHistory>Use</DataHistory>
				</Properties>
			</ExtDimensionAccountingFlag>
		</ChildObjects>
	</ChartOfAccounts>
</MetaDataObject>"#
        ),
    );

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfAccounts/CoaFull/Ext/Predefined.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<PredefinedData xmlns="http://v8.1c.ru/8.3/xcf/predef" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="ChartOfAccountsPredefinedItems" version="{xml_version}">
	<Item id="53000000-0000-4000-8000-000000000001">
		<Name>Receivables</Name>
		<Code>62</Code>
		<Description>Receivables</Description>
		<AccountType>ActivePassive</AccountType>
		<OffBalance>false</OffBalance>
		<Order>00062</Order>
		<AccountingFlags>
			<Flag ref="ChartOfAccounts.CoaFull.AccountingFlag.Currency">true</Flag>
		</AccountingFlags>
		<ExtDimensionTypes>
			<ExtDimensionType name="ChartOfCharacteristicTypes.DimKinds.Party">
				<Turnover>true</Turnover>
				<AccountingFlags>
					<Flag ref="ChartOfAccounts.CoaFull.ExtDimensionAccountingFlag.Quantitative">true</Flag>
				</AccountingFlags>
			</ExtDimensionType>
		</ExtDimensionTypes>
		<ChildItems>
			<Item id="53000000-0000-4000-8000-000000000002">
				<Name>ReceivablesSub</Name>
				<Code>62.01</Code>
				<Description>Receivables Sub</Description>
				<AccountType>Passive</AccountType>
				<OffBalance>true</OffBalance>
				<Order/>
				<AccountingFlags>
					<Flag ref="ChartOfAccounts.CoaFull.AccountingFlag.Currency">false</Flag>
				</AccountingFlags>
				<ExtDimensionTypes/>
			</Item>
		</ChildItems>
	</Item>
</PredefinedData>"#
        ),
    );

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfAccounts/CoaExtNoDimFlags.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform"{pal_ns} xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{xml_version}">
	<ChartOfAccounts uuid="60000000-0000-4000-8000-000000000001">
		<InternalInfo>
			<xr:GeneratedType name="ChartOfAccountsObject.CoaExtNoDimFlags" category="Object">
				<xr:TypeId>60000000-0000-4000-8000-000000000002</xr:TypeId>
				<xr:ValueId>60000000-0000-4000-8000-000000000003</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsRef.CoaExtNoDimFlags" category="Ref">
				<xr:TypeId>60000000-0000-4000-8000-000000000004</xr:TypeId>
				<xr:ValueId>60000000-0000-4000-8000-000000000005</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsSelection.CoaExtNoDimFlags" category="Selection">
				<xr:TypeId>60000000-0000-4000-8000-000000000006</xr:TypeId>
				<xr:ValueId>60000000-0000-4000-8000-000000000007</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsList.CoaExtNoDimFlags" category="List">
				<xr:TypeId>60000000-0000-4000-8000-000000000008</xr:TypeId>
				<xr:ValueId>60000000-0000-4000-8000-000000000009</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsManager.CoaExtNoDimFlags" category="Manager">
				<xr:TypeId>60000000-0000-4000-8000-00000000000a</xr:TypeId>
				<xr:ValueId>60000000-0000-4000-8000-00000000000b</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsExtDimensionTypes.CoaExtNoDimFlags" category="ExtDimensionTypes">
				<xr:TypeId>60000000-0000-4000-8000-00000000000c</xr:TypeId>
				<xr:ValueId>60000000-0000-4000-8000-00000000000d</xr:ValueId>
			</xr:GeneratedType>
			<xr:GeneratedType name="ChartOfAccountsExtDimensionTypesRow.CoaExtNoDimFlags" category="ExtDimensionTypesRow">
				<xr:TypeId>60000000-0000-4000-8000-00000000000e</xr:TypeId>
				<xr:ValueId>60000000-0000-4000-8000-00000000000f</xr:ValueId>
			</xr:GeneratedType>
		</InternalInfo>
		<Properties>
			<Name>CoaExtNoDimFlags</Name>
			<Synonym/>
			<Comment/>
			<UseStandardCommands>true</UseStandardCommands>
			<IncludeHelpInContents>false</IncludeHelpInContents>
			<BasedOn/>
			<ExtDimensionTypes>ChartOfCharacteristicTypes.DimKinds</ExtDimensionTypes>
			<MaxExtDimensionCount>1</MaxExtDimensionCount>
			<CodeMask/>
			<CodeLength>9</CodeLength>
			<DescriptionLength>25</DescriptionLength>
			<CodeSeries>WholeChartOfAccounts</CodeSeries>
			<CheckUnique>true</CheckUnique>
			<DefaultPresentation>AsCode</DefaultPresentation>
			<Characteristics/>
			<PredefinedDataUpdate>Auto</PredefinedDataUpdate>
			<EditType>InDialog</EditType>
			<QuickChoice>false</QuickChoice>
			<ChoiceMode>BothWays</ChoiceMode>
			<InputByString>
				<xr:Field>ChartOfAccounts.CoaExtNoDimFlags.StandardAttribute.Description</xr:Field>
				<xr:Field>ChartOfAccounts.CoaExtNoDimFlags.StandardAttribute.Code</xr:Field>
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
			<AutoOrderByCode>false</AutoOrderByCode>
			<OrderLength>0</OrderLength>
			<DataLockFields/>
			<DataLockControlMode>Managed</DataLockControlMode>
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
</MetaDataObject>"#
        ),
    );

    write_utf8_bom_crlf(
        &source_dir.join("ChartsOfAccounts/CoaExtNoDimFlags/Ext/Predefined.xml"),
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<PredefinedData xmlns="http://v8.1c.ru/8.3/xcf/predef" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="ChartOfAccountsPredefinedItems" version="{xml_version}">
	<Item id="63000000-0000-4000-8000-000000000001">
		<Name>SimpleDim</Name>
		<Code>70</Code>
		<Description>SimpleDim</Description>
		<AccountType>Active</AccountType>
		<OffBalance>false</OffBalance>
		<Order/>
		<AccountingFlags/>
		<ExtDimensionTypes>
			<ExtDimensionType name="ChartOfCharacteristicTypes.DimKinds.Party">
				<Turnover>false</Turnover>
				<AccountingFlags/>
			</ExtDimensionType>
		</ExtDimensionTypes>
	</Item>
</PredefinedData>"#
        ),
    );
}

#[test]
fn coa_predefined_bidirectional_roundtrip_8327_and_851() {
    let scratch = common::temp_dir("coa-predefined-roundtrip");
    fs::create_dir_all(&*scratch).unwrap();

    for (platform, xml_version, base_fixture) in [
        ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
        ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
    ] {
        let source_dir = scratch.join(format!("src-{platform}"));
        build_coa_roundtrip_source(&source_dir, base_fixture, xml_version);

        for mode in ["import-out", "bootstrap-base-free"] {
            let cf_path = scratch.join(format!("{platform}-{mode}.cf"));
            let compile = match mode {
                "import-out" => ibcmd_rs()
                    .args([
                        "infobase",
                        "config",
                        "import",
                        &format!("--out={}", cf_path.display()),
                        &format!("--platform={platform}"),
                    ])
                    .arg(&source_dir)
                    .env("PATH", "")
                    .output()
                    .unwrap(),
                "bootstrap-base-free" => ibcmd_rs()
                    .args([
                        "cf",
                        "bootstrap",
                        "--base-free",
                        &format!("--platform={platform}"),
                    ])
                    .arg(&source_dir)
                    .arg(&cf_path)
                    .env("PATH", "")
                    .output()
                    .unwrap(),
                _ => unreachable!(),
            };
            assert!(
                compile.status.success(),
                "{platform} ({mode}) compile failed:\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&compile.stdout),
                String::from_utf8_lossy(&compile.stderr),
            );

            let export_dir = scratch.join(format!("export-{platform}-{mode}"));
            let export = ibcmd_rs()
                .args(["cf", "export", &format!("--platform={platform}")])
                .arg(&cf_path)
                .arg(&export_dir)
                .env("PATH", "")
                .output()
                .unwrap();
            assert!(
                export.status.success(),
                "{platform} ({mode}) export failed:\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&export.stdout),
                String::from_utf8_lossy(&export.stderr),
            );

            for chart in ["CoaNoExt", "CoaFull", "CoaExtNoDimFlags"] {
                let rel = format!("ChartsOfAccounts/{chart}/Ext/Predefined.xml");
                assert_eq!(
                    fs::read(export_dir.join(&rel)).unwrap(),
                    fs::read(source_dir.join(&rel)).unwrap(),
                    "{platform} ({mode}): {rel} must round-trip byte-for-byte"
                );
            }
        }
    }
}
