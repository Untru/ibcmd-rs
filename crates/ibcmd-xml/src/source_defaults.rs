//! Source-input equivalence for measured form defaults and adopted metadata
//! layout differences. Form defaults are completed only on the expected side.
use crate::source_comparison::documents_equal;
use crate::{AttributeKind, QName, XmlElement, XmlNode, XmlReader};

fn elements(e: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    e.children().iter().filter_map(|n| {
        if let XmlNode::Element(e) = n {
            Some(e)
        } else {
            None
        }
    })
}
fn attr<'a>(e: &'a XmlElement, key: &str) -> Option<&'a str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Ordinary(n) if n.raw() == key => Some(a.value()),
        _ => None,
    })
}
fn scalar<'a>(e: &'a XmlElement, name: &str) -> Option<&'a str> {
    let mut found = elements(e).filter(|n| n.name().raw() == name);
    let e = found.next()?;
    if found.next().is_some() || !e.attributes().is_empty() {
        return None;
    }
    match e.children() {
        [XmlNode::Text(t)] => Some(t.value()),
        _ => None,
    }
}
fn counterpart<'a>(e: &XmlElement, actual: Option<&'a XmlElement>) -> Option<&'a XmlElement> {
    elements(actual?).find(|candidate| {
        candidate.name() == e.name()
            && attr(candidate, "id") == attr(e, "id")
            && attr(candidate, "name") == attr(e, "name")
    })
}
fn complete(children: &mut Vec<XmlNode>, actual: Option<&XmlElement>, name: &str, value: &str) {
    if children
        .iter()
        .any(|n| matches!(n,XmlNode::Element(e) if e.name().raw()==name))
    {
        return;
    }
    // Only the position comes from the canonical rendering; its scalar value
    // is never trusted as an input default.
    let following = actual.and_then(|a| {
        let mut fields = elements(a).skip_while(|e| e.name().raw() != name);
        fields.next()?;
        fields.next().map(|e| e.name().raw())
    });
    let at = following
        .and_then(|next| {
            children
                .iter()
                .position(|n| matches!(n,XmlNode::Element(e) if e.name().raw()==next))
        })
        .unwrap_or(children.len());
    children.insert(
        at,
        XmlNode::Element(XmlElement::with_parts(
            QName::new(name).expect("static source property name"),
            vec![],
            vec![XmlNode::text(value)],
        )),
    );
}
fn normalized(
    expected: &XmlElement,
    actual: Option<&XmlElement>,
    edition: &str,
    body: bool,
    descriptor_form: bool,
    parent: &str,
    depth: usize,
) -> XmlElement {
    let mut children = expected
        .children()
        .iter()
        .map(|n| match n {
            XmlNode::Element(e) => XmlNode::Element(normalized(
                e,
                counterpart(e, actual),
                edition,
                body,
                descriptor_form,
                expected.name().raw(),
                depth + 1,
            )),
            _ => n.clone(),
        })
        .collect::<Vec<_>>();
    if body && parent == "ChildItems" && expected.name().raw() == "Button" {
        complete(
            &mut children,
            actual,
            "Type",
            ibcmd_schema::form_source_defaults::DESIGNER_BUTTON_TYPE,
        );
    }
    if body
        && depth == 0
        && let Some(value) = scalar(expected, "CommandBarLocation")
            .and_then(|l| ibcmd_schema::form_source_defaults::derived_show_command_bar(edition, l))
    {
        complete(&mut children, actual, "ShowCommandBar", value);
    }
    if descriptor_form
        && depth == 2
        && parent == "Form"
        && expected.name().raw() == "Properties"
        && ibcmd_schema::external_named::ExternalNamedKind::Form
            .property_available("UseInInterfaceCompatibilityMode", edition)
    {
        complete(
            &mut children,
            actual,
            "UseInInterfaceCompatibilityMode",
            ibcmd_schema::external_named::FORM_INTERFACE_COMPATIBILITY_DEFAULT,
        );
    }
    expected.with_children(children)
}
fn namespace(e: &XmlElement) -> Option<&str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Namespace(None) => Some(a.value()),
        _ => None,
    })
}

