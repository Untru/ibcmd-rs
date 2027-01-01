//! Identities omitted by EDT for an adopted information register.
//!
//! Adopted registers have their own TypeId/ValueId pairs. A previous export
//! can supply exact identities. On a fresh build the EDT adopted-object
//! initializer independently allocates a v4 UUID for each member of a pair.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_xml::{
    Attribute, AttributeKind, LexicalPolicy, QName, XmlDocument, XmlElement, XmlNode, XmlReader,
    XmlText, XmlWriter,
};
use uuid::Uuid;

use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::metadata_model::registers::INFORMATION_REGISTER_GENERATED_TYPES;
use crate::metadata_model::xml::MetadataXml;
use crate::mssql_dump::extension::ResolvedIndexes;

const METADATA_NAMESPACE: &str = "http://v8.1c.ru/8.3/MDClasses";
const READABLE_NAMESPACE: &str = "http://v8.1c.ru/8.3/xcf/readable";

pub(crate) type DescriptorOverrides = BTreeMap<PathBuf, Arc<Vec<u8>>>;

#[derive(Default)]
pub(crate) struct PreparedDescriptors {
    pub overrides: DescriptorOverrides,
    pub failures: BTreeMap<String, String>,
}

pub(crate) fn prepare(
    source: &Path,
    witness: Option<&Path>,
    base: Option<&ResolvedIndexes>,
    version: InfobaseConfigSourceVersion,
) -> Result<PreparedDescriptors> {
    if witness.is_none() && base.is_none() {
        return Ok(PreparedDescriptors::default());
    }
    let witness = witness.map(Path::canonicalize).transpose()?;
    if let Some(witness) = &witness {
        let original = XmlReader::from_slice(&fs::read(source.join("Configuration.xml"))?)?;
        let reference =
            XmlReader::from_slice(&read_witness(witness, Path::new("Configuration.xml"))?)?;
        ensure!(
            configuration_identity(&original, version)?
                == configuration_identity(&reference, version)?,
            "--extension-source identifies a different extension"
        );
    }
    let registers = source.join("InformationRegisters");
    let mut prepared = PreparedDescriptors::default();
    let mut ids = BTreeSet::new();
    let mut descriptors = crate::source_listing::walk(source)?.files;
    descriptors.retain(|path| {
        path.parent() == Some(registers.as_path())
            && path.extension().and_then(|name| name.to_str()) == Some("xml")
    });
    descriptors.sort();
    for path in descriptors {
        let relative = path.strip_prefix(source)?;
        let restored = fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| {
                restore_descriptor(
                    &bytes,
                    witness.as_deref(),
                    base,
                    relative,
                    version,
                    &mut ids,
                )
            });
        match restored {
            Ok(Some(bytes)) => {
                prepared.overrides.insert(path, Arc::new(bytes));
            }
            Ok(None) => {}
            Err(error) => {
                prepared.failures.insert(
                    relative.to_string_lossy().replace('\\', "/"),
                    format!("{error:#}"),
                );
            }
        }
    }
    Ok(prepared)
}

pub(crate) fn restore_descriptor(
    bytes: &[u8],
    witness: Option<&Path>,
    base: Option<&ResolvedIndexes>,
    relative: &Path,
    version: InfobaseConfigSourceVersion,
    ids: &mut BTreeSet<Uuid>,
) -> Result<Option<Vec<u8>>> {
    if witness.is_none() {
        let metadata = MetadataXml::parse(bytes)?;
        let register = metadata.object()?;
        if register
            .path(&["Properties", "ObjectBelonging"])
            .is_none_or(|property| property.text != "Adopted")
            || register.path(&["InternalInfo", "GeneratedType"]).is_some()
        {
            return Ok(None);
        }
    }
    let original = XmlReader::from_slice(bytes)?;
    let object = metadata_object(&original, version, "InformationRegister")?;
    let properties = required_child(object, "Properties")?;
    validate_scope(properties)?;
    if property(properties, "ObjectBelonging")?.as_deref() != Some("Adopted")
        || child(object, "InternalInfo")?.is_some_and(contains_generated_types)
    {
        return Ok(None);
    }
    let (bytes, generated_ids) = if let Some(witness) = witness {
        let reference = XmlReader::from_slice(&read_witness(witness, relative)?)?;
        complete(&original, &reference, version)?
    } else {
        let identity = adopted_register(object)?;
        let register = base
            .and_then(|base| base.object_refs.get(&identity.base_uuid.to_string()))
            .and_then(|name| name.strip_prefix("InformationRegister."));
        ensure!(
            register.is_some_and(|name| !name.is_empty() && !name.contains('.')),
            "main configuration has no information register with adopted UUID {}",
            identity.base_uuid
        );
        materialize_types(&original, object, &identity, |_, _| {
            // AdoptedBasicMdObjectInitializer.initProducedTypes calls
            // UUID.randomUUID separately for TypeId and ValueTypeId.
            Ok([Uuid::new_v4(), Uuid::new_v4()])
        })?
    };
    if let Some(id) = ids.intersection(&generated_ids).next() {
        bail!("duplicate generated type UUID {id}");
    }
    ids.extend(generated_ids);
    Ok(Some(bytes))
}

