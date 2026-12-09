//! Projects confirmed fields of an adopted metadata object onto its default lists.
use std::{collections::BTreeSet, fs, io::ErrorKind, path::Path};

use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{XmlElement, XmlNode, XmlReader, XmlText};

use crate::{
    EdtError,
    borrowed_languages::{attribute, child, leaf_text, namespace, required_text, serialize},
};

const MD_NS: &str = "http://v8.1c.ru/8.3/MDClasses";
const XR_NS: &str = "http://v8.1c.ru/8.3/xcf/readable";
const FORM_NS: &str = "http://v8.1c.ru/8.3/xcf/logform";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

pub(crate) fn write(
    base: &Path,
    owner: &Path,
    kind: &str,
    name: &str,
    base_id: ObjectUuid,
) -> Result<(), EdtError> {
    let directory = match kind {
        "InformationRegister" => "InformationRegisters",
        "Catalog" => "Catalogs",
        "Document" => "Documents",
        "ExchangePlan" => "ExchangePlans",
        _ => return Ok(()),
    };
    crate::disk::ordinary(base, true)?;
    let base_objects = base.join(directory);
    match fs::symlink_metadata(&base_objects) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(EdtError::source(error)),
        Ok(_) => crate::disk::ordinary(&base_objects, true)?,
    }
    let path = base_objects.join(format!("{name}.xml"));
    let Some(bytes) = read_optional(&path)? else {
        return Ok(());
    };
    let descriptor = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
    let fields = owner_fields(descriptor.root(), kind, name, base_id)?;
    if fields.is_empty() {
        return Ok(());
    }
    let forms = owner.join("Forms");
    let entries = match fs::read_dir(&forms) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(EdtError::source(error)),
    };
    let table = format!("{kind}.{name}");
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