fn normalize_adopted_descriptor(root: &XmlElement) -> Option<XmlElement> {
    let mut objects = elements(root);
    let object = objects.next()?;
    let kind = object.name().raw();
    if objects.next().is_some()
        || !matches!(
            kind,
            "AccumulationRegister"
                | "Catalog"
                | "ChartOfCharacteristicTypes"
                | "CommandGroup"
                | "CommonAttribute"
                | "CommonCommand"
                | "CommonForm"
                | "CommonModule"
                | "CommonPicture"
                | "Constant"
                | "DataProcessor"
                | "DefinedType"
                | "Document"
                | "DocumentJournal"
                | "Enum"
                | "EventSubscription"
                | "ExchangePlan"
                | "Form"
                | "FunctionalOption"
                | "InformationRegister"
                | "Language"
                | "Report"
                | "Role"
                | "StyleItem"
                | "Subsystem"
        )
    {
        return None;
    }
    let updated = normalize_adopted_object(object, attr(root, "xml:space").is_none(), true)?;
    Some(
        root.with_children(
            root.children()
                .iter()
                .map(|node| match node {
                    XmlNode::Element(_) => XmlNode::Element(updated.clone()),
                    _ => node.clone(),
                })
                .collect(),
        ),
    )
}

fn normalize_adopted_object(
    object: &XmlElement,
    whitespace_is_layout: bool,
    inspect_children: bool,
) -> Option<XmlElement> {
    let kind = object.name().raw();
    let whitespace_is_layout = whitespace_is_layout && attr(object, "xml:space").is_none();
    let mut properties = elements(object).filter(|element| element.name().raw() == "Properties");
    let properties_node = properties.next()?;
    if properties.next().is_some() || scalar(properties_node, "ObjectBelonging") != Some("Adopted")
    {
        return None;
    }
    let first_tags = elements(properties_node)
        .take(4)
        .map(|element| element.name().raw())
        .collect::<Vec<_>>();
    // Designer puts ownership first. EDT 2.20 places it after Name, any
    // controlled Synonym, and Comment.
    let edt_order = matches!(
        first_tags.as_slice(),
        ["Name", "Comment", "ObjectBelonging", ..]
            | ["Name", "Synonym", "Comment", "ObjectBelonging"]
    );
    let mut changed = false;
    let children = object.children().iter().map(|node| {
        if let XmlNode::Element(element) = node {
            if element.name().raw() == "Properties" && edt_order {
                let mut children = element.children().to_vec();
                let index = children.iter().position(|node| {
                    matches!(node, XmlNode::Element(child) if child.name().raw() == "ObjectBelonging")
                }).expect("the EDT header contains the ownership element");
                let owner = children.remove(index);
                children.insert(0, owner);
                changed = true;
                return XmlNode::Element(element.with_children(children));
            }
            // EDT emits these empty InternalInfo elements with indentation.
            if matches!(kind, "CommandGroup" | "CommonAttribute" | "CommonCommand" | "CommonPicture" | "FunctionalOption" | "Language" | "StyleItem" | "Attribute" | "Dimension" | "Resource" | "EnumValue")
                && element.name().raw() == "InternalInfo"
                && element.attributes().is_empty()
                && whitespace_is_layout
                && matches!(element.children(), [XmlNode::Text(text)] if text.value().contains('\n') && text.value().bytes().all(|byte| byte.is_ascii_whitespace()))
            {
                changed = true;
                return XmlNode::Element(element.with_children(vec![]));
            }
            if inspect_children && element.name().raw() == "ChildObjects"
                && let Some(children) = normalize_adopted_children(kind, element, whitespace_is_layout)
            {
                changed = true;
                return XmlNode::Element(children);
            }
        }
        node.clone()
    }).collect();
    changed.then(|| object.with_children(children))
}

