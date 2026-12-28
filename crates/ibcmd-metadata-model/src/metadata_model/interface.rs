//! Strict XML validation and layout probe for legacy `Interface` descriptors.
//!
//! Row decode/encode and XML export are driven by `ibcmd-format-schema::interface`
//! and `ibcmd-ir` via `ir_codec::IrCodec::Interface`.

use anyhow::{Context, Result, ensure};
use ibcmd_format_schema::ProfileId;
use ibcmd_ir::ir::{IrObject, MapResolver};
use ibcmd_schema::interface::InterfaceLayout as Layout;

use super::ObjectXml;
use super::brace::Brace;
use super::export::{atom, list};

#[doc(hidden)]
pub struct Interface {
    ir: IrObject,
}

/// Check expanded names, dialect, attributes, and strict property structure on
/// the original XML bytes before decoding into IR.
pub(crate) fn validate_source(bytes: &[u8], version: &str) -> Result<()> {
    use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
    type Scope = std::collections::BTreeMap<Option<String>, String>;
    fn visit(node: &XmlElement, parent: &Scope, localized: bool) -> Result<()> {
        let mut scope = parent.clone();
        for attr in node.attributes() {
            if let AttributeKind::Namespace(prefix) = attr.kind() {
                scope.insert(prefix.clone(), attr.value().into());
            }
        }
        let uri = scope
            .get(&node.name().prefix().map(str::to_owned))
            .map(String::as_str);
        let expected = if localized {
            "http://v8.1c.ru/8.1/data/core"
        } else {
            "http://v8.1c.ru/8.3/MDClasses"
        };
        ensure!(
            uri == Some(expected),
            "Interface foreign or unbound namespace at {}",
            node.name().local()
        );
        for attr in node.attributes() {
            if let AttributeKind::Ordinary(name) = attr.kind() {
                ensure!(
                    name.prefix().is_none()
                        && matches!(
                            (node.name().local(), name.local()),
                            ("MetaDataObject", "version") | ("Interface", "uuid")
                        ),
                    "Interface unsupported XML attribute"
                );
            }
        }
        for child in node.children() {
            if let XmlNode::Element(child) = child {
                visit(child, &scope, localized || node.name().local() == "Synonym")?;
            }
        }
        Ok(())
    }
    let document = XmlReader::from_slice(bytes)?;
    let root = document.root();
    ensure!(
        root.name().local() == "MetaDataObject",
        "Interface invalid XML envelope"
    );
    let objects: Vec<_> = root
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Element(element) => Some(element),
            _ => None,
        })
        .collect();
    ensure!(
        objects.len() == 1 && objects[0].name().local() == "Interface",
        "Interface invalid XML root"
    );
    let versions: Vec<_> = root
        .attributes()
        .iter()
        .filter(|a| {
            matches!(a.kind(),
        AttributeKind::Ordinary(name) if name.local() == "version")
        })
        .collect();
    use ibcmd_platform::XmlFormat;
    let dialects = versions
        .first()
        .and_then(|v| XmlFormat::from_dialect(v.value()))
        .zip(XmlFormat::from_dialect(version));
    let supported = dialects.is_some_and(|(source, target)| {
        source == target || (source == XmlFormat::V2_20 && target == XmlFormat::V2_22)
    });
    ensure!(
        supported && versions.len() == 1,
        "Interface unsupported XML dialect"
    );
    visit(root, &Scope::new(), false)?;
    let doc = super::xml::MetadataXml::parse(bytes)?;
    let element = doc.object()?;
    validate_element(element)
}

/// Validates strict `Interface` element structure (no `<ChildObjects>`, exact
/// required properties, no duplicates, valid UUID/name/synonym languages).
pub(crate) fn validate_object_xml(object: &ObjectXml<'_>) -> Result<()> {
    validate_element(object.element)
}

