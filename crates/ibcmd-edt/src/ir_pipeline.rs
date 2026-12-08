//! Strangler Fig convergence bridge between `ibcmd-edt` and the canonical
//! `ibcmd-format-schema` + `ibcmd-ir` codecs.
//!
//! Phase 3.1 establishes the profile boundary (`ProfileId <-> FormatVersion`),
//! schema-driven descriptor conversion (`Subsystem`, `Language`, `Catalog`,
//! `Configuration`), and dual-run byte-for-byte parity tests against the pinned
//! `morph1c` codec before incrementally migrating whole-project traffic off
//! `vendor/morph1c`.

use crate::EdtError;
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::edt_codec::{
    decode_edt_inline_entity, decode_edt_mdo, encode_edt_inline_entity_with_eol,
    encode_edt_mdo_with_eol,
};
use ibcmd_ir::xml_codec::{decode_metadata_xml, encode_metadata_xml};
use morph1c_core::version::FormatVersion;

/// Maps an explicit Designer XML dialect (`"2.20"`, `"2.21"`, `"2.22"`) to its
/// declarative [`ProfileId`].
#[allow(dead_code)]
pub(crate) fn profile_from_xml_dialect(dialect: &str) -> Result<ProfileId, EdtError> {
    match dialect {
        "2.20" => Ok(ProfileId::V8_3_27),
        "2.21" => Ok(ProfileId::V8_5_1),
        "2.22" => Ok(ProfileId::V8_5_4),
        other => Err(EdtError::new(format!("unsupported XML dialect {other}"))),
    }
}

/// Converts a pinned `morph1c_core::version::FormatVersion` at the codec
/// boundary into [`ProfileId`].
#[allow(dead_code)]
pub(crate) fn profile_from_format_version(version: FormatVersion) -> Result<ProfileId, EdtError> {
    match (version.major, version.minor) {
        (2, 20) => Ok(ProfileId::V8_3_27),
        (2, 21) => Ok(ProfileId::V8_5_1),
        (2, 22) => Ok(ProfileId::V8_5_4),
        (major, minor) => Err(EdtError::new(format!(
            "unsupported format version {major}.{minor}"
        ))),
    }
}

/// Converts a declarative [`ProfileId`] into `morph1c_core::version::FormatVersion`
/// for the remaining `morph1c_pipeline` calls during Strangler Fig migration.
#[allow(dead_code)]
pub(crate) fn format_version_from_profile(profile: ProfileId) -> FormatVersion {
    match profile {
        ProfileId::V8_3_27 => FormatVersion::new(2, 20),
        ProfileId::V8_5_1 => FormatVersion::new(2, 21),
        ProfileId::V8_5_4 => FormatVersion::new(2, 22),
    }
}