/// EDT may omit the register's own generated IDs. Reconstruct exactly that
/// block from a validated readback, then compare the entire descriptor.
pub(crate) fn matches_sparse_register(
    path: &str,
    source: &[u8],
    exported: &[u8],
    main: Option<&ResolvedIndexes>,
    version: InfobaseConfigSourceVersion,
) -> bool {
    let Some(main) = main else { return false };
    if !path
        .strip_prefix("InformationRegisters/")
        .is_some_and(|file| !file.contains('/') && file.ends_with(".xml"))
    {
        return false;
    }
    let (Ok(source), Ok(exported_xml)) = (
        XmlReader::from_slice(source),
        XmlReader::from_slice(exported),
    ) else {
        return false;
    };
    let Ok((expected, ids)) = complete(&source, &exported_xml, version) else {
        return false;
    };
    !ids.iter()
        .any(|id| main.type_index.contains_key(&id.to_string()))
        && expected == exported
}

fn read_witness(root: &Path, relative: &Path) -> Result<Vec<u8>> {
    let path = root.join(relative).canonicalize().with_context(|| {
        format!(
            "missing descriptor {} in --extension-source",
            relative.display()
        )
    })?;
    ensure!(
        path.starts_with(root) && path.is_file(),
        "extension reference descriptor {} is outside its XML tree",
        relative.display()
    );
    Ok(fs::read(path)?)
}

fn configuration_identity(
    document: &XmlDocument,
    version: InfobaseConfigSourceVersion,
) -> Result<(Uuid, String, String)> {
    let object = metadata_object(document, version, "Configuration")?;
    let properties = required_child(object, "Properties")?;
    validate_scope(properties)?;
    Ok((
        parse_uuid(attribute(object, "uuid"))?,
        property(properties, "ConfigurationExtensionPurpose")?
            .context("--extension-source requires a configuration extension")?,
        property(properties, "ConfigurationExtensionCompatibilityMode")?
            .context("extension compatibility mode is missing")?,
    ))
}

#[derive(PartialEq, Eq)]
struct AdoptedRegister {
    uuid: Uuid,
    base_uuid: Uuid,
    name: String,
}

fn adopted_register(object: &XmlElement) -> Result<AdoptedRegister> {
    let properties = required_child(object, "Properties")?;
    validate_scope(properties)?;
    ensure!(
        property(properties, "ObjectBelonging")?.as_deref() == Some("Adopted"),
        "information register is not adopted"
    );
    let uuid = parse_uuid(attribute(object, "uuid"))?;
    let base_uuid = property(properties, "ExtendedConfigurationObject")?;
    let base_uuid = parse_uuid(base_uuid.as_deref())?;
    ensure!(uuid != base_uuid, "information register adopts itself");
    Ok(AdoptedRegister {
        uuid,
        base_uuid,
        name: property(properties, "Name")?.context("information register name is missing")?,
    })
}

fn complete(
    source: &XmlDocument,
    witness: &XmlDocument,
    version: InfobaseConfigSourceVersion,
) -> Result<(Vec<u8>, BTreeSet<Uuid>)> {
    let object = metadata_object(source, version, "InformationRegister")?;
    let reference = metadata_object(witness, version, "InformationRegister")?;
    let identity = adopted_register(object)?;
    ensure!(
        identity == adopted_register(reference)?,
        "extension reference has a different adopted information register identity"
    );
    let reference_info = required_child(reference, "InternalInfo")?;
    validate_scope(reference_info)?;
    let references = elements(reference_info)
        .filter(|element| element.name().local() == "GeneratedType")
        .collect::<Vec<_>>();
    ensure!(
        references.len() == INFORMATION_REGISTER_GENERATED_TYPES.len(),
        "extension reference lacks a complete set of generated register types"
    );
    materialize_types(source, object, &identity, |category, name| {
        let mut candidates = references.iter().filter(|element| {
            element.name().raw() == "xr:GeneratedType"
                && attribute(element, "category") == Some(category)
                && attribute(element, "name") == Some(name)
        });
        let candidate = candidates
            .next()
            .with_context(|| format!("extension reference lacks {name}"))?;
        ensure!(
            candidates.next().is_none(),
            "duplicate generated type {name}"
        );
        witnessed_pair(candidate)
    })
}

