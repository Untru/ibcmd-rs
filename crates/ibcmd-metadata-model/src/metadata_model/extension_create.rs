//! Pure construction of the measured default extension descriptor graph.
//!
//! This produces descriptors only. It does not authorize creation of an
//! active registry or a CAS publication: those require a separately admitted
//! unsigned manifest and classified backend generation semantics.

use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use ibcmd_schema::extension_registry::{
    ExtensionCreationDefaults as D, ExtensionCreationProfile, ExtensionCreationPurpose,
    SqlExtensionStorageLayout,
};
use uuid::{Uuid, Variant};

use super::{
    ClosedDescriptorSource, DescriptorContext, ObjectXml,
    brace::{Brace, serialize_row},
    index::{ConfigIndex, ObjectEntry},
    root,
    xml::Element,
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
        for reserved in root::configuration_class_ids().chain([D::DEFAULT_ROLES_PROPERTY]) {
            seen.insert(
                Uuid::parse_str(reserved)
                    .context("invalid built-in configuration class identity")?,
            );
        }
        for uuid in all {
            ensure!(
                uuid.get_version_num() == 4 && uuid.get_variant() == Variant::RFC4122,
                "default extension requires independent v4 identities"
            );
            ensure!(
                seen.insert(uuid),
                "duplicate or reserved default extension identity"
            );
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
    let contained = root::contained_class_ids()
        .into_iter()
        .zip(ids.contained)
        .map(|(class, id)| {
            group(
                "ContainedObject",
                vec![leaf("ClassId", class), leaf("ObjectId", id.to_string())],
            )
        })
        .collect();
    let mobile = ibcmd_schema::configuration_mobile::FUNCTIONALITIES
        .iter()
        .map(|(_, feature)| {
            group(
                "functionality",
                vec![
                    leaf("functionality", *feature),
                    leaf(
                        "use",
                        D::MOBILE_FUNCTIONALITIES.contains(feature).to_string(),
                    ),
                ],
            )
        })
        .collect();
    let role_full_name = format!("Role.{}", D::ROLE_NAME);
    let mut properties = vec![
        leaf("Name", name),
        leaf("Synonym", ""),
        leaf("Comment", ""),
        leaf("CompatibilityMode", profile.compatibility()),
        group("DefaultRoles", vec![leaf("Item", &role_full_name)]),
        group("UsePurposes", vec![leaf("Value", "PlatformApplication")]),
        leaf("InterfaceCompatibilityMode", "Taxi"),
        group("UsedMobileApplicationFunctionalities", mobile),
    ];
    if profile == ExtensionCreationProfile::V851529 {
        properties.extend([
            leaf("ClientApplicationWindowsOpenVariant", "OpenDataInDialogs"),
            leaf("Version85InterfaceMigrationMode", "DontUse"),
        ]);
    }
    let configuration_element = group(
        "Configuration",
        vec![
            group("InternalInfo", contained),
            group("Properties", properties),
            group("ChildObjects", vec![leaf("Role", D::ROLE_NAME)]),
        ],
    );
    let role_element = group(
        "Role",
        vec![group(
            "Properties",
            vec![
                leaf("Name", D::ROLE_NAME),
                leaf("Synonym", ""),
                leaf("Comment", ""),
            ],
        )],
    );
    let layout = match profile {
        ExtensionCreationProfile::V8327 => ibcmd_platform::FormLayout::V8_3,
        ExtensionCreationProfile::V851529 => ibcmd_platform::FormLayout::V8_5_1,
    };
    // This is a closed generated object inventory, not a partially parsed
    // source tree. Establish both identity/name directions explicitly; the
    // source resolver has no files and will refuse every attempted read.
    let entries = [
        ObjectEntry {
            kind: "Configuration".into(),
            name: name.into(),
            uuid: ids.configuration.to_string(),
            full_name: "Configuration".into(),
            path: root_path.clone(),
        },
        ObjectEntry {
            kind: "Role".into(),
            name: D::ROLE_NAME.into(),
            uuid: ids.role.to_string(),
            full_name: role_full_name,
            path: role_path.clone(),
        },
    ];
    let index = ConfigIndex {
        objects_by_uuid: entries
            .iter()
            .map(|entry| (entry.uuid.clone(), entry.full_name.clone()))
            .collect(),
        objects: entries
            .into_iter()
            .map(|entry| (entry.full_name.clone(), entry))
            .collect(),
        configuration_uuid: Some(ids.configuration.to_string()),
        compatibility_mode: Some(profile.compatibility().to_string()),
        ..Default::default()
    };
    let context = DescriptorContext {
        root: path.clone(),
        index,
        source: ibcmd_metadata_blob::MetadataSourceContext::with_original_source(Arc::new(
            ClosedDescriptorSource {
                root: path,
                files: HashMap::new(),
                layout,
            },
        )),
        version: dialect.into(),
    };
    let configuration = ObjectXml {
        element: &configuration_element,
        kind: "Configuration",
        uuid: ids.configuration.to_string(),
        name: name.into(),
        path: &root_path,
    };
    let role = ObjectXml {
        element: &role_element,
        kind: "Role",
        uuid: ids.role.to_string(),
        name: D::ROLE_NAME.into(),
        path: &role_path,
    };
    let mut root = root::compile(&configuration, &context)?;
    apply_creation_defaults(&mut root, ids.default_language, purpose)?;
    Ok(CreatedExtensionDescriptors {
        configuration_id: ids.configuration,
        configuration: serialize_row(&root),
        role_id: ids.role,
        role: serialize_row(&super::common::Role::from_xml(&role)?.to_created_extension_brace()),
    })
}

fn leaf(name: &str, text: impl Into<String>) -> Element {
    Element {
        name: name.into(),
        text: text.into(),
        ..Default::default()
    }
}

fn group(name: &str, children: Vec<Element>) -> Element {
    Element {
        name: name.into(),
        children,
        ..Default::default()
    }
}

/// The compiler has supplied the complete ordinary tuple, its seven section
/// inventories and all default capability tables. Native creation differs in
/// these three extension-owned coordinates. The DefaultRoles property is
/// extended, not a controlled/check copy of a base object's role list.
fn apply_creation_defaults(
    row: &mut Brace,
    language: Uuid,
    purpose: ExtensionCreationPurpose,
) -> Result<()> {
    let properties = at_mut(row, D::ROOT_PROPERTIES_PATH)?;
    let header = at_mut(properties, D::ROOT_HEADER_PATH)?
        .as_list_mut()
        .context("generated configuration header is not a tuple")?;
    ensure!(
        header.len() == D::ORDINARY_HEADER_FIELDS,
        "generated configuration has an incomplete shared header"
    );
    header.truncate(D::HEADER_SHARED_FIELDS);
    header.extend([
        // Adopted root, one extended property, no explicit borrowed object
        // identity or widened property payload.
        Brace::num(1),
        Brace::num(1),
        Brace::uuid(D::DEFAULT_ROLES_PROPERTY),
        Brace::num(D::EXTENDED_PROPERTY_STATE),
        Brace::nil_uuid(),
        Brace::num(0),
    ]);
    let fields = properties
        .as_list_mut()
        .context("generated configuration properties are not a tuple")?;
    *fields
        .get_mut(ibcmd_schema::configuration_root::DEFAULT_LANGUAGE_SLOT)
        .context("generated configuration has no default language slot")? =
        Brace::uuid(&language.to_string());
    *fields
        .get_mut(D::PURPOSE_SLOT)
        .context("generated configuration has no extension purpose slot")? =
        Brace::num(i64::from(purpose.stored_code()));
    Ok(())
}

fn at_mut<'a>(mut node: &'a mut Brace, path: &[usize]) -> Result<&'a mut Brace> {
    for &index in path {
        node = node
            .as_list_mut()
            .and_then(|fields| fields.get_mut(index))
            .context("generated extension root shape changed")?;
    }
    Ok(node)
}

