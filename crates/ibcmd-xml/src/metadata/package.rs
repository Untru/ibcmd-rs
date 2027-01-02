//! Package roots are selected by expanded XML names, never by archive suffix.

use super::MetadataDecodeError;
use super::common::{MD_NAMESPACE, resolve_namespaces, uri_of};
use crate::{XmlDocument, XmlNode};

/// The artifact represented by a source metadata root.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageIntent {
    Configuration,
    Extension,
    ExternalDataProcessor,
    ExternalReport,
}

/// Physical package identity, separate from the one canonical metadata graph.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackageRootIdentity {
    pub intent: PackageIntent,
    pub main_uuid: ibcmd_core::identity::ObjectUuid,
    pub contained: Option<PackageContainedIdentity>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackageContainedIdentity {
    pub class_id: ibcmd_core::identity::ObjectUuid,
    pub object_id: ibcmd_core::identity::ObjectUuid,
}

/// Read exact direct root identities through the canonical expanded-name resolver.
/// This does not admit root properties or synthesize internal metadata objects.
pub fn inspect_package_identity(
    document: &XmlDocument,
) -> Result<Option<PackageRootIdentity>, MetadataDecodeError> {
    use super::common::{XR_NAMESPACE, element_text, uuid_attr};
    use ibcmd_core::identity::ObjectUuid;
    let Some(intent) = inspect_package_intent(document)? else {
        return Ok(None);
    };
    let uris = resolve_namespaces(document.root())?;
    let root = document
        .root()
        .children()
        .iter()
        .find_map(|node| match node {
            XmlNode::Element(e) => Some(e),
            _ => None,
        })
        .ok_or(MetadataDecodeError::Missing("package root"))?;
    let main_uuid = uuid_attr(root)?;
    if main_uuid.as_bytes().iter().all(|b| *b == 0) {
        return Err(MetadataDecodeError::InvalidUuid(main_uuid.to_string()));
    }
    let external = matches!(
        intent,
        PackageIntent::ExternalDataProcessor | PackageIntent::ExternalReport
    );
    let mut contained = None;
    if external {
        let namespace = uri_of(root, &uris);
        let mut internal = None;
        for node in root.children() {
            if let XmlNode::Element(e) = node
                && e.name().local() == "InternalInfo"
            {
                if uri_of(e, &uris) != namespace {
                    return Err(MetadataDecodeError::InvalidEnvelope(
                        "foreign package InternalInfo",
                    ));
                }
                if internal.replace(e).is_some() {
                    return Err(MetadataDecodeError::Duplicate("InternalInfo"));
                }
            }
        }
        for node in internal
            .ok_or(MetadataDecodeError::Missing("InternalInfo"))?
            .children()
        {
            let XmlNode::Element(e) = node else {
                continue;
            };
            if e.name().local() != "ContainedObject" {
                continue;
            }
            if uri_of(e, &uris) != Some(XR_NAMESPACE) {
                return Err(MetadataDecodeError::InvalidEnvelope(
                    "foreign ContainedObject",
                ));
            }
            let mut class_id = None;
            let mut object_id = None;
            for node in e.children() {
                let XmlNode::Element(field) = node else {
                    continue;
                };
                if uri_of(field, &uris) != Some(XR_NAMESPACE) {
                    return Err(MetadataDecodeError::InvalidEnvelope(
                        "foreign contained identity field",
                    ));
                }
                let value = element_text(field)?
                    .ok_or(MetadataDecodeError::Missing("contained identity value"))?;
                let value = ObjectUuid::parse(value.trim())
                    .map_err(|_| MetadataDecodeError::InvalidUuid(value.clone()))?;
                if value.as_bytes().iter().all(|b| *b == 0) {
                    return Err(MetadataDecodeError::InvalidUuid(value.to_string()));
                }
                let slot = match field.name().local() {
                    "ClassId" => &mut class_id,
                    "ObjectId" => &mut object_id,
                    _ => {
                        return Err(MetadataDecodeError::InvalidEnvelope(
                            "unknown contained identity field",
                        ));
                    }
                };
                if slot.replace(value).is_some() {
                    return Err(MetadataDecodeError::Duplicate("contained identity field"));
                }
            }
            let value = PackageContainedIdentity {
                class_id: class_id.ok_or(MetadataDecodeError::Missing("ClassId"))?,
                object_id: object_id.ok_or(MetadataDecodeError::Missing("ObjectId"))?,
            };
            if contained.replace(value).is_some() {
                return Err(MetadataDecodeError::Duplicate("ContainedObject"));
            }
        }
        if contained.is_none() {
            return Err(MetadataDecodeError::Missing("ContainedObject"));
        }
    }
    Ok(Some(PackageRootIdentity {
        intent,
        main_uuid,
        contained,
    }))
}