fn normalize_adopted_children(
    kind: &str,
    container: &XmlElement,
    whitespace_is_layout: bool,
) -> Option<XmlElement> {
    let permitted: &[&str] = match kind {
        "Catalog" | "Document" => &["Attribute"],
        "AccumulationRegister" | "InformationRegister" => &["Attribute", "Dimension", "Resource"],
        "Enum" => &["EnumValue"],
        _ => return None,
    };
    if namespace(container).is_some() {
        return None;
    }
    let whitespace_is_layout = whitespace_is_layout && attr(container, "xml:space").is_none();
    let mut changed = false;
    let children = container
        .children()
        .iter()
        .map(|node| {
            if let XmlNode::Element(child) = node
                && permitted.contains(&child.name().raw())
                && namespace(child).is_none()
                && attr(child, "uuid").is_some_and(|uuid| !uuid.is_empty())
                && let Some(normalized) =
                    normalize_adopted_object(child, whitespace_is_layout, false)
            {
                changed = true;
                return XmlNode::Element(normalized);
            }
            node.clone()
        })
        .collect();
    changed.then(|| container.with_children(children))
}

fn compare(expected: &[u8], actual: &[u8], body: bool) -> bool {
    let (Ok(expected), Ok(actual)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let root = expected.root();
    let edition = attr(root, "version").unwrap_or("");
    let valid = if body {
        root.name().raw() == "Form" && namespace(root) == Some("http://v8.1c.ru/8.3/xcf/logform")
    } else {
        root.name().raw() == "MetaDataObject"
            && namespace(root) == Some("http://v8.1c.ru/8.3/MDClasses")
    };
    if !valid || !matches!(edition, "2.20" | "2.21") {
        return false;
    }
    if !body && edition == "2.20" {
        let left = normalize_adopted_descriptor(root);
        let right = normalize_adopted_descriptor(actual.root());
        if left.is_some() || right.is_some() {
            return documents_equal(
                &expected.with_root(left.unwrap_or_else(|| root.clone())),
                &actual.with_root(right.unwrap_or_else(|| actual.root().clone())),
            );
        }
    }
    let descriptor_form = !body
        && elements(root).count() == 1
        && elements(root)
            .next()
            .is_some_and(|e| e.name().raw() == "Form");
    let completed = normalized(
        root,
        Some(actual.root()),
        edition,
        body,
        descriptor_form,
        "",
        0,
    );
    documents_equal(&expected.with_root(completed), &actual)
}
/// Full form-body input equivalence after completing only measured omitted
/// Designer values. Explicit non-defaults and every unknown property remain.
pub fn form_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, true)
}
/// Metadata descriptor equivalence for the measured Form compatibility default
/// and native/EDT layouts of adopted metadata descriptors.
pub fn metadata_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, false)
}

/// EDT can omit the zero index of a picture placeholder. All other drawing
/// fields and the actual picture references remain part of the comparison.
pub fn spreadsheet_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    fn without_zero_picture_indexes(root: &XmlElement) -> Option<XmlElement> {
        if root.name().raw() != "document"
            || namespace(root) != Some("http://v8.1c.ru/8.2/data/spreadsheet")
            || attr(root, "xml:space").is_some()
        {
            return None;
        }
        let children = root.children().iter().map(|child| {
            if let XmlNode::Element(drawing) = child
                && drawing.name().raw() == "drawing"
                && drawing.attributes().is_empty()
                && scalar(drawing, "drawingType") == Some("Picture")
                && scalar(drawing, "pictureIndex") == Some("0")
            {
                return XmlNode::Element(drawing.with_children(drawing.children().iter()
                    .filter(|node| !matches!(node, XmlNode::Element(index) if index.name().raw() == "pictureIndex"))
                    .cloned()
                    .collect()));
            }
            child.clone()
        }).collect();
        Some(root.with_children(children))
    }

    let (Ok(expected), Ok(actual)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let (Some(a), Some(b)) = (
        without_zero_picture_indexes(expected.root()),
        without_zero_picture_indexes(actual.root()),
    ) else {
        return false;
    };
    documents_equal(&expected.with_root(a), &actual.with_root(b))
}