fn validate_name(name: &str) -> Result<()> {
    let mut characters = name.chars();
    ensure!(
        characters.next().is_some_and(char::is_alphabetic)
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
        for name in [
            "",
            "1Name",
            "_Name",
            "Name WithSpace",
            "A<B",
            "A/../B",
            "A\0B",
        ] {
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
        ids.default_language = Uuid::parse_str(root::contained_class_ids()[2]).unwrap();
        assert!(create_default_extension_descriptors(profile, purpose, "Тест", &ids).is_err());
        assert!(ExtensionCreationProfile::from_build("8.5.1.1150").is_none());
    }

    #[test]
    fn fresh_graph_rebinds_only_the_known_dynamic_identities_and_name() {
        let canonical = normalized_ids();
        let fresh = CreatedExtensionIdentities::fresh();
        let identity_pairs = std::iter::once((fresh.configuration, canonical.configuration))
            .chain(fresh.contained.into_iter().zip(canonical.contained))
            .chain([
                (fresh.role, canonical.role),
                (fresh.default_language, canonical.default_language),
            ])
            .collect::<Vec<_>>();
        for profile in ExtensionCreationProfile::ALL {
            let expected = create_default_extension_descriptors(
                profile,
                ExtensionCreationPurpose::AddOn,
                "CreatedExtension",
                &canonical,
            )
            .unwrap();
            let actual = create_default_extension_descriptors(
                profile,
                ExtensionCreationPurpose::AddOn,
                "ТестРасширение_1",
                &fresh,
            )
            .unwrap();
            let rebind = |bytes: &[u8]| {
                let mut text = String::from_utf8(bytes.to_vec())
                    .unwrap()
                    .replace("ТестРасширение_1", "CreatedExtension");
                for (from, to) in &identity_pairs {
                    text = text.replace(&from.to_string(), &to.to_string());
                }
                text.into_bytes()
            };
            assert_ne!(actual.configuration, expected.configuration);
            assert_eq!(rebind(&actual.configuration), expected.configuration);
            assert_eq!(rebind(&actual.role), expected.role);
            assert_eq!(actual.configuration_id, fresh.configuration);
            assert_eq!(actual.role_id, fresh.role);
            let text = String::from_utf8_lossy(&actual.configuration);
            assert!(
                identity_pairs
                    .iter()
                    .all(|(uuid, _)| text.contains(&uuid.to_string()))
            );
        }
    }
}
