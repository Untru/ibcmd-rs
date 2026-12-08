//! The XML projection of a checked, module-only adopted managed form.
//!
//! Its own layout and its BaseForm start with the same measured main-form
//! layout. The extension's module is the only authored body. The CFE
//! compiler must verify the derived Form.xml as well as the input BSL.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use ibcmd_xml::{
    Attribute, AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlText,
    XmlWriter,
};

use crate::metadata_model::xml::{Element, MetadataXml};
use crate::mssql_dump::extension::ResolvedIndexes;

mod types;

pub(crate) type ProjectedForms = BTreeMap<PathBuf, Arc<Vec<u8>>>;

#[derive(Default)]
pub(crate) struct PreparedForms {
    pub layouts: ProjectedForms,
    pub failures: Vec<(PathBuf, anyhow::Error)>,
}

fn property<'a>(element: &'a Element, name: &'static str) -> Result<Option<&'a str>> {
    let mut values = element.children_named(name);
    let value = values.next();
    ensure!(values.next().is_none(), "adopted form has duplicate {name}");
    Ok(value.map(|field| field.text.as_str()))
}

fn exact_uuid(value: Option<&str>, role: &str) -> Result<uuid::Uuid> {
    let value = value.with_context(|| format!("missing {role} UUID"))?;
    let uuid = uuid::Uuid::parse_str(value).with_context(|| format!("invalid {role} UUID"))?;
    ensure!(!uuid.is_nil(), "nil {role} UUID");
    Ok(uuid)
}

pub(crate) fn adopted_form_base_uuid(metadata_xml: &[u8]) -> Result<Option<String>> {
    let document = MetadataXml::parse(metadata_xml)?;
    let object = document.object()?;
    if !matches!(object.name.as_str(), "Form" | "CommonForm") {
        return Ok(None);
    }
    let properties = object
        .child("Properties")
        .context("form lacks Properties")?;
    if property(properties, "ObjectBelonging")? != Some("Adopted") {
        return Ok(None);
    }
    let Some(base) = property(properties, "ExtendedConfigurationObject")? else {
        return Ok(None);
    };
    let own = exact_uuid(object.attr("uuid"), "adopted form")?;
    let base = exact_uuid(Some(base), "main form")?;
    ensure!(own != base, "an adopted form cannot extend itself");
    Ok(Some(base.to_string()))
}

pub(crate) fn is_adopted_extended_managed_form(metadata_xml: &[u8]) -> Result<bool> {
    if adopted_form_base_uuid(metadata_xml)?.is_none() {
        return Ok(false);
    }
    let document = MetadataXml::parse(metadata_xml)?;
    let object = document.object()?;
    let properties = object
        .child("Properties")
        .context("form lacks Properties")?;
    if property(properties, "FormType")? != Some("Managed") {
        return Ok(false);
    }
    let Some(info) = object.child("InternalInfo") else {
        return Ok(false);
    };
    for entry in info.children_named("PropertyState") {
        if property(entry, "Property")? == Some("Form") {
            return Ok(property(entry, "State")? == Some("Extended"));
        }
    }
    Ok(false)
}

fn requires_projection(descriptor: &Path) -> Result<bool> {
    let body_dir = descriptor.with_extension("").join("Ext");
    Ok(
        !body_dir.join("Form.xml").try_exists()?
            && body_dir.join("Form/Module.bsl").try_exists()?,
    )
}

pub(crate) fn prepare(
    descriptors: &[(PathBuf, Arc<Vec<u8>>)],
    base: &ResolvedIndexes,
    version: &str,
) -> PreparedForms {
    let mut prepared = PreparedForms::default();
    let Some(main_root) = base.main_source_root.as_deref() else {
        return prepared;
    };
    for (path, bytes) in descriptors {
        let is_form = path
            .components()
            .any(|part| matches!(part.as_os_str().to_str(), Some("Forms" | "CommonForms")));
        if !is_form {
            continue;
        }
        let result = (|| {
            if !requires_projection(path)? {
                return Ok(());
            }
            let Some(base_uuid) = adopted_form_base_uuid(bytes)? else {
                return Ok(());
            };
            let Some(source) = base.form_sources.get(&base_uuid) else {
                return Ok(());
            };
            let body = project_body(path, bytes, source, main_root, &base_uuid, version, base)?;
            let target = path.with_extension("").join("Ext/Form.xml");
            let std::collections::btree_map::Entry::Vacant(entry) = prepared.layouts.entry(target)
            else {
                anyhow::bail!("ambiguous derived form path");
            };
            entry.insert(Arc::new(body));
            Ok(())
        })();
        if let Err(error) = result {
            prepared.failures.push((path.clone(), error));
        }
    }
    prepared
}