fn materialize_types(
    source: &XmlDocument,
    object: &XmlElement,
    identity: &AdoptedRegister,
    mut ids_for: impl FnMut(&str, &str) -> Result<[Uuid; 2]>,
) -> Result<(Vec<u8>, BTreeSet<Uuid>)> {
    let old_info = child(object, "InternalInfo")?;
    ensure!(
        !old_info.is_some_and(contains_generated_types),
        "generated types are already present"
    );
    if let Some(info) = old_info {
        validate_scope(info)?;
    }
    let mut ids = BTreeSet::new();
    let mut generated = Vec::new();
    for &category in INFORMATION_REGISTER_GENERATED_TYPES {
        let name = format!("InformationRegister{category}.{}", identity.name);
        let mut pair = Vec::new();
        for (key, id) in ["xr:TypeId", "xr:ValueId"]
            .into_iter()
            .zip(ids_for(category, &name)?)
        {
            ensure!(
                id != identity.uuid && id != identity.base_uuid && ids.insert(id),
                "duplicate generated type UUID {id}"
            );
            pair.extend([
                indentation(4),
                XmlNode::Element(XmlElement::with_parts(
                    QName::new(key).map_err(anyhow::Error::msg)?,
                    Vec::new(),
                    vec![XmlNode::Text(XmlText::new(id.to_string()))],
                )),
            ]);
        }
        pair.push(indentation(3));
        generated.extend([
            indentation(3),
            XmlNode::Element(XmlElement::with_parts(
                QName::new("xr:GeneratedType").map_err(anyhow::Error::msg)?,
                vec![
                    Attribute::ordinary(QName::new("name").map_err(anyhow::Error::msg)?, name),
                    Attribute::ordinary(
                        QName::new("category").map_err(anyhow::Error::msg)?,
                        category,
                    ),
                ],
                pair,
            )),
        ]);
    }

    let old_children = old_info.map_or(&[][..], XmlElement::children);
    if old_children.is_empty() {
        generated.push(indentation(2));
    } else {
        generated.extend_from_slice(old_children);
    }
    let info = match old_info {
        Some(info) => info.with_children(generated),
        None => XmlElement::with_parts(
            QName::new("InternalInfo").map_err(anyhow::Error::msg)?,
            Vec::new(),
            generated,
        ),
    };
    let mut fields = Vec::with_capacity(object.children().len() + usize::from(old_info.is_none()));
    for node in object.children() {
        match node {
            XmlNode::Element(element) if element.name().raw() == "InternalInfo" => {
                fields.push(XmlNode::Element(info.clone()));
            }
            XmlNode::Element(element)
                if old_info.is_none() && element.name().raw() == "Properties" =>
            {
                fields.extend([XmlNode::Element(info.clone()), indentation(2), node.clone()]);
            }
            _ => fields.push(node.clone()),
        }
    }
    let object_with_types = XmlNode::Element(object.with_children(fields));
    let root = source.root().with_children(
        source
            .root()
            .children()
            .iter()
            .map(|node| {
                if matches!(node, XmlNode::Element(element) if std::ptr::eq(element, object)) {
                    object_with_types.clone()
                } else {
                    node.clone()
                }
            })
            .collect(),
    );
    Ok((
        XmlWriter::to_vec(&source.with_root(root), LexicalPolicy::Preserve)?,
        ids,
    ))
}

fn witnessed_pair(element: &XmlElement) -> Result<[Uuid; 2]> {
    let mut ordinary = 0;
    for attribute in element.attributes() {
        if let AttributeKind::Ordinary(name) = attribute.kind() {
            ensure!(
                matches!(name.raw(), "name" | "category"),
                "unexpected GeneratedType attribute"
            );
            ordinary += 1;
        } else {
            validate_witness_namespace(attribute)?;
        }
    }
    ensure!(ordinary == 2, "missing GeneratedType attributes");
    let mut members = element.children().iter().filter(|node| {
        !matches!(node, XmlNode::Text(text) if text.value().bytes().all(|byte| matches!(byte, b' ' | b'\n' | b'\r' | b'\t')))
    });
    let (Some(XmlNode::Element(type_id)), Some(XmlNode::Element(value_id)), None) =
        (members.next(), members.next(), members.next())
    else {
        bail!("GeneratedType must contain only TypeId and ValueId");
    };
    ensure!(
        type_id.name().raw() == "xr:TypeId" && value_id.name().raw() == "xr:ValueId",
        "GeneratedType must contain TypeId followed by ValueId"
    );
    Ok([witnessed_uuid(type_id)?, witnessed_uuid(value_id)?])
}