fn validate_element(element: &super::xml::Element) -> Result<()> {
    ensure!(
        element.name == Layout::KIND,
        "Interface object kind differs"
    );
    let is_adopted = ibcmd_format_schema::interface::is_adopted_belonging(
        element.child("Properties").and_then(|props| {
            props.child_text(
                ibcmd_format_schema::md_object::OBJECT_BELONGING_FIELD
                    .xml
                    .tag,
            )
        }),
    );
    let valid_children = if is_adopted {
        element.children.iter().all(|child| {
            ibcmd_format_schema::interface::is_adopted_child_element(
                &child.name,
                child.attrs.is_empty() && child.text.trim().is_empty(),
            )
        })
    } else {
        element.children.len() == 1
    };
    ensure!(
        element.attrs.len() == 1
            && element.attr("uuid").is_some()
            && element.text.trim().is_empty()
            && valid_children,
        "Interface unsupported object attributes, text or children"
    );
    let p = element
        .child("Properties")
        .context("Interface missing Properties")?;
    ensure!(
        p.attrs.is_empty() && p.text.trim().is_empty(),
        "Interface invalid Properties"
    );
    if is_adopted {
        ensure!(
            p.children.iter().all(|child| {
                ibcmd_format_schema::interface::is_adopted_property_element(&child.name)
            }),
            "Interface requires Name, Synonym, Comment and Switchable"
        );
    } else {
        ensure!(
            p.children.len() == 4,
            "Interface requires Name, Synonym, Comment and Switchable"
        );
    }
    for name in ["Name", "Synonym", "Comment", "Switchable"] {
        ensure!(
            p.children_named(name).count() == 1,
            "Interface missing or duplicate {name}"
        );
        let v = p.child(name).context("Interface missing property")?;
        ensure!(
            v.attrs.is_empty(),
            "Interface {name} has unsupported attributes"
        );
        if name != "Synonym" {
            ensure!(v.children.is_empty(), "Interface {name} must be scalar");
        }
    }
    let synonym = p.child("Synonym").context("Interface missing Synonym")?;
    ensure!(
        synonym.text.trim().is_empty(),
        "Interface invalid Synonym text"
    );
    let mut languages = std::collections::BTreeSet::new();
    for entry in &synonym.children {
        ensure!(
            entry.name == "item"
                && entry.attrs.is_empty()
                && entry.text.trim().is_empty()
                && entry.children.len() == 2,
            "Interface invalid Synonym item"
        );
        for (field, name) in entry.children.iter().zip(["lang", "content"]) {
            ensure!(
                field.name == name && field.attrs.is_empty() && field.children.is_empty(),
                "Interface invalid Synonym {name}"
            );
        }
        let language = &entry.children[0].text;
        ensure!(
            !language.is_empty() && languages.insert(language),
            "Interface duplicate or empty synonym language"
        );
    }
    let uuid = uuid::Uuid::parse_str(element.attr("uuid").unwrap_or_default())
        .context("Interface invalid UUID")?;
    let name = p.child_text("Name").unwrap_or_default();
    ensure!(
        !uuid.is_nil() && !name.is_empty() && !name.contains('.'),
        "Interface nil identity or invalid metadata name"
    );
    super::parse_bool(p.child_text("Switchable").unwrap_or_default())?;
    Ok(())
}

impl Interface {
    /// Whether a stored row uses the Interface descriptor layout. Legacy
    /// configurations keep the root record of a form under the same numeric
    /// class, so a row that is not declared as an Interface counts as one only
    /// when its layout matches this profile.
    #[doc(hidden)]
    pub fn matches_descriptor_layout(row: &Brace) -> bool {
        let Ok(outer) = list(row) else {
            return false;
        };
        if outer.len() != Layout::OUTER_ARITY
            || !Self::atom_equals(&outer[0], "1")
            || !Self::atom_equals(&outer[Layout::CHILD_COUNT], "0")
        {
            return false;
        }
        let Ok(body) = list(&outer[Layout::PAYLOAD]) else {
            return false;
        };
        body.len() == Layout::BODY_ARITY
            && Self::atom_equals(&body[0], &Layout::RECORD_CODE.to_string())
            && Self::atom_equals(&body[Layout::RESERVED], "1")
    }

    fn atom_equals(node: &Brace, expected: &str) -> bool {
        atom(node).map(|value| value == expected).unwrap_or(false)
    }

    #[doc(hidden)]
    pub fn from_brace(row: &Brace) -> Result<Self> {
        let ir = ibcmd_ir::brace_codec::decode_interface_row(
            row,
            ProfileId::V8_3_27,
            &MapResolver::default(),
        )
        .context("Interface descriptor")?;
        Ok(Self { ir })
    }

    /// Reuse the strict preflight result for the same physical descriptor.
    pub fn names_and_xml(&self, version: &str) -> Result<(super::export::ObjectNames, String)> {
        use super::export::ModelNames;
        let xml = ibcmd_ir::xml_codec::encode_metadata_xml(
            &self.ir,
            super::profile_for_version(version)?,
        )?;
        Ok((self.ir.names()?, xml))
    }
}
