//! Adopted owners and fields using the extension samples shared with ibcmd-edt.
use anyhow::Result;
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::{
    edt_codec::{decode_edt_mdo, encode_edt_mdo},
    xml_codec::{decode_metadata_xml, encode_metadata_xml},
};

const REGISTER: &[u8] = include_bytes!(
    "../../ibcmd-edt/tests/fixtures/extension-adoption/sparse-register/ProbeSparseHistory.mdo"
);
const ENUM: &[u8] =
    include_bytes!("../../ibcmd-edt/tests/fixtures/extension-adoption/adopted-enum/ProbeEnum.mdo");

fn round_trip(kind: ObjectKind, source: &[u8], profile: ProfileId) -> Result<(String, String)> {
    let object = decode_edt_mdo(source, kind, profile)?;
    let xml = encode_metadata_xml(&object, profile)?;
    let imported = decode_metadata_xml(xml.as_bytes(), kind, profile, true)?;
    let mdo = encode_edt_mdo(&imported, profile)?;
    let restored = decode_edt_mdo(mdo.as_bytes(), kind, profile)?;
    assert_eq!(encode_metadata_xml(&restored, profile)?, xml);
    Ok((xml, mdo))
}

#[test]
fn sparse_register_and_dimension() -> Result<()> {
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let (xml, mdo) = round_trip(ObjectKind::InformationRegister, REGISTER, profile)?;
        assert_eq!(xml.matches("<ObjectBelonging>Adopted").count(), 2);
        assert!(xml.contains("<v8:Length>50</v8:Length>"));
        assert!(!xml.contains("<TypeReductionMode>"));
        assert!(mdo.contains("mdclassExtension:InformationRegisterExtension"));
        assert!(mdo.contains("mdclassExtension:BasicFeatureExtension"));
        assert!(mdo.contains("<typeExtension>"));
        assert_eq!(mdo.matches(" extendedConfigurationObject=").count(), 2);
    }
    Ok(())
}

#[test]
fn adopted_enum_values_keep_synonym_and_binding() -> Result<()> {
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let (xml, mdo) = round_trip(ObjectKind::Enum, ENUM, profile)?;
        assert_eq!(xml.matches("<ObjectBelonging>Adopted").count(), 3);
        assert!(xml.contains("Second choice"));
        assert!(xml.contains("<xr:Property>ManagerModule</xr:Property>"));
        assert!(!xml.contains("<UseStandardCommands>"));
        assert!(xml.contains("Locally defined"));
        assert_eq!(mdo.matches(" extendedConfigurationObject=").count(), 3);
        assert_eq!(mdo.matches("<synonym>Extended</synonym>").count(), 2);
        assert_eq!(mdo.matches("mdclassExtension:MdObjectExtension").count(), 2);
        assert!(mdo.contains("<managerModule>Extended</managerModule>"));
    }
    Ok(())
}

#[test]
fn enum_value_requires_paired_controls_and_qualified_type() -> Result<()> {
    let text = std::str::from_utf8(ENUM)?;
    for invalid in [
        text.replace("<synonym>Extended</synonym>", ""),
        text.replace("MdObjectExtension", "EnumExtension"),
        text.replace(
            "http://g5.1c.ru/v8/dt/metadata/mdclass/extension",
            "urn:foreign-metadata",
        ),
        text.replace(
            "b4400000-0000-4000-8000-00000000000b",
            "e4400000-0000-4000-8000-00000000000b",
        ),
    ] {
        assert!(decode_edt_mdo(invalid.as_bytes(), ObjectKind::Enum, ProfileId::V8_3_27).is_err());
    }
    Ok(())
}