fn verify_body_owner(descriptor: &[u8], base_uuid: &str, version: &str) -> Result<()> {
    let document = MetadataXml::parse(descriptor)?;
    let object = document.object()?;
    let properties = object
        .child("Properties")
        .context("main form lacks Properties")?;
    let own = exact_uuid(object.attr("uuid"), "main form")?;
    ensure!(
        document.version() == Some(version)
            && matches!(object.name.as_str(), "Form" | "CommonForm")
            && property(properties, "ObjectBelonging")? != Some("Adopted")
            && property(properties, "ExtendedConfigurationObject")?.is_none()
            && property(properties, "FormType")? == Some("Managed")
            && own.to_string() == base_uuid,
        "main form descriptor does not match the exact inherited managed form UUID and XML dialect",
    );
    Ok(())
}

fn refuse_companion_assets(body_dir: &Path) -> Result<()> {
    let entries = match fs::read_dir(body_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let entry = entry?;
        ensure!(
            entry.file_name() == "Module.bsl" && entry.file_type()?.is_file(),
            "managed form has unsupported companion data: {}",
            entry.path().display(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_module_only_forms_are_checked_independently() {
        let root = crate::test_scratch::TestScratch::new("cfe-inherited-form-diagnostics");
        let base = ResolvedIndexes {
            main_source_root: Some(root.to_path_buf()),
            ..Default::default()
        };
        let descriptor = Arc::new(
            br#"<MetaDataObject version="2.20">
                <CommonForm uuid="a1000000-0000-4000-8000-000000000001">
                    <Properties>
                        <ObjectBelonging>Adopted</ObjectBelonging>
                        <ExtendedConfigurationObject>invalid-uuid</ExtendedConfigurationObject>
                    </Properties>
                </CommonForm>
            </MetaDataObject>"#
                .to_vec(),
        );
        let forms = ["First", "Second"].map(|name| {
            let base = root.join("CommonForms").join(name);
            let body = base.join("Ext/Form");
            fs::create_dir_all(&body).unwrap();
            fs::write(body.join("Module.bsl"), "// module-only adopted form").unwrap();
            (base.with_extension("xml"), descriptor.clone())
        });

        let prepared = prepare(&forms, &base, "2.20");
        assert!(prepared.layouts.is_empty());
        assert_eq!(prepared.failures.len(), 2);
        for ((path, error), (expected, _)) in prepared.failures.iter().zip(&forms) {
            assert_eq!(path, expected);
            assert!(format!("{error:#}").contains("invalid main form UUID"));
        }
    }
}

fn project_body(
    extension_descriptor_path: &Path,
    extension_descriptor: &[u8],
    main_form: &Path,
    main_root: &Path,
    base_uuid: &str,
    version: &str,
    base: &ResolvedIndexes,
) -> Result<Vec<u8>> {
    let extension = MetadataXml::parse(extension_descriptor)?;
    let object = extension.object()?;
    ensure!(
        extension.version() == Some(version)
            && object
                .path(&["Properties", "FormType"])
                .is_none_or(|kind| kind.text == "Managed"),
        "extension form does not declare the compatible managed form dialect",
    );
    let has_extended_form = object.child("InternalInfo").is_some_and(|info| {
        info.children_named("PropertyState").any(|state| {
            state.child_text("Property") == Some("Form")
                && state.child_text("State") == Some("Extended")
        })
    });
    ensure!(
        has_extended_form,
        "module-only adopted form does not declare Form as Extended"
    );
    let extension_ext = extension_descriptor_path.with_extension("").join("Ext");
    ensure!(
        !extension_ext.join("Form.bin").try_exists()?,
        "an ordinary form conflicts with the extension module"
    );
    refuse_companion_assets(&extension_ext.join("Form"))?;
    let main_ext = main_form.parent().context("main form lacks Ext folder")?;
    ensure!(
        !main_ext.join("Form.bin").try_exists()?,
        "main managed form also has an ordinary form body"
    );
    refuse_companion_assets(&main_ext.join("Form"))?;
    let main_descriptor = main_ext
        .parent()
        .context("main form lacks descriptor directory")?
        .with_extension("xml");
    let main_descriptor = fs::canonicalize(main_descriptor)?;
    ensure!(
        main_descriptor.starts_with(main_root),
        "main form descriptor resolves outside the supplied source"
    );
    verify_body_owner(&fs::read(main_descriptor)?, base_uuid, version)?;
    project_layout(&fs::read(main_form)?, version, base)
}

fn name(raw: &str) -> QName {
    QName::new(raw).expect("managed-form XML vocabulary")
}

fn project_layout(bytes: &[u8], version: &str, base: &ResolvedIndexes) -> Result<Vec<u8>> {
    let source = XmlReader::from_slice(bytes)?;
    let form = source.root();
    let version_attr = form.attributes().iter().find(|attribute| {
        matches!(attribute.kind(), AttributeKind::Ordinary(qname) if qname.raw() == "version")
    }).context("main layout has no version")?;
    ensure!(
        form.name().raw() == "Form"
            && version_attr.value() == version
            && form.attributes().iter().any(|attribute| {
                matches!(attribute.kind(), AttributeKind::Namespace(None))
                    && attribute.value() == "http://v8.1c.ru/8.3/xcf/logform"
            }),
        "main layout is not a managed form in the expected XML dialect",
    );
    let identified = types::bind_main_form_types(form, &base.type_index)?;
    let own = project_scope(&identified, false, true)?;
    let base = project_scope(&identified, true, false)?;
    let mut children = own.children().to_vec();
    if matches!(children.last(), Some(XmlNode::Text(text)) if text.value().trim().is_empty()) {
        children.pop();
    }
    children.push(XmlNode::Text(XmlText::new("\r\n\t")));
    children.push(XmlNode::Element(XmlElement::with_parts(
        name("BaseForm"),
        vec![version_attr.clone()],
        base.children().to_vec(),
    )));
    children.push(XmlNode::Text(XmlText::new("\r\n")));
    Ok(XmlWriter::to_vec(
        &source.with_root(own.with_children(children)),
        LexicalPolicy::Preserve,
    )?)
}

fn project_scope(element: &XmlElement, indent: bool, own: bool) -> Result<XmlElement> {
    let structural_whitespace = element
        .children()
        .iter()
        .any(|child| matches!(child, XmlNode::Element(_)))
        && !element.children().iter().any(|child| match child {
            XmlNode::Text(text) => !text.value().trim().is_empty(),
            XmlNode::CData(_) => true,
            _ => false,
        });
    let mut children = Vec::with_capacity(element.children().len());
    for child in element.children() {
        let member = match child {
            XmlNode::Element(child) => {
                ensure!(
                    child.name().local() != "BaseForm",
                    "main layout already carries an inherited form"
                );
                ensure!(!child.attributes().iter().any(|attribute| {
                    matches!(attribute.kind(), AttributeKind::Ordinary(qname) if qname.local() == "callType")
                }), "main layout carries an extension call type");
                let adapted = project_scope(child, indent, own)?;
                let inherited_handler = matches!(
                    (element.name().raw(), child.name().raw()),
                    ("Events", "Event")
                ) || own
                    && matches!(
                        (element.name().raw(), child.name().raw()),
                        ("Command", "Action")
                    );
                if inherited_handler {
                    let mut attributes = adapted.attributes().to_vec();
                    attributes.push(Attribute::ordinary(name("callType"), "Before"));
                    XmlNode::Element(XmlElement::with_parts(
                        adapted.name().clone(),
                        attributes,
                        adapted.children().to_vec(),
                    ))
                } else {
                    XmlNode::Element(adapted)
                }
            }
            XmlNode::Text(text)
                if indent && structural_whitespace && text.value().trim().is_empty() =>
            {
                XmlNode::Text(XmlText::new(text.value().replace('\n', "\n\t")))
            }
            _ => child.clone(),
        };
        children.push(member);
    }
    Ok(element.with_children(children))
}
