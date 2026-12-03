//! Pure construction of the measured default extension descriptor graph.
//!
//! This produces descriptors only. It does not authorize creation of an
//! active registry or a CAS publication: those require a separately admitted
//! unsigned manifest and classified backend generation semantics.

use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use anyhow::{Result, ensure};
use ibcmd_schema::extension_registry::{
    ExtensionCreationDefaults as D, ExtensionCreationProfile, ExtensionCreationPurpose,
    SqlExtensionStorageLayout,
};
use uuid::{Uuid, Variant};

use super::{
    DescriptorContext, ObjectXml,
    brace::serialize_row,
    root::{self, ConfigurationShape},
    xml::MetadataXml,
};

/// The ten independent identities native creation puts in its default root
/// and role. The language is a hidden reference, not a separate Language
/// descriptor or a borrowed ID from a different infobase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedExtensionIdentities {
    pub configuration: Uuid,
    pub contained: [Uuid; 7],
    pub role: Uuid,
    pub default_language: Uuid,
}

impl CreatedExtensionIdentities {
    pub fn fresh() -> Self {
        Self {
            configuration: Uuid::new_v4(),
            contained: std::array::from_fn(|_| Uuid::new_v4()),
            role: Uuid::new_v4(),
            default_language: Uuid::new_v4(),
        }
    }

