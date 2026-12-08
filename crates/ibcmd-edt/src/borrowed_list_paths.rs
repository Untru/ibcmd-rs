//! Projects confirmed fields of an adopted register onto its default lists.
use std::{collections::BTreeSet, fs, io::ErrorKind, path::Path};

use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{XmlElement, XmlNode, XmlReader, XmlText};

use crate::{
    EdtError,
    borrowed_languages::{attribute, child, leaf_text, namespace, required_text, serialize},
};

const REGISTER: &str = "InformationRegister";
const FORM_NS: &str = "http://v8.1c.ru/8.3/xcf/logform";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

pub(crate) fn write(
    base: &Path,
    owner: &Path,
    name: &str,
    base_id: ObjectUuid,
) -> Result<(), EdtError> {
    crate::disk::ordinary(base, true)?;
    let registers = base.join("InformationRegisters");
    match fs::symlink_metadata(&registers) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(EdtError::source(error)),
        Ok(_) => crate::disk::ordinary(&registers, true)?,
    }
    let path = registers.join(format!("{name}.xml"));
    let Some(bytes) = read_optional(&path)? else {
        return Ok(());
    };
    let descriptor = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
    let Some(register) = child(descriptor.root(), REGISTER)? else {
        return Ok(());
    };
    // Only the register actually named by the extension's adoption can
    // provide inherited fields. The same name alone does not identify it.
    if attribute(register, "uuid").and_then(|id| ObjectUuid::parse(id).ok()) != Some(base_id) {
        return Ok(());
    }
    let Some(children) = child(register, "ChildObjects")? else {
        return Ok(());
    };
    let fields = inherited_fields(children)?;
    if fields.is_empty() {
        return Ok(());
    }
    let forms = owner.join("Forms");
    let entries = match fs::read_dir(&forms) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(EdtError::source(error)),
    };
    let table = format!("{REGISTER}.{name}");
    for entry in entries {
        let entry = entry.map_err(EdtError::source)?;
        if !entry.file_type().map_err(EdtError::source)?.is_dir() {
            continue;
        }
        let path = entry.path().join("Ext/Form.xml");
        if let Some(bytes) = read_optional(&path)?
            && let Some(projected) = project(&bytes, &table, &fields)?
        {
            fs::write(path, projected).map_err(EdtError::source)?;
        }
    }
    Ok(())
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, EdtError> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            crate::disk::ordinary(path, false)?;
            fs::read(path).map(Some).map_err(EdtError::source)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(EdtError::new(format!("{}: {error}", path.display()))),
    }
}

fn elements(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(element) => Some(element),
        _ => None,
    })
}

fn inherited_fields(children: &XmlElement) -> Result<BTreeSet<String>, EdtError> {
    let mut fields = BTreeSet::new();
    for field in elements(children)
        .filter(|node| matches!(node.name().raw(), "Dimension" | "Resource" | "Attribute"))
    {
        let properties = child(field, "Properties")?
            .ok_or_else(|| EdtError::new("register field has no Properties"))?;
        // Some compatibility modes exclude password fields from the list
        // provider. Their presence in metadata does not prove availability.
        if child(properties, "PasswordMode")?
            .map(leaf_text)
            .transpose()?
            .is_some_and(|value| matches!(value.as_str(), "true" | "1"))
        {
            continue;
        }
        fields.insert(required_text(properties, "Name")?);
    }
    Ok(fields)
}