fn owner_fields(
    descriptor: &XmlElement,
    kind: &str,
    name: &str,
    base_id: ObjectUuid,
) -> Result<BTreeSet<String>, EdtError> {
    let Some(object) = child(descriptor, kind)? else {
        return Ok(BTreeSet::new());
    };
    // The canonical object name alone does not prove which base was borrowed.
    if attribute(object, "uuid").and_then(|id| ObjectUuid::parse(id).ok()) != Some(base_id) {
        return Ok(BTreeSet::new());
    }
    if kind == "InformationRegister" {
        return child(object, "ChildObjects")?
            .map(|children| inherited_fields(children, &["Dimension", "Resource", "Attribute"]))
            .transpose()
            .map(Option::unwrap_or_default);
    }
    if descriptor.name().raw() != "MetaDataObject"
        || namespace(&[descriptor, object], None) != Some(MD_NS)
    {
        return Ok(BTreeSet::new());
    }
    let Some(properties) = child(object, "Properties")? else {
        return Ok(BTreeSet::new());
    };
    if namespace(&[descriptor, object, properties], None) != Some(MD_NS)
        || required_text(properties, "Name")? != name
    {
        return Ok(BTreeSet::new());
    }
    if kind == "ExchangePlan" {
        // The form's ExchangePlanListPropertyInfoProvider exposes the
        // metadata attributes and the tabular sections of the main table.
        return child(object, "ChildObjects")?
            .filter(|children| namespace(&[descriptor, object, children], None) == Some(MD_NS))
            .map(|children| inherited_fields(children, &["Attribute", "TabularSection"]))
            .transpose()
            .map(Option::unwrap_or_default);
    }
    let mut fields = BTreeSet::new();
    let length_fields: &[(&str, &str)] = match kind {
        "Catalog" => &[("CodeLength", "Code"), ("DescriptionLength", "Description")],
        "Document" => &[("NumberLength", "Number")],
        _ => &[],
    };
    for &(property, field) in length_fields {
        let length = child(properties, property)?
            .filter(|value| {
                namespace(&[descriptor, object, properties, value], None) == Some(MD_NS)
            })
            .map(leaf_text)
            .transpose()?;
        if length
            .as_deref()
            .and_then(|value| value.parse::<u32>().ok())
            .is_some_and(|value| value > 0)
        {
            fields.insert(field.into());
        }
    }
    if kind == "Catalog"
        && let Some(owners) = child(properties, "Owners")?
        && namespace(&[descriptor, object, properties, owners], None) == Some(MD_NS)
        && elements(owners).any(|item| {
            let frames = [descriptor, object, properties, owners, item];
            item.name().local() == "Item"
                && namespace(&frames, item.name().prefix()) == Some(XR_NS)
                && namespace(&frames, Some("xsi")) == Some(XSI)
                && attribute(item, "xsi:type")
                    .and_then(|value| value.split_once(':'))
                    .is_some_and(|(prefix, local)| {
                        local == "MDObjectRef" && namespace(&frames, Some(prefix)) == Some(XR_NS)
                    })
                && matches!(item.children(), [XmlNode::Text(value)]
                    if value.value().strip_prefix("Catalog.").is_some_and(|name| !name.is_empty()))
        })
    {
        fields.insert("Owner".into());
    }
    Ok(fields)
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

fn inherited_fields(
    children: &XmlElement,
    member_kinds: &[&str],
) -> Result<BTreeSet<String>, EdtError> {
    let mut fields = BTreeSet::new();
    for field in elements(children).filter(|node| member_kinds.contains(&node.name().raw())) {
        let section = field.name().raw() == "TabularSection";
        if section && namespace(&[children, field], None).is_some_and(|uri| uri != MD_NS) {
            continue;
        }
        let properties = child(field, "Properties")?
            .ok_or_else(|| EdtError::new("inherited field has no Properties"))?;
        if section
            && (namespace(&[children, field, properties], None).is_some_and(|uri| uri != MD_NS)
                || child(properties, "Name")?.is_some_and(|name| {
                    namespace(&[children, field, properties, name], None)
                        .is_some_and(|uri| uri != MD_NS)
                }))
        {
            continue;
        }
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
            inherited_fields(doc.root(), &["Dimension", "Resource", "Attribute"]).unwrap(),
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

    #[test]
    fn adopted_default_catalog_list_uses_only_live_standard_fields() {
        let base = ObjectUuid::parse("1a76593b-89ce-41d2-9966-6b8b274d714d").unwrap();
        let descriptor = r#"
            <MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"
                xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"
                xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
              <Catalog uuid="1a76593b-89ce-41d2-9966-6b8b274d714d">
                <Properties><Name>Probe</Name><CodeLength>20</CodeLength>
                  <DescriptionLength>50</DescriptionLength>
                  <Owners><xr:Item xsi:type="xr:MDObjectRef">Catalog.Groups</xr:Item></Owners>
                </Properties>
              </Catalog>
            </MetaDataObject>"#;
        let form = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
            xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
            <ChildItems><Table name="List"><DataPath>List</DataPath><ChildItems>
                <LabelField name="Code"><DataPath>~List.Code</DataPath></LabelField>
                <LabelField name="Description"><DataPath>~List.Description</DataPath></LabelField>
                <LabelField name="Owner"><DataPath>~List.Owner</DataPath></LabelField>
                <LabelField name="Unknown"><DataPath>~List.Unknown</DataPath></LabelField>
                <LabelField name="Nested"><DataPath>~List.Owner.Code</DataPath></LabelField>
                <LabelField name="CustomCode"><DataPath>~Custom.Code</DataPath></LabelField>
                <LabelField name="OtherCode"><DataPath>~Other.Code</DataPath></LabelField>
            </ChildItems></Table></ChildItems>
            <Attributes>
                <Attribute name="List"><Settings xsi:type="DynamicList">
                    <MainTable>Catalog.Probe</MainTable>
                </Settings></Attribute>
                <Attribute name="Custom"><Settings xsi:type="DynamicList">
                    <MainTable>Catalog.Probe</MainTable>
                    <CustomQuery>true</CustomQuery><QueryText>SELECT 1 AS Number</QueryText>
                </Settings></Attribute>
                <Attribute name="Other"><Settings xsi:type="DynamicList">
                    <MainTable>Catalog.Other</MainTable>
                </Settings></Attribute>
            </Attributes>
        </Form>"#;
        let source = XmlReader::from_slice(descriptor.as_bytes()).unwrap();
        let fields = owner_fields(source.root(), "Catalog", "Probe", base).unwrap();
        let output = project(form, "Catalog.Probe", &fields).unwrap().unwrap();
        let output = String::from_utf8(output).unwrap();
        for restored in ["List.Code", "List.Description", "List.Owner"] {
            assert!(output.contains(&format!("<DataPath>{restored}</DataPath>")));
        }
        for unaffected in [
            "List.Unknown",
            "List.Owner.Code",
            "Custom.Code",
            "Other.Code",
        ] {
            assert!(output.contains(&format!("<DataPath>~{unaffected}</DataPath>")));
        }

        let another = ObjectUuid::parse("0c11ea88-2021-4ca2-b6e8-4ff7b84a53b1").unwrap();
        assert!(
            owner_fields(source.root(), "Catalog", "Probe", another)
                .unwrap()
                .is_empty()
        );
        assert!(
            owner_fields(source.root(), "Catalog", "Other", base)
                .unwrap()
                .is_empty()
        );
        let disabled = descriptor
            .replace("<CodeLength>20</CodeLength>", "<CodeLength>0</CodeLength>")
            .replace(
                "<DescriptionLength>50</DescriptionLength>",
                "<DescriptionLength>0</DescriptionLength>",
            )
            .replace("xr:MDObjectRef", "xr:Other");
        let disabled = XmlReader::from_slice(disabled.as_bytes()).unwrap();
        assert!(
            owner_fields(disabled.root(), "Catalog", "Probe", base)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn adopted_default_document_and_exchange_plan_lists_require_live_public_fields() {
        let uuid = "1a76593b-89ce-41d2-9966-6b8b274d714d";
        let base = ObjectUuid::parse(uuid).unwrap();
        let another = ObjectUuid::parse("0c11ea88-2021-4ca2-b6e8-4ff7b84a53b1").unwrap();
        let descriptor = |kind, properties, children| {
            format!(
                "<MetaDataObject xmlns='{MD_NS}'><{kind} uuid='{uuid}'>
                  <Properties><Name>Probe</Name>{properties}</Properties>
                  <ChildObjects>{children}</ChildObjects>
                </{kind}></MetaDataObject>"
            )
        };
        let exchange_attributes = concat!(
            "<Attribute><Properties><Name>TermsOfSales</Name></Properties></Attribute>",
            "<Attribute><Properties><Name>Password</Name><PasswordMode>1</PasswordMode></Properties></Attribute>",
            "<Attribute><Properties><Name>Secret</Name><PasswordMode>true</PasswordMode></Properties></Attribute>",
            "<Dimension><Properties><Name>Dimension</Name></Properties></Dimension>",
        );
        let exchange_sections = concat!(
            "<TabularSection><Properties><Name>TermsOfSales</Name></Properties>",
            "<ChildObjects><Attribute><Properties><Name>NestedField</Name></Properties></Attribute>",
            "</ChildObjects></TabularSection>",
            "<TabularSection xmlns='urn:foreign'><Properties><Name>Foreign</Name></Properties></TabularSection>",
            "<Dimension><Properties><Name>Dimension</Name></Properties></Dimension>",
        );
        for (kind, properties, children, restored) in [
            ("Document", "<NumberLength>9</NumberLength>", "", "Number"),
            ("ExchangePlan", "", exchange_attributes, "TermsOfSales"),
            ("ExchangePlan", "", exchange_sections, "TermsOfSales"),
        ] {
            let source = descriptor(kind, properties, children);
            let source = XmlReader::from_slice(source.as_bytes()).unwrap();
            let fields = owner_fields(source.root(), kind, "Probe", base).unwrap();
            assert_eq!(fields, BTreeSet::from([restored.to_owned()]));
            assert!(
                owner_fields(source.root(), kind, "Probe", another)
                    .unwrap()
                    .is_empty()
            );
            let table = format!("{kind}.Probe");
            let form = format!(
                r#"<Form xmlns="{FORM_NS}" xmlns:xsi="{XSI}">
                  <ChildItems><Table name="List"><DataPath>List</DataPath><ChildItems>
                    <LabelField name="Known"><DataPath>~List.{restored}</DataPath></LabelField>
                    <LabelField name="Password"><DataPath>~List.Password</DataPath></LabelField>
                    <LabelField name="Secret"><DataPath>~List.Secret</DataPath></LabelField>
                    <LabelField name="Dimension"><DataPath>~List.Dimension</DataPath></LabelField>
                    <LabelField name="Nested"><DataPath>~List.{restored}.Ref</DataPath></LabelField>
                    <LabelField name="CustomField"><DataPath>~Custom.{restored}</DataPath></LabelField>
                  </ChildItems></Table></ChildItems>
                  <Attributes>
                    <Attribute name="List"><Settings xsi:type="DynamicList"><MainTable>{table}</MainTable></Settings></Attribute>
                    <Attribute name="Custom"><Settings xsi:type="DynamicList"><MainTable>{table}</MainTable><CustomQuery>true</CustomQuery></Settings></Attribute>
                  </Attributes>
                </Form>"#
            );
            let output = project(form.as_bytes(), &table, &fields).unwrap().unwrap();
            let output = String::from_utf8(output).unwrap();
            assert!(output.contains(&format!("<DataPath>List.{restored}</DataPath>")));
            for unchanged in [
                "List.Password".to_owned(),
                "List.Secret".to_owned(),
                "List.Dimension".to_owned(),
                format!("List.{restored}.Ref"),
                format!("Custom.{restored}"),
            ] {
                assert!(output.contains(&format!("<DataPath>~{unchanged}</DataPath>")));
            }
            assert!(
                project(form.as_bytes(), &format!("{kind}.Other"), &fields)
                    .unwrap()
                    .is_none()
            );
        }
        let disabled = descriptor("Document", "<NumberLength>0</NumberLength>", "");
        let disabled = XmlReader::from_slice(disabled.as_bytes()).unwrap();
        assert!(
            owner_fields(disabled.root(), "Document", "Probe", base)
                .unwrap()
                .is_empty()
        );
    }
}