fn witnessed_uuid(element: &XmlElement) -> Result<Uuid> {
    for attribute in element.attributes() {
        validate_witness_namespace(attribute)
            .with_context(|| format!("unexpected {} attribute", element.name().raw()))?;
    }
    let value = scalar(element)?;
    parse_uuid(Some(&value))
}

fn validate_witness_namespace(attribute: &Attribute) -> Result<()> {
    let expected = match attribute.kind() {
        AttributeKind::Namespace(None) => METADATA_NAMESPACE,
        AttributeKind::Namespace(Some(prefix)) if prefix == "xr" => READABLE_NAMESPACE,
        _ => bail!("only the metadata and readable XML namespaces may be redeclared"),
    };
    ensure!(
        attribute.value() == expected,
        "extension witness rebinds a metadata namespace"
    );
    Ok(())
}

fn metadata_object<'a>(
    document: &'a XmlDocument,
    version: InfobaseConfigSourceVersion,
    kind: &str,
) -> Result<&'a XmlElement> {
    let root = document.root();
    ensure!(
        root.name().raw() == "MetaDataObject"
            && attribute(root, "version") == Some(version.as_str())
            && namespace(root, None) == Some(METADATA_NAMESPACE)
            && namespace(root, Some("xr")) == Some(READABLE_NAMESPACE),
        "extension reference and source require matching Designer XML dialects"
    );
    let mut children = elements(root);
    let first = children.next().context("empty metadata descriptor")?;
    ensure!(
        first.name().raw() == kind && children.next().is_none(),
        "expected {kind} metadata"
    );
    validate_scope(first)?;
    Ok(first)
}

fn validate_scope(element: &XmlElement) -> Result<()> {
    for (prefix, expected) in [(None, METADATA_NAMESPACE), (Some("xr"), READABLE_NAMESPACE)] {
        ensure!(
            namespace(element, prefix).is_none_or(|actual| actual == expected),
            "extension witness rebinds a metadata namespace"
        );
    }
    Ok(())
}

fn contains_generated_types(info: &XmlElement) -> bool {
    elements(info).any(|element| element.name().local() == "GeneratedType")
}

fn elements(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(element) => Some(element),
        _ => None,
    })
}

fn child<'a>(parent: &'a XmlElement, name: &str) -> Result<Option<&'a XmlElement>> {
    let mut children = elements(parent).filter(|element| element.name().raw() == name);
    let first = children.next();
    ensure!(children.next().is_none(), "duplicate {name}");
    Ok(first)
}

fn required_child<'a>(parent: &'a XmlElement, name: &str) -> Result<&'a XmlElement> {
    child(parent, name)?.with_context(|| format!("{name} is missing"))
}

fn property(parent: &XmlElement, name: &str) -> Result<Option<String>> {
    child(parent, name)?.map(scalar).transpose()
}

fn scalar(element: &XmlElement) -> Result<String> {
    validate_scope(element)?;
    let mut value = String::new();
    for node in element.children() {
        match node {
            XmlNode::Text(text) => value.push_str(text.value()),
            XmlNode::CData(text) => value.push_str(text.value()),
            _ => bail!("unexpected content in {}", element.name().raw()),
        }
    }
    Ok(value.trim().to_owned())
}

fn attribute<'a>(element: &'a XmlElement, name: &str) -> Option<&'a str> {
    element.attributes().iter().find_map(|attribute| {
        matches!(attribute.kind(), AttributeKind::Ordinary(qname) if qname.raw() == name)
            .then_some(attribute.value())
    })
}

fn namespace<'a>(element: &'a XmlElement, prefix: Option<&str>) -> Option<&'a str> {
    element.attributes().iter().find_map(|attribute| {
        matches!(attribute.kind(), AttributeKind::Namespace(name) if name.as_deref() == prefix)
            .then_some(attribute.value())
    })
}