fn project(
    xml: &[u8],
    main_table: &str,
    fields: &BTreeSet<String>,
) -> Result<Option<Vec<u8>>, EdtError> {
    let document = XmlReader::from_slice(xml).map_err(EdtError::source)?;
    let root = document.root();
    if root.name().raw() != "Form"
        || namespace(&[root], None) != Some(FORM_NS)
        || namespace(&[root], Some("xsi")) != Some(XSI)
    {
        return Ok(None);
    }
    let (Some(attributes), Some(items)) = (child(root, "Attributes")?, child(root, "ChildItems")?)
    else {
        return Ok(None);
    };
    let mut lists = BTreeSet::new();
    for attr in elements(attributes).filter(|attr| attr.name().raw() == "Attribute") {
        let (Some(name), Some(settings)) = (attribute(attr, "name"), child(attr, "Settings")?)
        else {
            continue;
        };
        if attribute(settings, "xsi:type") == Some("DynamicList")
            && child(settings, "MainTable")?
                .map(leaf_text)
                .transpose()?
                .as_deref()
                == Some(main_table)
            && child(settings, "QueryText")?.is_none()
            && child(settings, "CustomQuery")?
                .map(leaf_text)
                .transpose()?
                .as_deref()
                .is_none_or(|value| value == "false")
        {
            lists.insert(name);
        }
    }
    if lists.is_empty() {
        return Ok(None);
    }
    let mut changed = false;
    let replaced = restore_paths(items, &lists, fields, &mut changed);
    if !changed {
        return Ok(None);
    }
    let root = crate::borrowed_languages::replace_child(root, replaced);
    serialize(&document.with_root(root)).map(Some)
}

fn restore_paths(
    item: &XmlElement,
    lists: &BTreeSet<&str>,
    fields: &BTreeSet<String>,
    changed: &mut bool,
) -> XmlElement {
    if item.name().raw() == "DataPath"
        && let [XmlNode::Text(text)] = item.children()
        && let Some(path) = text.value().strip_prefix('~')
        && let Some((list, field)) = path.split_once('.')
        && lists.contains(list)
        && fields.contains(field)
    {
        *changed = true;
        return item.with_children(vec![XmlNode::Text(XmlText::new(path))]);
    }
    item.with_children(
        item.children()
            .iter()
            .map(|node| match node {
                XmlNode::Element(child) => {
                    XmlNode::Element(restore_paths(child, lists, fields, changed))
                }
                _ => node.clone(),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_field_presence_does_not_prove_list_availability() {
        let xml = br#"<ChildObjects>
          <Dimension><Properties><Name>Product</Name></Properties></Dimension>
          <Attribute><Properties><Name>Secret</Name><PasswordMode>true</PasswordMode></Properties></Attribute>
        </ChildObjects>"#;
        let doc = XmlReader::from_slice(xml).unwrap();
        assert_eq!(
            inherited_fields(doc.root()).unwrap(),
            BTreeSet::from(["Product".into()])
        );
    }

    #[test]
    fn adopted_default_list_keeps_inherited_field_paths() {
        let form = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
            xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
            <ChildItems><Table name="List"><DataPath>List</DataPath><ChildItems>
                <LabelField name="Product"><DataPath>~List.Product</DataPath></LabelField>
                <LabelField name="Unknown"><DataPath>~List.Unknown</DataPath></LabelField>
                <LabelField name="Nested"><DataPath>~List.Product.Ref</DataPath></LabelField>
                <LabelField name="Custom"><DataPath>~Custom.Product</DataPath></LabelField>
                <LabelField name="Other"><DataPath>~Other.Product</DataPath></LabelField>
            </ChildItems></Table></ChildItems>
            <Attributes>
                <Attribute name="List"><Settings xsi:type="DynamicList">
                    <MainTable>InformationRegister.Probe</MainTable>
                </Settings></Attribute>
                <Attribute name="Custom"><Settings xsi:type="DynamicList">
                    <MainTable>InformationRegister.Probe</MainTable>
                    <CustomQuery>true</CustomQuery><QueryText>SELECT 1 AS Key</QueryText>
                </Settings></Attribute>
                <Attribute name="Other"><Settings xsi:type="DynamicList">
                    <MainTable>InformationRegister.Other</MainTable>
                </Settings></Attribute>
            </Attributes>
        </Form>"#;
        let fields = BTreeSet::from(["Product".into()]);
        let output = project(form, "InformationRegister.Probe", &fields)
            .unwrap()
            .expect("projection should restore the base field");
        let result = String::from_utf8(output).unwrap();
        assert!(result.contains("<DataPath>List.Product</DataPath>"));
        for unaffected in [
            "List.Unknown",
            "List.Product.Ref",
            "Custom.Product",
            "Other.Product",
        ] {
            assert!(result.contains(&format!("<DataPath>~{unaffected}</DataPath>")));
        }
        assert!(
            project(result.as_bytes(), "InformationRegister.Probe", &fields)
                .unwrap()
                .is_none()
        );
    }
}