    fn validate(&self) -> Result<()> {
        let all = std::iter::once(self.configuration)
            .chain(self.contained)
            .chain([self.role, self.default_language]);
        let mut seen = BTreeSet::new();
        for uuid in all {
            ensure!(
                uuid.get_version_num() == 4 && uuid.get_variant() == Variant::RFC4122,
                "default extension requires independent v4 identities"
            );
            ensure!(seen.insert(uuid), "duplicate default extension identity");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedExtensionDescriptors {
    pub configuration_id: Uuid,
    pub configuration: Vec<u8>,
    pub role_id: Uuid,
    pub role: Vec<u8>,
}

/// Generate a measured ru_RU empty-extension root and default role from a
/// closed in-memory graph. No directory, database, platform or opaque manifest
/// descriptor is opened or synthesized.
pub fn create_default_extension_descriptors(
    profile: ExtensionCreationProfile,
    purpose: ExtensionCreationPurpose,
    name: &str,
    ids: &CreatedExtensionIdentities,
) -> Result<CreatedExtensionDescriptors> {
    ids.validate()?;
    validate_name(name)?;
    let dialect = profile.xml_dialect();
    let path = PathBuf::from("generated-extension-descriptors");
    let root_path = path.join("Configuration.xml");
    let role_path = path.join("Roles").join(format!("{}.xml", D::ROLE_NAME));
    let mut contained = String::new();
    for (class, id) in root::contained_class_ids().into_iter().zip(ids.contained) {
        contained.push_str(&format!(
            "<ContainedObject><ClassId>{class}</ClassId><ObjectId>{id}</ObjectId></ContainedObject>"
        ));
    }
    let mobile = ibcmd_schema::configuration_mobile::FUNCTIONALITIES
        .iter()
        .map(|(_, feature)| {
            format!(
                "<functionality><functionality>{feature}</functionality><use>{}</use></functionality>",
                D::MOBILE_FUNCTIONALITIES.contains(feature)
            )
        })
        .collect::<String>();
    let modern = if profile == ExtensionCreationProfile::V851529 {
        "<ClientApplicationWindowsOpenVariant>OpenDataInDialogs</ClientApplicationWindowsOpenVariant>\
         <Version85InterfaceMigrationMode>DontUse</Version85InterfaceMigrationMode>"
    } else {
        ""
    };
    let root_xml = format!(
        "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"{dialect}\">\
         <Configuration uuid=\"{}\"><InternalInfo>{contained}</InternalInfo><Properties>\
         <Name>{name}</Name><Synonym/><Comment/><CompatibilityMode>{}</CompatibilityMode>\
         <DefaultRoles><Item>Role.{}</Item></DefaultRoles>\
         <UsePurposes><Value>PlatformApplication</Value></UsePurposes>\
         <InterfaceCompatibilityMode>Taxi</InterfaceCompatibilityMode>\
         <UsedMobileApplicationFunctionalities>{mobile}</UsedMobileApplicationFunctionalities>{modern}\
         </Properties><ChildObjects><Role>{}</Role></ChildObjects></Configuration></MetaDataObject>",
        ids.configuration,
        profile.compatibility(),
        D::ROLE_NAME,
        D::ROLE_NAME,
    );
    let role_xml = format!(
        "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"{dialect}\">\
         <Role uuid=\"{}\"><Properties><Name>{}</Name><Synonym/><Comment/></Properties></Role></MetaDataObject>",
        ids.role,
        D::ROLE_NAME,
    );
    let files = [
        (root_path.clone(), Arc::new(root_xml.into_bytes())),
        (role_path.clone(), Arc::new(role_xml.into_bytes())),
    ];
    let shape = match profile {
        ExtensionCreationProfile::V8327 => ConfigurationShape::V68,
        ExtensionCreationProfile::V851529 => ConfigurationShape::V76,
    };
    let context = DescriptorContext::with_closed_files(&path, dialect, &files, shape)?;
    let configuration_doc = MetadataXml::parse(&files[0].1)?;
    let role_doc = MetadataXml::parse(&files[1].1)?;
    let configuration = ObjectXml {
        element: configuration_doc.object()?,
        kind: "Configuration",
        uuid: ids.configuration.to_string(),
        name: name.into(),
        path: &root_path,
    };
    let role = ObjectXml {
        element: role_doc.object()?,
        kind: "Role",
        uuid: ids.role.to_string(),
        name: D::ROLE_NAME.into(),
        path: &role_path,
    };
    // Start with the existing ordinary codecs. The measured creation
    // defaults are independently checked by the native witness tests.
    let _ = purpose;
    Ok(CreatedExtensionDescriptors {
        configuration_id: ids.configuration,
        configuration: serialize_row(&root::compile(&configuration, &context)?),
        role_id: ids.role,
        role: serialize_row(&super::common::Role::from_xml(&role)?.to_brace()),
    })
}

fn validate_name(name: &str) -> Result<()> {
    let mut characters = name.chars();
    ensure!(
        characters
            .next()
            .is_some_and(|c| c == '_' || c.is_alphabetic())
            && characters.all(|c| c == '_' || c.is_alphanumeric())
            && name.encode_utf16().count() <= SqlExtensionStorageLayout::EXTENSION_NAME_UTF16_UNITS,
        "invalid generated extension identifier"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use ibcmd_core::storage::Sha256Digest;

    use super::*;

    fn normalized_ids() -> CreatedExtensionIdentities {
        let id = |ordinal: usize| {
            Uuid::parse_str(&format!("00000000-0000-4000-8000-{ordinal:012x}")).unwrap()
        };
        CreatedExtensionIdentities {
            configuration: id(1),
            contained: std::array::from_fn(|index| id(index + 2)),
            role: id(9),
            default_language: id(10),
        }
    }

    #[test]
    fn default_descriptor_graph_matches_all_native_purposes_and_profiles() {
        // Independently normalized 18 native roots and 18 native Roles:
        // only 10 fresh identities, caller Name and signed-i32 unsigned
        // footer stamp replaced; all other brace fields kept exact.
        let expected = [
            [
                "7d4173c0bfb36ad260af86de5000f031b9e18739cd179495c26c04b282b2f2f3",
                "393f06ffa34bd3238527aeedbc517ea44ea1f902885027280ffe0a1496a04dff",
                "501d2483a932772ba710e5b9c8555f94a3aeff573415b9bc229c31e86a692dc4",
            ],
            [
                "6fad7a048639b80ab13ba76927838e60b255b9849d4a57617ea0a25febca333f",
                "326dd02c923bf8284a28a1d8cacb0c807dd7635ce5ab0bda68ebc2a1da8f1060",
                "7317cdc0fa924227f237c661876bac8e1ee9524cbbc688241797ab36e6551c2d",
            ],
        ];
        let ids = normalized_ids();
        for (profile, expected) in ExtensionCreationProfile::ALL.into_iter().zip(expected) {
            for (purpose, expected) in ExtensionCreationPurpose::ALL.into_iter().zip(expected) {
                let plan = create_default_extension_descriptors(
                    profile,
                    purpose,
                    "CreatedExtension",
                    &ids,
                )
                .unwrap();
                assert_eq!(
                    Sha256Digest::for_bytes(&plan.configuration).to_string(),
                    expected,
                    "{profile:?}/{purpose:?} root"
                );
                assert_eq!(
                    Sha256Digest::for_bytes(&plan.role).to_string(),
                    "c38fe14e5b57752c0c19c4382dbc368ee4408f1896dbc13b76e54b9e05f3c9d7",
                    "{profile:?}/{purpose:?} role"
                );
            }
        }
    }

    #[test]
    fn rejects_reused_ids_and_invalid_identifiers_before_generation() {
        let profile = ExtensionCreationProfile::V8327;
        let purpose = ExtensionCreationPurpose::Patch;
        let mut ids = normalized_ids();
        for name in ["", "1Name", "Name WithSpace", "A<B", "A/../B", "A\0B"] {
            assert!(
                create_default_extension_descriptors(profile, purpose, name, &ids).is_err(),
                "{name:?}"
            );
        }
        assert!(
            create_default_extension_descriptors(profile, purpose, &"А".repeat(256), &ids).is_err()
        );
        ids.default_language = ids.role;
        assert!(create_default_extension_descriptors(profile, purpose, "Тест", &ids).is_err());
        ids.default_language = Uuid::nil();
        assert!(create_default_extension_descriptors(profile, purpose, "Тест", &ids).is_err());
        assert!(ExtensionCreationProfile::from_build("8.5.1.1150").is_none());
    }
}