/// Closed source-family binding for canonical external contained metadata.
/// Construction is private to the external codec; public identity values alone
/// cannot waive envelope source-family validation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExternalSourceBinding {
    kind: ibcmd_schema::external_artifact::ExternalArtifactKind,
    identity: PackageRootIdentity,
}
impl ExternalSourceBinding {
    pub const fn kind(self) -> ibcmd_schema::external_artifact::ExternalArtifactKind {
        self.kind
    }
    pub const fn identity(self) -> PackageRootIdentity {
        self.identity
    }
    pub(super) fn inspect(document: &XmlDocument) -> Result<Self, MetadataDecodeError> {
        use ibcmd_schema::external_artifact::ExternalArtifactKind;
        let identity = inspect_package_identity(document)?
            .ok_or(MetadataDecodeError::Missing("external package identity"))?;
        let kind = match identity.intent {
            PackageIntent::ExternalDataProcessor => ExternalArtifactKind::DataProcessor,
            PackageIntent::ExternalReport => ExternalArtifactKind::Report,
            _ => {
                return Err(MetadataDecodeError::InvalidEnvelope(
                    "package is not an external artifact",
                ));
            }
        };
        let contained = identity
            .contained
            .ok_or(MetadataDecodeError::Missing("external contained identity"))?;
        if ExternalArtifactKind::from_class_id(&contained.class_id.to_string()) != Some(kind) {
            return Err(MetadataDecodeError::InvalidEnvelope(
                "external class differs from source kind",
            ));
        }
        Ok(Self { kind, identity })
    }
    pub(super) fn validate(self, document: &XmlDocument) -> Result<(), MetadataDecodeError> {
        if Self::inspect(document)? != self {
            return Err(MetadataDecodeError::InvalidEnvelope(
                "external source binding changed",
            ));
        }
        Ok(())
    }
}

// These are package signals, not a second property/value schema. Ordinary
// Configuration owns both shared fields too; only the extension-specific
// purpose/adoption/mapping families grant Extension intent. Full property
// validation remains with the selected artifact compiler.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum ConfigurationPackageProperty {
    NamePrefix,
    ExtensionCompatibility,
    ExtensionPurpose,
    ExtensionIdMapping,
    ObjectBelonging,
    ExtendedObject,
}
impl ConfigurationPackageProperty {
    fn for_name(name: &str) -> Option<Self> {
        Some(match name {
            "NamePrefix" => Self::NamePrefix,
            "ConfigurationExtensionCompatibilityMode" => Self::ExtensionCompatibility,
            "ConfigurationExtensionPurpose" => Self::ExtensionPurpose,
            "KeepMappingToExtendedConfigurationObjectsByIDs" => Self::ExtensionIdMapping,
            "ObjectBelonging" => Self::ObjectBelonging,
            "ExtendedConfigurationObject" => Self::ExtendedObject,
            _ => return None,
        })
    }
    fn is_extension_marker(self) -> bool {
        !matches!(self, Self::NamePrefix | Self::ExtensionCompatibility)
    }
}