/// Converts one EDT `.mdo` metadata descriptor (`Subsystem`, `Catalog`, ...)
/// directly into Designer XML via `ibcmd-ir` + `ibcmd-format-schema`.
#[allow(dead_code)]
pub(crate) fn convert_edt_mdo_to_designer_xml(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<String, EdtError> {
    let ir = decode_edt_mdo(bytes, kind, profile).map_err(EdtError::source)?;
    encode_metadata_xml(&ir, profile).map_err(EdtError::source)
}

/// Converts one Designer XML metadata descriptor (`Subsystem`, `Catalog`, ...)
/// directly into EDT `.mdo` via `ibcmd-ir` + `ibcmd-format-schema`.
#[allow(dead_code)]
pub(crate) fn convert_designer_xml_to_edt_mdo(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<String, EdtError> {
    let ir = decode_metadata_xml(bytes, kind, profile, true).map_err(EdtError::source)?;
    encode_edt_mdo_with_eol(&ir, profile, "\r\n").map_err(EdtError::source)
}

/// Converts one Designer `Languages/<Name>.xml` descriptor directly into an
/// inline EDT `<languages uuid="...">` fragment via `ibcmd-ir`.
#[allow(dead_code)]
pub(crate) fn convert_language_xml_to_edt_inline(
    bytes: &[u8],
    profile: ProfileId,
) -> Result<String, EdtError> {
    let ir = decode_metadata_xml(bytes, ObjectKind::Language, profile, true)
        .map_err(EdtError::source)?;
    encode_edt_inline_entity_with_eol(&ir, profile, "languages", "  ", "\r\n")
        .map_err(EdtError::source)
}

/// Converts one inline EDT `<languages uuid="...">` fragment directly into a
/// Designer `Languages/<Name>.xml` descriptor via `ibcmd-ir`.
#[allow(dead_code)]
pub(crate) fn convert_language_edt_inline_to_xml(
    bytes: &[u8],
    profile: ProfileId,
) -> Result<String, EdtError> {
    let ir =
        decode_edt_inline_entity(bytes, ObjectKind::Language, profile).map_err(EdtError::source)?;
    encode_metadata_xml(&ir, profile).map_err(EdtError::source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ConversionOptions, Project, edt_to_xml, read_xml_source, xml_to_edt};
    use ibcmd_xml::source_tree::ReaderLimits;
    use std::path::PathBuf;

    fn fixture_dir(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
            .join("src")
    }

    #[test]
    fn profile_and_format_version_round_trip() {
        for (dialect, profile, (major, minor)) in [
            ("2.20", ProfileId::V8_3_27, (2, 20)),
            ("2.21", ProfileId::V8_5_1, (2, 21)),
            ("2.22", ProfileId::V8_5_4, (2, 22)),
        ] {
            assert_eq!(profile_from_xml_dialect(dialect).unwrap(), profile);
            let fv = format_version_from_profile(profile);
            assert_eq!((fv.major, fv.minor), (major, minor));
            assert_eq!(profile_from_format_version(fv).unwrap(), profile);
        }
        assert!(profile_from_xml_dialect("2.19").is_err());
    }

    #[test]
    fn subsystem_and_language_match_morph1c_byte_for_byte_on_fixture() {
        let src = fixture_dir("subsystem-ci");
        let xml_tree = read_xml_source(&src, ReaderLimits::default()).unwrap();

        let options = ConversionOptions {
            edt_version: "2025.2.3".to_owned(),
            xml_dialect: "2.21".to_owned(),
            runtime_version: Some("8.5.1".to_owned()),
        };
        let profile = ProfileId::V8_5_1;
        let edt_conv = xml_to_edt(&xml_tree, &options).unwrap();

        // 1. Subsystem: Designer XML -> EDT .mdo matches morph1c byte-for-byte.
        let sub_xml = xml_tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "Subsystems/ПодсистемаКИ.xml")
            .expect("fixture Subsystem XML");
        let sub_mdo_morph = edt_conv
            .tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "src/Subsystems/ПодсистемаКИ/ПодсистемаКИ.mdo")
            .expect("morph1c Subsystem.mdo");
        let sub_mdo_ir =
            convert_designer_xml_to_edt_mdo(sub_xml.bytes(), ObjectKind::Subsystem, profile)
                .unwrap();
        assert_eq!(
            sub_mdo_ir.as_bytes(),
            sub_mdo_morph.bytes(),
            "Subsystem.mdo mismatch for dialect 2.21"
        );

        // 2. Subsystem: EDT .mdo -> Designer XML matches morph1c byte-for-byte.
        let edt_project = Project::from_tree(edt_conv.tree.clone()).unwrap();
        let xml_roundtrip = edt_to_xml(&edt_project, &options).unwrap();
        let sub_xml_morph = xml_roundtrip
            .tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "Subsystems/ПодсистемаКИ.xml")
            .expect("morph1c roundtrip Subsystem XML");
        let sub_xml_ir =
            convert_edt_mdo_to_designer_xml(sub_mdo_morph.bytes(), ObjectKind::Subsystem, profile)
                .unwrap();
        let sub_xml_morph_text = std::str::from_utf8(sub_xml_morph.bytes()).unwrap();
        assert_eq!(
            sub_xml_ir.trim_end_matches("\r\n"),
            sub_xml_morph_text.trim_end_matches("\r\n"),
            "Subsystem Designer XML mismatch for dialect 2.21"
        );

        // 3. Language: Designer XML -> inline EDT <languages> -> Designer XML round-trips
        //    and matches the <languages> block emitted by morph1c inside Configuration.mdo.
        let lang_xml = xml_tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "Languages/Русский.xml")
            .expect("fixture Language XML");
        let cfg_mdo_morph = edt_conv
            .tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "src/Configuration/Configuration.mdo")
            .expect("morph1c Configuration.mdo");
        let lang_edt_ir = convert_language_xml_to_edt_inline(lang_xml.bytes(), profile).unwrap();
        let cfg_mdo_text = std::str::from_utf8(cfg_mdo_morph.bytes()).unwrap();
        assert!(
            cfg_mdo_text.contains(&lang_edt_ir),
            "Configuration.mdo did not contain exact ibcmd-ir <languages> block:\nIR:\n{lang_edt_ir}\nMDO:\n{cfg_mdo_text}"
        );
        let lang_xml_roundtrip =
            convert_language_edt_inline_to_xml(lang_edt_ir.as_bytes(), profile).unwrap();
        let lang_xml_morph = xml_roundtrip
            .tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "Languages/Русский.xml")
            .expect("morph1c roundtrip Language XML");
        let lang_xml_morph_text = std::str::from_utf8(lang_xml_morph.bytes()).unwrap();
        assert_eq!(
            lang_xml_roundtrip.trim_end_matches("\r\n"),
            lang_xml_morph_text.trim_end_matches("\r\n"),
            "Language Designer XML mismatch for dialect 2.21"
        );

        // 4. Multi-profile scalability: the exact same EDT .mdo & <languages>
        //    round-trip cleanly across V8_3_27 (2.20), V8_5_1 (2.21), and V8_5_4 (2.22).
        for target in [ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4] {
            let xml_out = convert_edt_mdo_to_designer_xml(
                sub_mdo_morph.bytes(),
                ObjectKind::Subsystem,
                target,
            )
            .unwrap();
            assert!(xml_out.contains(&format!("version=\"{}\"", target.xml_version())));
            let mdo_back =
                convert_designer_xml_to_edt_mdo(xml_out.as_bytes(), ObjectKind::Subsystem, target)
                    .unwrap();
            assert_eq!(mdo_back.as_bytes(), sub_mdo_morph.bytes());

            let lang_out =
                convert_language_edt_inline_to_xml(lang_edt_ir.as_bytes(), target).unwrap();
            assert!(lang_out.contains(&format!("version=\"{}\"", target.xml_version())));
            let lang_back =
                convert_language_xml_to_edt_inline(lang_out.as_bytes(), target).unwrap();
            assert_eq!(lang_back, lang_edt_ir);
        }
    }

    #[test]
    fn role_and_common_module_round_trip_across_profiles_and_brace() {
        use ibcmd_format_schema::ResolvedSchema;
        use ibcmd_ir::brace_codec::{decode_tuple, encode_tuple};
        use ibcmd_ir::ir::MapResolver;

        let role_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.21">
	<Role uuid="11111111-2222-3333-4444-555555555555">
		<Properties>
			<Name>Operator</Name>
			<Synonym>
				<v8:item>
					<v8:lang>ru</v8:lang>
					<v8:content>Оператор</v8:content>
				</v8:item>
			</Synonym>
			<Comment/>
		</Properties>
	</Role>
</MetaDataObject>"#;

        let cm_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.21">
	<CommonModule uuid="aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee">
		<Properties>
			<Name>SharedServer</Name>
			<Synonym>
				<v8:item>
					<v8:lang>ru</v8:lang>
					<v8:content>Общий сервер</v8:content>
				</v8:item>
			</Synonym>
			<Comment/>
			<Global>false</Global>
			<ClientManagedApplication>false</ClientManagedApplication>
			<Server>true</Server>
			<ExternalConnection>false</ExternalConnection>
			<ClientOrdinaryApplication>false</ClientOrdinaryApplication>
			<ServerCall>true</ServerCall>
			<Privileged>true</Privileged>
			<ReturnValuesReuse>DuringSession</ReturnValuesReuse>
		</Properties>
	</CommonModule>
</MetaDataObject>"#;

        let resolver = MapResolver::default();
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4] {
            // Role: Designer XML -> EDT .mdo -> Designer XML -> Brace -> IR
            let role_mdo =
                convert_designer_xml_to_edt_mdo(role_xml.as_bytes(), ObjectKind::Role, profile)
                    .unwrap();
            assert!(role_mdo.contains("<mdclass:Role"));
            assert!(role_mdo.contains("<name>Operator</name>"));
            let role_xml_back =
                convert_edt_mdo_to_designer_xml(role_mdo.as_bytes(), ObjectKind::Role, profile)
                    .unwrap();
            assert!(role_xml_back.contains(&format!("version=\"{}\"", profile.xml_version())));
            let role_ir =
                decode_metadata_xml(role_xml_back.as_bytes(), ObjectKind::Role, profile, true)
                    .unwrap();
            let role_schema = ResolvedSchema::resolve(ObjectKind::Role, profile);
            let role_brace = encode_tuple(&role_ir, &role_schema, &resolver).unwrap();
            let role_from_brace = decode_tuple(&role_brace, &role_schema, &resolver).unwrap();
            assert_eq!(role_from_brace.uuid, role_ir.uuid);
            assert_eq!(role_from_brace.fields, role_ir.fields);

            // CommonModule: Designer XML -> EDT .mdo -> Designer XML -> Brace -> IR
            let cm_mdo = convert_designer_xml_to_edt_mdo(
                cm_xml.as_bytes(),
                ObjectKind::CommonModule,
                profile,
            )
            .unwrap();
            assert!(cm_mdo.contains("<mdclass:CommonModule"));
            assert!(cm_mdo.contains("<server>true</server>"));
            assert!(cm_mdo.contains("<serverCall>true</serverCall>"));
            assert!(cm_mdo.contains("<privileged>true</privileged>"));
            assert!(cm_mdo.contains("<returnValuesReuse>DuringSession</returnValuesReuse>"));
            let cm_xml_back = convert_edt_mdo_to_designer_xml(
                cm_mdo.as_bytes(),
                ObjectKind::CommonModule,
                profile,
            )
            .unwrap();
            assert!(cm_xml_back.contains(&format!("version=\"{}\"", profile.xml_version())));
            let cm_ir = decode_metadata_xml(
                cm_xml_back.as_bytes(),
                ObjectKind::CommonModule,
                profile,
                true,
            )
            .unwrap();
            let cm_schema = ResolvedSchema::resolve(ObjectKind::CommonModule, profile);
            let cm_brace = encode_tuple(&cm_ir, &cm_schema, &resolver).unwrap();
            let cm_from_brace = decode_tuple(&cm_brace, &cm_schema, &resolver).unwrap();
            assert_eq!(cm_from_brace.uuid, cm_ir.uuid);
            assert_eq!(cm_from_brace.fields, cm_ir.fields);
        }
    }
}