/// Compare a retained adopted common module when the caller has already
/// established that its nonempty source body is unchanged. EDT can omit the
/// body state that the active image stores and exports as Extended.
pub fn adopted_module_with_retained_body_equal(native: &[u8], edt: &[u8]) -> bool {
    const MD: &str = "http://v8.1c.ru/8.3/MDClasses";
    const XR: &str = "http://v8.1c.ru/8.3/xcf/readable";

    fn with_empty_info(root: &XmlElement, explicit: bool) -> Option<XmlElement> {
        if root.name().raw() != "MetaDataObject"
            || namespace(root) != Some(MD)
            || attr(root, "version") != Some("2.20")
            || attr(root, "xml:space").is_some()
        {
            return None;
        }
        let normalized = normalize_adopted_descriptor(root);
        let root = normalized.as_ref().unwrap_or(root);
        let mut objects = elements(root);
        let object = objects.next()?;
        if object.name().raw() != "CommonModule" || objects.next().is_some() {
            return None;
        }
        let [info, properties] = elements(object).collect::<Vec<_>>()[..] else {
            return None;
        };
        if object.attributes().len() != 1
            || attr(object, "uuid").is_none()
            || info.name().raw() != "InternalInfo"
            || !info.attributes().is_empty()
            || properties.name().raw() != "Properties"
            || scalar(properties, "ObjectBelonging") != Some("Adopted")
        {
            return None;
        }
        let state = XmlReader::from_slice(
            b"<r xmlns:xr='http://v8.1c.ru/8.3/xcf/readable'><InternalInfo><xr:PropertyState><xr:Property>Module</xr:Property><xr:State>Extended</xr:State></xr:PropertyState></InternalInfo></r>",
        ).ok()?;
        let valid = if explicit {
            root.attributes().iter().any(|attribute| {
                matches!(attribute.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "xr")
                    && attribute.value() == XR
            }) && crate::source_comparison::source_elements_equal(
                info,
                elements(state.root()).next()?,
            )
        } else {
            info.children().iter().all(|node| {
                matches!(node, XmlNode::Text(text) if text.value().bytes().all(|byte| byte.is_ascii_whitespace()))
            })
        };
        if !valid {
            return None;
        }
        let replace = |parent: &XmlElement, name: &str, next: XmlElement| {
            parent.with_children(
                parent
                    .children()
                    .iter()
                    .map(|node| match node {
                        XmlNode::Element(element) if element.name().raw() == name => {
                            XmlNode::Element(next.clone())
                        }
                        _ => node.clone(),
                    })
                    .collect(),
            )
        };
        let object = replace(object, "InternalInfo", info.with_children(vec![]));
        Some(replace(root, "CommonModule", object))
    }

    let (Ok(native), Ok(edt)) = (XmlReader::from_slice(native), XmlReader::from_slice(edt)) else {
        return false;
    };
    let (Some(native_root), Some(edt_root)) = (
        with_empty_info(native.root(), true),
        with_empty_info(edt.root(), false),
    ) else {
        return false;
    };
    documents_equal(&native.with_root(native_root), &edt.with_root(edt_root))
}

#[cfg(test)]
mod tests {
    #[test]
    fn spreadsheet_omits_only_the_zero_default_for_picture_placeholders() {
        let xml = |kind, indexes: &str| {
            format!(
                "<document xmlns='http://v8.1c.ru/8.2/data/spreadsheet'><drawing><drawingType>{kind}</drawingType><id>1</id>{indexes}</drawing></document>"
            )
        };
        let empty = xml("Picture", "");
        let equivalent = super::spreadsheet_source_input_equal;
        assert!(equivalent(
            empty.as_bytes(),
            xml("Picture", "<pictureIndex>0</pictureIndex>").as_bytes()
        ));
        for indexes in [
            "<pictureIndex>1</pictureIndex>",
            "<pictureIndex/>",
            "<pictureIndex>0</pictureIndex><pictureIndex>0</pictureIndex>",
        ] {
            assert!(!equivalent(
                empty.as_bytes(),
                xml("Picture", indexes).as_bytes()
            ));
        }
        assert!(!equivalent(
            xml("Chart", "").as_bytes(),
            xml("Chart", "<pictureIndex>0</pictureIndex>").as_bytes()
        ));
    }
    use super::*;