/// Inspects one complete source document using the canonical namespace resolver.
/// Non-package metadata and export manifests return `None`. This only selects
/// the artifact; its compiler remains responsible for full object validation.
/// Unqualified legacy metadata follows the existing envelope contract.
pub fn inspect_package_intent(
    document: &XmlDocument,
) -> Result<Option<PackageIntent>, MetadataDecodeError> {
    let envelope = document.root();
    if envelope.name().local() != "MetaDataObject" {
        return Ok(None);
    }
    let uris = resolve_namespaces(envelope)?;
    let namespace = uri_of(envelope, &uris);
    if !matches!(namespace, None | Some(MD_NAMESPACE)) {
        return Err(MetadataDecodeError::InvalidEnvelope(
            "package metadata envelope namespace is not MDClasses",
        ));
    }
    let mut elements = envelope.children().iter().filter_map(|node| match node {
        XmlNode::Element(element) => Some(element),
        _ => None,
    });
    let Some(root) = elements.next() else {
        // Let the ordinary source compiler address a malformed non-root file.
        return Ok(None);
    };
    if elements.next().is_some() {
        return Err(MetadataDecodeError::Duplicate("metadata object"));
    }
    if uri_of(root, &uris) != namespace {
        return Err(MetadataDecodeError::InvalidEnvelope(
            "package root namespace differs from metadata envelope",
        ));
    }
    match root.name().local() {
        "ExternalDataProcessor" => Ok(Some(PackageIntent::ExternalDataProcessor)),
        "ExternalReport" => Ok(Some(PackageIntent::ExternalReport)),
        "Configuration" => {
            let mut properties = None;
            for node in root.children() {
                if let XmlNode::Element(element) = node
                    && element.name().local() == "Properties"
                {
                    if uri_of(element, &uris) != namespace {
                        return Err(MetadataDecodeError::InvalidEnvelope(
                            "configuration Properties namespace differs from package root",
                        ));
                    }
                    if properties.replace(element).is_some() {
                        return Err(MetadataDecodeError::Duplicate("Properties"));
                    }
                }
            }
            let mut extension = false;
            let mut seen_signals = std::collections::BTreeSet::new();
            if let Some(properties) = properties {
                for node in properties.children() {
                    let XmlNode::Element(element) = node else {
                        continue;
                    };
                    if let Some(property) =
                        ConfigurationPackageProperty::for_name(element.name().local())
                    {
                        if uri_of(element, &uris) != namespace {
                            return Err(MetadataDecodeError::InvalidEnvelope(
                                "configuration package property namespace differs from package root",
                            ));
                        }
                        if !seen_signals.insert(property) {
                            return Err(MetadataDecodeError::Duplicate(
                                "configuration package property",
                            ));
                        }
                        extension |= property.is_extension_marker();
                    }
                }
            }
            Ok(Some(if extension {
                PackageIntent::Extension
            } else {
                PackageIntent::Configuration
            }))
        }
        _ => Ok(None),
    }
}