fn parse_uuid(value: Option<&str>) -> Result<Uuid> {
    let parsed = Uuid::parse_str(value.context("missing identity UUID")?)?;
    ensure!(!parsed.is_nil(), "nil identity UUID");
    Ok(parsed)
}

fn indentation(depth: usize) -> XmlNode {
    XmlNode::Text(XmlText::new(format!("\r\n{}", "\t".repeat(depth))))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION: InfobaseConfigSourceVersion = InfobaseConfigSourceVersion::V2_20;
    const SOURCE: &str = include_str!(
        "../../crates/ibcmd-edt/tests/fixtures/extension-adoption/sparse-register/designer-sparse.xml"
    );
    const REFERENCE: &str = include_str!(
        "../../crates/ibcmd-edt/tests/fixtures/extension-adoption/sparse-register/designer-reference.xml"
    );

    #[test]
    fn restores_the_existing_extension_ids_without_replacing_source_properties() {
        let native_lines = |xml: &str| xml.replace("\r\n", "\n").replace('\n', "\r\n");
        let source = native_lines(SOURCE);
        let reference = native_lines(REFERENCE);
        let source = XmlReader::from_slice(source.as_bytes()).unwrap();
        let reference_document = XmlReader::from_slice(reference.as_bytes()).unwrap();
        let (compiled, ids) = complete(&source, &reference_document, VERSION).unwrap();
        assert_eq!(ids.len(), 14);
        assert_eq!(
            String::from_utf8(compiled).unwrap(),
            reference.replace("older reference", "source edit")
        );
    }

    #[test]
    fn rejects_identity_metadata_discarded_by_regeneration() {
        let source = XmlReader::from_slice(SOURCE.as_bytes()).unwrap();
        let reference = REFERENCE.replacen(
            r#" version="2.20">"#,
            r#" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">"#,
            1,
        );
        for (before, after) in [
            (
                r#"category="Record">"#,
                r#"category="Record" other="value">"#,
            ),
            ("<xr:ValueId>", r#"<xr:ValueId xsi:nil="true">"#),
            ("<xr:TypeId>", r#"<xr:TypeId flag="true">"#),
            ("<xr:TypeId>", "<xr:Extra/><xr:TypeId>"),
            ("<xr:TypeId>", "unrecognized body text<xr:TypeId>"),
            ("<xr:TypeId>", "<!--not a member--><xr:TypeId>"),
        ] {
            assert!(reference.contains(before));
            let altered = reference.replacen(before, after, 1);
            let witness = XmlReader::from_slice(altered.as_bytes()).unwrap();
            assert!(complete(&source, &witness, VERSION).is_err(), "{after}");
        }
    }

    #[test]
    fn requires_configuration_properties_in_metadata_namespace() {
        let configuration = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
  <Configuration uuid="d1000000-0000-4000-8000-0000000000e1">
    <Properties>
      <ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>
      <ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>
    </Properties>
  </Configuration>
</MetaDataObject>"#;
        let original = XmlReader::from_slice(configuration.as_bytes()).unwrap();
        assert!(configuration_identity(&original, VERSION).is_ok());
        let rebound = configuration.replace("<Properties>", r#"<Properties xmlns="urn:foreign">"#);
        let witness = XmlReader::from_slice(rebound.as_bytes()).unwrap();
        assert!(configuration_identity(&witness, VERSION).is_err());
    }

    #[test]
    fn rejects_mismatching_and_incomplete_witnesses() {
        let source = XmlReader::from_slice(SOURCE.as_bytes()).unwrap();
        for (needle, change) in [
            (
                "<ExtendedConfigurationObject>b1000000",
                "<ExtendedConfigurationObject>f1000000",
            ),
            (
                "<Name>ProbeSparseHistory</Name>",
                "<Name>SomethingElse</Name>",
            ),
            ("uuid=\"d1000000", "uuid=\"b1000000"),
            ("category=\"Record\"", "category=\"Unknown\""),
            (
                "a1000000-0000-4000-8000-00000000e002",
                "a1000000-0000-4000-8000-00000000e001",
            ),
            ("<xr:ValueId>", "<xr:ValueId xmlns:xr=\"urn:unexpected\">"),
        ] {
            assert!(REFERENCE.contains(needle));
            let changed = REFERENCE.replacen(needle, change, 1);
            let witness = XmlReader::from_slice(changed.as_bytes()).unwrap();
            assert!(complete(&source, &witness, VERSION).is_err(), "{change}");
        }
        let witness = XmlReader::from_slice(REFERENCE.as_bytes()).unwrap();
        assert!(complete(&witness, &witness, VERSION).is_err());
    }
}