    #[test]
    fn adopted_descriptors_accept_the_edt_ownership_position() {
        let owner = "<ObjectBelonging>Adopted</ObjectBelonging>";
        let identity = "<Name>Example</Name><Comment/>";
        for (kind, setting) in [
            ("Language", "<LanguageCode>en</LanguageCode>"),
            ("CommonModule", "<Server>true</Server>"),
            ("Form", "<FormType>Managed</FormType>"),
            (
                "CommonCommand",
                "<ExtendedConfigurationObject>a1000000-0000-4000-8000-000000000001</ExtendedConfigurationObject>",
            ),
            ("Constant", "<Type><v8:Type>xs:boolean</v8:Type></Type>"),
            ("CommandGroup", "<Category>Actions</Category>"),
        ] {
            let document = |properties: &str| {
                format!(
                    "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' xmlns:v8='http://v8.1c.ru/8.1/data/core' version='2.20'><{kind}><InternalInfo/><Properties>{properties}</Properties></{kind}></MetaDataObject>"
                )
            };
            let native = document(&format!("{owner}{identity}{setting}"));
            let mut edt = document(&format!("{identity}{owner}{setting}"));
            if matches!(kind, "Language" | "CommonCommand" | "CommandGroup") {
                edt = edt.replace("<InternalInfo/>", "<InternalInfo>\n\t</InternalInfo>");
                assert!(!metadata_source_input_equal(
                    edt.replace("\n\t</InternalInfo>", "<Unknown/></InternalInfo>")
                        .as_bytes(),
                    native.as_bytes()
                ));
            }
            assert!(
                metadata_source_input_equal(edt.as_bytes(), native.as_bytes()),
                "{kind}"
            );
            assert!(
                metadata_source_input_equal(native.as_bytes(), edt.as_bytes()),
                "{kind}"
            );
            for changed in [
                document(&format!("{identity}{setting}{owner}")),
                document(&format!("{identity}{owner}{owner}{setting}")),
                edt.replace(">Adopted<", ">Own<"),
                edt.replace(">Example<", ">Different<"),
                edt.replace(setting, "<Different/>"),
            ] {
                assert!(
                    !metadata_source_input_equal(changed.as_bytes(), native.as_bytes()),
                    "{changed}"
                );
            }
        }
    }

    #[test]
    fn adopted_edt_header_can_move_ownership_past_the_synonym() {
        let wrap = |properties: &str| {
            format!(
                "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.20'><CommonModule><Properties>{properties}</Properties></CommonModule></MetaDataObject>"
            )
        };
        let owner = "<ObjectBelonging>Adopted</ObjectBelonging>";
        let header = "<Name>Example</Name><Synonym/><Comment/>";
        let native = wrap(&format!("{owner}{header}<Server>true</Server>"));
        let edt = wrap(&format!("{header}{owner}<Server>true</Server>"));
        assert!(metadata_source_input_equal(
            native.as_bytes(),
            edt.as_bytes()
        ));
        let different = edt.replace("<Synonym/>", "<Synonym>different</Synonym>");
        assert!(!metadata_source_input_equal(
            native.as_bytes(),
            different.as_bytes()
        ));
    }

    #[test]
    fn adopted_register_members_preserve_identity_properties_and_controls() {
        let adoption = "<ObjectBelonging>Adopted</ObjectBelonging>";
        let label = "<Name>Example</Name><Comment/>";
        let wrap = |header: &str, internal: &str| {
            format!(
                "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.20'>\
                 <AccumulationRegister><Properties>{adoption}{label}</Properties><ChildObjects>\
                 <Resource uuid='00000001-0000-4000-8000-000000000001'>{internal}\
                 <Properties>{header}<Type><TypeCode>Number</TypeCode></Type></Properties>\
                 </Resource></ChildObjects></AccumulationRegister></MetaDataObject>"
            )
        };
        let native = wrap(&format!("{adoption}{label}"), "<InternalInfo/>");
        let edt = wrap(
            &format!("{label}{adoption}"),
            "<InternalInfo>\n\t</InternalInfo>",
        );
        assert!(metadata_source_input_equal(
            edt.as_bytes(),
            native.as_bytes()
        ));
        for changed in [
            edt.replace(">Number<", ">String<"),
            edt.replace("000000000001", "000000000002"),
            edt.replace("\n\t</InternalInfo>", "<Control/></InternalInfo>"),
            edt.replace("<Resource uuid=", "<Resource xml:space='preserve' uuid="),
        ] {
            assert!(!metadata_source_input_equal(
                changed.as_bytes(),
                native.as_bytes()
            ));
        }
    }