/// Native readers omit Content references when both modes match the edition.
/// For an ordinary 8.3.27 configuration the XML 2.21 reader reports its
/// edition for extensions, even when both authored modes are 8.3.27.
/// See corpus-release-sheet-colors on 8.5.1.1529. This is directional and
/// is only a proof for a fresh compilation, not general XML equality.
pub fn matches_configuration_reader_edition(source: &[u8], exported: &[u8]) -> bool {
    use crate::{AttributeKind, XmlElement, XmlReader};

    fn single<'a>(parent: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
        let mut children = parent.children().iter().filter_map(|node| match node {
            XmlNode::Element(child) if child.name().local() == name => Some(child),
            _ => None,
        });
        let child = children.next()?;
        children.next().is_none().then_some(child)
    }

    fn replace(parent: &XmlElement, new: XmlElement) -> XmlElement {
        parent.with_children(
            parent
                .children()
                .iter()
                .map(|node| match node {
                    XmlNode::Element(element) if element.name() == new.name() => {
                        XmlNode::Element(new.clone())
                    }
                    _ => node.clone(),
                })
                .collect(),
        )
    }

    fn projected(source: &[u8]) -> Option<XmlDocument> {
        let doc = XmlReader::from_slice(source).ok()?;
        let root = doc.root();
        if inspect_package_intent(&doc).ok()? != Some(PackageIntent::Configuration) {
            return None;
        }
        let version = root.attributes().iter().find_map(|a| match a.kind() {
            AttributeKind::Ordinary(name) if name.raw() == "version" => Some(a.value()),
            _ => None,
        })?;
        let edition = match version {
            "2.20" => "Version8_3_27",
            "2.21" => "Version8_5_1",
            "2.22" => "Version8_5_4",
            _ => return None,
        };
        let config = single(root, "Configuration")?;
        let properties = single(config, "Properties")?;
        let mode = single(properties, "CompatibilityMode")?;
        let ext = single(properties, "ConfigurationExtensionCompatibilityMode")?;
        let namespaces = resolve_namespaces(root).ok()?;
        let both = |value: &str| {
            [mode, ext].into_iter().all(|element| {
                uri_of(element, &namespaces) == Some(MD_NAMESPACE)
                    && element.attributes().is_empty()
                    && matches!(element.children(), [XmlNode::Text(t)] if t.value() == value)
            })
        };
        let updated = if version == "2.21" && both("Version8_3_27") {
            ext.with_children(vec![XmlNode::text("Version8_5_1")])
        } else if both(edition) {
            use super::common::{XR_NAMESPACE, namespace_uri_for_prefix};
            let content = single(properties, "Content")?;
            if uri_of(content, &namespaces) != Some(MD_NAMESPACE)
                || !content.attributes().is_empty()
            {
                return None;
            }
            let mut found = false;
            for node in content.children() {
                let item = match node {
                    XmlNode::Text(t) if t.value().trim().is_empty() => continue,
                    XmlNode::Element(item) => item,
                    _ => return None,
                };
                let [attr] = item.attributes() else {
                    return None;
                };
                if item.name().raw() != "xr:Item"
                    || uri_of(item, &namespaces) != Some(XR_NAMESPACE)
                    || namespace_uri_for_prefix(item, "xsi", &namespaces)
                        != Some("http://www.w3.org/2001/XMLSchema-instance")
                    || !matches!(attr.kind(), AttributeKind::Ordinary(name) if name.raw() == "xsi:type")
                    || attr.value() != "xr:MDObjectRef"
                    || !matches!(item.children(), [XmlNode::Text(t)] if !t.value().trim().is_empty())
                {
                    return None;
                }
                found = true;
            }
            found.then(|| content.with_children(Vec::new()))?
        } else {
            return None;
        };
        let updated = replace(properties, updated);
        let updated = replace(config, updated);
        Some(doc.with_root(replace(root, updated)))
    }

    projected(source).is_some_and(|expected| {
        XmlReader::from_slice(exported)
            .is_ok_and(|actual| crate::source_comparison::documents_equal(&expected, &actual))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::XmlReader;

    #[test]
    fn reader_edition_projects_only_matching_content_references() {
        let matches =
            |a: &str, b: &str| matches_configuration_reader_edition(a.as_bytes(), b.as_bytes());
        let content =
            r#"<Content><xr:Item xsi:type="xr:MDObjectRef">Language.A</xr:Item></Content>"#;
        for (version, mode, other) in [
            ("2.20", "Version8_3_27", "Version8_5_1"),
            ("2.21", "Version8_5_1", "Version8_3_27"),
            ("2.22", "Version8_5_4", "Version8_5_1"),
        ] {
            let source = format!(
                r#"<MetaDataObject xmlns="{MD_NAMESPACE}" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{version}"><Configuration><Properties><ConfigurationExtensionCompatibilityMode>{mode}</ConfigurationExtensionCompatibilityMode><CompatibilityMode>{mode}</CompatibilityMode>{content}<Comment>Keep</Comment></Properties></Configuration></MetaDataObject>"#
            );
            let exported = source.replace(content, "<Content/>");
            assert!(matches(&source, &exported));
            assert!(!matches(&exported, &source));
            assert!(!matches(&source, &exported.replace("Keep", "Changed")));
            assert!(!matches(&source.replace("MDObjectRef", "Other"), &exported));
            for tag in [
                "CompatibilityMode",
                "ConfigurationExtensionCompatibilityMode",
            ] {
                let from = format!("<{tag}>{mode}");
                let to = format!("<{tag}>{other}");
                assert!(!matches(
                    &source.replace(&from, &to),
                    &exported.replace(&from, &to)
                ));
            }
        }
    }

    #[test]
    fn reader_edition_accepts_only_an_ordinary_one_way_projection() {
        let source = format!(
            r#"<MetaDataObject xmlns="{MD_NAMESPACE}" version="2.21"><Configuration><Properties><ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode><CompatibilityMode>Version8_3_27</CompatibilityMode><Comment>Test</Comment></Properties></Configuration></MetaDataObject>"#
        );
        let exported = source.replacen("Version8_3_27", "Version8_5_1", 1);
        let matches =
            |a: &str, b: &str| matches_configuration_reader_edition(a.as_bytes(), b.as_bytes());
        assert!(matches(&source, &exported));
        assert!(!matches(&exported, &source));
        assert!(!matches(&source, &exported.replace("Test", "Test ")));
        assert!(!matches(
            &source,
            &exported.replace("Version8_3_27", "Version8_5_1")
        ));
        for (from, to) in [
            ("2.21", "2.20"),
            (
                "<Properties>",
                "<Properties><ConfigurationExtensionPurpose>Patch</ConfigurationExtensionPurpose>",
            ),
            (
                "<CompatibilityMode>",
                "<CompatibilityMode>Version8_3_27</CompatibilityMode><CompatibilityMode>",
            ),
            (
                "<CompatibilityMode>",
                "<CompatibilityMode xmlns=\"urn:other\">",
            ),
            (
                "<CompatibilityMode>Version8_3_27",
                "<CompatibilityMode>Version8_5_1",
            ),
            (
                "<ConfigurationExtensionCompatibilityMode>",
                "<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode><ConfigurationExtensionCompatibilityMode>",
            ),
        ] {
            assert!(
                !matches(&source.replace(from, to), &exported.replace(from, to)),
                "{to}"
            );
        }
    }

    fn inspect(xml: &str) -> Result<Option<PackageIntent>, MetadataDecodeError> {
        inspect_package_intent(&XmlReader::from_slice(xml.as_bytes()).unwrap())
    }

    #[test]
    fn package_names_follow_scoped_namespace_bindings() {
        let xml = format!(
            r#"<a:MetaDataObject xmlns:a="{MD_NAMESPACE}"><b:Configuration xmlns:b="{MD_NAMESPACE}"><b:Properties><c:NamePrefix xmlns:c="{MD_NAMESPACE}">Own_</c:NamePrefix></b:Properties></b:Configuration></a:MetaDataObject>"#
        );
        assert_eq!(inspect(&xml).unwrap(), Some(PackageIntent::Configuration));
        let extension = xml.replace("</b:Properties>",
            "<c:ConfigurationExtensionPurpose xmlns:c=\"http://v8.1c.ru/8.3/MDClasses\">Customization</c:ConfigurationExtensionPurpose></b:Properties>");
        assert_eq!(inspect(&extension).unwrap(), Some(PackageIntent::Extension));
        assert!(
            inspect(&xml.replace(
                &format!(r#"xmlns:c="{MD_NAMESPACE}""#),
                r#"xmlns:c="urn:foreign""#,
            ))
            .is_err()
        );
        assert_eq!(
            inspect(
                "<MetaDataObject><Configuration><Properties/></Configuration></MetaDataObject>"
            )
            .unwrap(),
            Some(PackageIntent::Configuration),
        );
    }

    #[test]
    fn only_direct_extension_properties_select_extension() {
        let xml = format!(
            r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><Configuration><Properties><Comment>&lt;NamePrefix&gt;fake&lt;/NamePrefix&gt;</Comment></Properties><ChildObjects><Catalog><Properties><ObjectBelonging>Own</ObjectBelonging></Properties></Catalog></ChildObjects></Configuration></MetaDataObject>"#
        );
        assert_eq!(inspect(&xml).unwrap(), Some(PackageIntent::Configuration));
        assert!(inspect(&format!(
            r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><ExternalReport xmlns="urn:foreign"/></MetaDataObject>"#
        )).is_err());
        assert!(inspect(&format!(
            r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><ExternalReport/><Configuration/></MetaDataObject>"#
        )).is_err());
    }
    #[test]
    fn ordinary_shared_prefix_and_extension_compatibility_are_not_package_purpose() {
        assert_eq!(
            inspect("<MetaDataObject><Configuration><Properties><NamePrefix/><ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode></Properties></Configuration></MetaDataObject>").unwrap(),
            Some(PackageIntent::Configuration),
        );
        for prefix in ["", "Own_", "Склад_"] {
            for compatibility in ["Version8_3_24", "Version8_3_27", "Version8_5_1"] {
                let xml = format!(
                    r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><Configuration><Properties><NamePrefix>{prefix}</NamePrefix><ConfigurationExtensionCompatibilityMode>{compatibility}</ConfigurationExtensionCompatibilityMode><CompatibilityMode>Version8_3_24</CompatibilityMode></Properties></Configuration></MetaDataObject>"#
                );
                assert_eq!(inspect(&xml).unwrap(), Some(PackageIntent::Configuration));
                let extension = xml.replace("</Properties>",
                    "<ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose></Properties>");
                assert_eq!(inspect(&extension).unwrap(), Some(PackageIntent::Extension));
            }
        }
    }

    #[test]
    fn exact_extension_markers_foreign_namespaces_and_duplicate_signals_keep_refusal() {
        for property in [
            "<ConfigurationExtensionPurpose>Patch</ConfigurationExtensionPurpose>",
            "<ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>",
            "<ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>",
            "<ObjectBelonging>Adopted</ObjectBelonging>",
            "<ObjectBelonging>Own</ObjectBelonging>",
            "<KeepMappingToExtendedConfigurationObjectsByIDs>false</KeepMappingToExtendedConfigurationObjectsByIDs>",
            "<KeepMappingToExtendedConfigurationObjectsByIDs>true</KeepMappingToExtendedConfigurationObjectsByIDs>",
            "<ExtendedConfigurationObject>Configuration.Main</ExtendedConfigurationObject>",
        ] {
            let xml = format!(
                r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><Configuration><Properties><NamePrefix/><ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>{property}</Properties></Configuration></MetaDataObject>"#
            );
            assert_eq!(inspect(&xml).unwrap(), Some(PackageIntent::Extension));
            let foreign = xml.replace(
                property,
                &property.replacen('>', " xmlns=\"urn:foreign\">", 1),
            );
            assert!(inspect(&foreign).is_err());
            let duplicate = xml.replace(property, &format!("{property}{property}"));
            assert!(inspect(&duplicate).is_err());
        }
        for property in ["NamePrefix", "ConfigurationExtensionCompatibilityMode"] {
            let foreign = format!(
                r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><Configuration><Properties><{property} xmlns="urn:foreign"/></Properties></Configuration></MetaDataObject>"#
            );
            assert!(inspect(&foreign).is_err());
            let duplicate = format!(
                r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><Configuration><Properties><{property}/><{property}/></Properties></Configuration></MetaDataObject>"#
            );
            assert!(inspect(&duplicate).is_err());
        }
        let nested = format!(
            r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><Configuration><Properties><Comment><ConfigurationExtensionPurpose>Patch</ConfigurationExtensionPurpose></Comment></Properties></Configuration></MetaDataObject>"#
        );
        assert_eq!(
            inspect(&nested).unwrap(),
            Some(PackageIntent::Configuration)
        );
        let duplicate_properties = format!(
            r#"<MetaDataObject xmlns="{MD_NAMESPACE}"><Configuration><Properties/><Properties/></Configuration></MetaDataObject>"#
        );
        assert!(inspect(&duplicate_properties).is_err());
    }
}