    #[test]
    fn an_implicit_module_body_state_preserves_other_source_properties() {
        let owner = "<ObjectBelonging>Adopted</ObjectBelonging>";
        let header = "<Name>Example</Name><Comment/>";
        let wrap = |internal: &str, properties: &str| {
            format!(
                "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' xmlns:xr='http://v8.1c.ru/8.3/xcf/readable' version='2.20'><CommonModule uuid='00000001-0000-4000-8000-000000000000'><InternalInfo>{internal}</InternalInfo><Properties>{properties}<Server>true</Server></Properties></CommonModule></MetaDataObject>"
            )
        };
        let state = "<xr:PropertyState><xr:Property>Module</xr:Property><xr:State>Extended</xr:State></xr:PropertyState>";
        let native = wrap(state, &format!("{owner}{header}"));
        let edt = wrap("\n\t", &format!("{header}{owner}"));
        assert!(!metadata_source_input_equal(
            native.as_bytes(),
            edt.as_bytes()
        ));
        assert!(adopted_module_with_retained_body_equal(
            native.as_bytes(),
            edt.as_bytes()
        ));
        for changed in [
            edt.replace("<Server>true", "<Server>false"),
            edt.replace("Adopted", "Own"),
            edt.replace("\n\t</InternalInfo>", "<!--note--></InternalInfo>"),
            edt.replace("\n\t</InternalInfo>", &format!("{state}</InternalInfo>")),
        ] {
            assert!(!adopted_module_with_retained_body_equal(
                native.as_bytes(),
                changed.as_bytes()
            ));
        }
        let unchecked = native.replace("Extended", "Checked");
        assert!(!adopted_module_with_retained_body_equal(
            unchecked.as_bytes(),
            edt.as_bytes()
        ));
    }

    #[test]
    fn known_source_omissions_require_the_exact_rendered_values() {
        let wrap = |body: &str| {
            format!("<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.21'>{body}</Form>")
        };
        let source = wrap(
            "<CommandBarLocation>None</CommandBarLocation><ChildItems><Button name='B' id='1'><CommandName>C</CommandName></Button></ChildItems>",
        );
        let rendered = wrap(
            "<CommandBarLocation>None</CommandBarLocation><ShowCommandBar>false</ShowCommandBar><ChildItems><Button name='B' id='1'><Type>UsualButton</Type><CommandName>C</CommandName></Button></ChildItems>",
        );
        assert!(form_source_input_equal(
            source.as_bytes(),
            rendered.as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered
                .replace("UsualButton", "CommandBarButton")
                .as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered.replace(">false<", ">true<").as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            source.as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered
                .replace(
                    "<CommandName>C</CommandName>",
                    "<CommandName>C</CommandName><Unknown>1</Unknown>"
                )
                .as_bytes()
        ));
        let source = "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.21'><Form><Properties><Name>F</Name></Properties></Form></MetaDataObject>";
        let rendered = source.replace(
            "</Properties>",
            "<UseInInterfaceCompatibilityMode>Any</UseInInterfaceCompatibilityMode></Properties>",
        );
        assert!(metadata_source_input_equal(
            source.as_bytes(),
            rendered.as_bytes()
        ));
        assert!(!metadata_source_input_equal(
            source.as_bytes(),
            rendered.replace(">Any<", ">Other<").as_bytes()
        ));
    }
}
