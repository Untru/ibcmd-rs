//! Source-input equivalence for measured Designer form defaults. Only the
//! expected input is completed; a writer's missing or incorrect value fails.
use crate::source_comparison::documents_equal;
use crate::{Attribute, AttributeKind, QName, XmlElement, XmlNode, XmlReader};

mod adopted_form_button_pictures;
mod adopted_form_command_sets;
mod adopted_form_commands;
pub use adopted_form_button_pictures::project_inherited_button_pngs;
mod adopted_form_data_paths;
mod adopted_form_layout;
mod adopted_form_row_pictures;
mod adopted_form_titles;
mod adopted_form_without_snapshot;
pub use adopted_form_without_snapshot::{
    project_adopted_form_without_snapshot_readback,
    project_adopted_form_without_snapshot_with_main,
    project_adopted_form_without_snapshot_with_translated_main,
};
mod adopted_report_form;
pub use adopted_form_row_pictures::{
    project_inherited_form_picture_decorations, project_inherited_form_row_pictures,
};
mod form_choice_lists;
mod inherited_form_bindings;
pub use form_choice_lists::project_choice_list_readback;
mod extension_forms;
mod extension_readback;
mod handler_slots;
pub use extension_forms::{extension_form_equal, extension_form_with_active_equal};
pub use handler_slots::{
    DroppedHandler, FormHandlerListRules, HandlerProjection, project_form_handler_slots,
    project_form_handler_slots_with_losses,
};
mod spreadsheet_readback;
mod structural_forms;
mod table_bars;
pub use adopted_form_command_sets::project_inherited_table_command_sets;
pub use adopted_form_commands::{
    project_excluded_table_button_command_names, project_implicit_button_command_names,
    project_stale_base_form_commands,
};
pub use adopted_form_data_paths::project_inherited_form_dynamic_list_paths;
pub use adopted_form_layout::project_inherited_form_layout;
pub use adopted_form_titles::project_inherited_base_form_titles;
pub use extension_readback::extension_readback_equal;
pub use inherited_form_bindings::project_inherited_form_bindings;
pub use structural_forms::{
    managed_form_load_equal, partial_form_title_order_equal, project_form_bound_write_events,
    project_form_structural_readback, project_managed_form_load,
};
pub(crate) use table_bars::project_table_bars;
pub use table_bars::{
    project_extension_table_bars, project_generated_table_bars, table_bar_script,
};

/// Apply the matching main form's native adoption rules in compile order.
/// The additional EDT rules apply only to a verified conversion stage.
pub fn project_adopted_form_inheritance(
    expected: &[u8],
    main: &[u8],
    edt_stage: bool,
) -> Option<Vec<u8>> {
    type Project = fn(&[u8], &[u8]) -> Option<Vec<u8>>;

    let mut projection =
        adopted_form_commands::project_base_form_commands(expected, main, edt_stage);
    let rules: [(bool, Project); 10] = [
        (false, project_inherited_form_dynamic_list_paths),
        (true, project_inherited_form_bindings),
        (true, project_inherited_table_command_sets),
        (
            true,
            adopted_form_command_sets::project_inherited_root_command_sets,
        ),
        (false, project_inherited_form_row_pictures),
        (true, project_inherited_form_picture_decorations),
        (true, project_refreshed_form_layout),
        (true, adopted_form_titles::project_edt_form_titles),
        (
            true,
            adopted_form_commands::project_refreshed_base_form_commands,
        ),
        (true, adopted_report_form::project_adopted_report_form),
    ];
    for (_, project) in rules
        .into_iter()
        .filter(|(edt_only, _)| !edt_only || edt_stage)
    {
        if let Some(updated) = project(projection.as_deref().unwrap_or(expected), main) {
            projection = Some(updated);
        }
    }
    projection
}

fn project_refreshed_form_layout(expected: &[u8], main: &[u8]) -> Option<Vec<u8>> {
    let refreshed = project_inherited_form_layout(expected, main)?;
    // An automatic group class or item identity can differ in the saved
    // layout. Revisit binding ownership after EDT refreshes that geometry.
    Some(project_inherited_form_bindings(&refreshed, main).unwrap_or(refreshed))
}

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
// Native 2.20 serializes two sets in lexical order. Preserve each
// original node (including its attributes), multiplicity and all siblings.
fn order_set(children: &mut [XmlNode], tag: &str) {
    let mut entries = Vec::new();
    for node in children.iter() {
        match node {
            XmlNode::Text(t) if t.value().trim().is_empty() => {}
            XmlNode::Element(field) if field.name().raw() == tag => {
                let [XmlNode::Text(t)] = field.children() else {
                    return;
                };
                entries.push((t.value().to_owned(), field.clone()));
            }
            _ => return,
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (node, (_, field)) in children
        .iter_mut()
        .filter(|n| matches!(n, XmlNode::Element(_)))
        .zip(entries)
    {
        *node = XmlNode::Element(field);
    }
}

fn command_order(children: &mut [XmlNode]) {
    let positions: Vec<_> = children
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match n {
            XmlNode::Element(e) => Some((i, e.name().raw().to_owned())),
            _ => None,
        })
        .collect();
    let order = [
        "ParameterUseMode",
        "ModifiesData",
        "Representation",
        "ToolTip",
        "Picture",
        "Shortcut",
    ];
    if let Some(group) = positions
        .windows(order.len())
        .find(|group| group.iter().map(|(_, name)| name.as_str()).eq(order))
    {
        for offset in 0..4 {
            children.swap(group[offset].0, group[offset + 2].0);
        }
    }
}

fn normalized(
    root: &XmlElement,
    expected: &XmlElement,
    actual: Option<&XmlElement>,
    edition: &str,
    body: bool,
    descriptor_form: bool,
    (parent, depth, adopted_form): (&str, usize, bool),
) -> XmlElement {
    let mut children = expected
        .children()
        .iter()
        .map(|n| match n {
            XmlNode::Element(e) => XmlNode::Element(normalized(
                root,
                e,
                counterpart(e, actual),
                edition,
                body,
                descriptor_form,
                (expected.name().raw(), depth + 1, adopted_form),
            )),
            _ => n.clone(),
        })
        .collect::<Vec<_>>();
    // The 2.20 form command codec stores Auto as zero and omits the
    // element on export. Never hide another representation or a duplicate.
    if body
        && edition == "2.20"
        && depth == 2
        && parent == "Commands"
        && expected.name().raw() == "Command"
        && scalar(expected, "Representation") == Some("Auto")
        && actual.is_some_and(|a| !elements(a).any(|e| e.name().raw() == "Representation"))
    {
        children
            .retain(|n| !matches!(n, XmlNode::Element(e) if e.name().raw() == "Representation"));
    }
    if edition == "2.20" && !adopted_form {
        match (body, parent, expected.name().raw()) {
            // 2.20 omits visibility only for this disabled, empty form bar.
            (true, "Form", "AutoCommandBar")
                if depth == 1
                    && attr(expected, "id") == Some("-1")
                    && elements(expected)
                        .map(|e| e.name().raw())
                        .eq(["Visible", "Autofill"])
                    && scalar(expected, "Visible") == Some("false")
                    && scalar(expected, "Autofill") == Some("false")
                    && actual
                        .is_some_and(|a| elements(a).map(|e| e.name().raw()).eq(["Autofill"])) =>
            {
                children.retain(|n| !matches!(n, XmlNode::Element(e) if e.name().raw()=="Visible"));
            }
            (true, "Table", "CommandSet") => order_set(&mut children, "ExcludedCommand"),
            (true, "Attribute", "UseAlways") => order_set(&mut children, "Field"),
            (false, "Command", "Properties")
                if depth == 4 && elements(root).any(|n| n.name().raw() == "DataProcessor") =>
            {
                command_order(&mut children)
            }
            (true, "ChildItems", "Table")
                if scalar(expected, "DataPath").is_some_and(|path| {
                    elements(root)
                        .filter(|n| n.name().raw() == "Attributes")
                        .flat_map(elements)
                        .any(|a| {
                            a.name().raw() == "Attribute"
                                && attr(a, "name") == Some(path)
                                && elements(a).any(|ty| {
                                    ty.name().raw() == "Type"
                                        && scalar(ty, "v8:Type") == Some("cfg:DynamicList")
                                })
                        })
                }) =>
            {
                // Insert backwards so each following property already exists.
                // Values are the native list bag defaults, never copied from output.
                for (name, value) in [
                    ("AllowGettingCurrentRowURL", "true"),
                    ("UpdateOnDataChange", "Auto"),
                    ("AllowRootChoice", "false"),
                    ("ShowRoot", "true"),
                    ("RestoreCurrentRow", "false"),
                    ("ChoiceFoldersAndItems", "Items"),
                    ("AutoRefreshPeriod", "60"),
                    ("AutoRefresh", "false"),
                ] {
                    if actual.and_then(|a| scalar(a, name)).is_some() {
                        complete(&mut children, actual, name, value);
                    }
                }
            }
            _ => {}
        }
    }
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
    // In an adopted 2.21 form with a snapshot, the ordinary handler block
    // reads back with code 0 spelled as Before. The handler and event order
    // still participate in the complete comparison.
    if matches!(edition, "2.21" | "2.22")
        && adopted_form
        && matches!(
            (parent, expected.name().raw()),
            ("Events", "Event") | ("Command", "Action")
        )
        && attr(expected, "callType").is_none()
        && actual.and_then(|node| attr(node, "callType")) == Some("Before")
    {
        let mut attributes = expected.attributes().to_vec();
        attributes.push(Attribute::ordinary(
            QName::new("callType").expect("static XML name"),
            "Before".to_owned(),
        ));
        return XmlElement::with_parts(expected.name().clone(), attributes, children);
    }
    expected.with_children(children)
}
fn namespace(e: &XmlElement) -> Option<&str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Namespace(None) => Some(a.value()),
        _ => None,
    })
}
enum Comparison {
    Metadata,
    FormEdit,
    FormReadback,
}

fn compare(expected: &[u8], actual: &[u8], mode: Comparison) -> bool {
    let body = !matches!(mode, Comparison::Metadata);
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
    if !valid || !matches!(edition, "2.20" | "2.21" | "2.22") {
        return false;
    }
    let descriptor_form = !body
        && elements(root).count() == 1
        && elements(root)
            .next()
            .is_some_and(|e| e.name().raw() == "Form");
    let projected = match mode {
        Comparison::FormReadback => project_table_bars(root),
        _ => None,
    };
    let root = projected.as_ref().unwrap_or(root);
    let completed = normalized(
        root,
        root,
        Some(actual.root()),
        edition,
        body,
        descriptor_form,
        (
            "",
            0,
            body && elements(root).any(|child| child.name().raw() == "BaseForm"),
        ),
    );
    documents_equal(&expected.with_root(completed), &actual)
}
/// Full form-body input equivalence after completing only measured omitted
/// Designer values. Explicit non-defaults and every unknown property remain.
pub fn form_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, Comparison::FormReadback)
}

/// Overlay read-back only. The exporter omits explicit scalar defaults.
/// Consult the measured control and dialect only after writing. Never use
/// these values to fill a missing property or to decide whether to write.
pub fn overlay_form_readback_equal(expected: &[u8], actual: &[u8]) -> bool {
    use ibcmd_schema::form_slots::Build;

    fn project(source: &XmlElement, back: &XmlElement, build: Build, owner: bool) -> XmlElement {
        let tag = source.name().raw();
        let mut children = Vec::new();
        for child in source.children() {
            if let XmlNode::Element(e) = child {
                let name = e.name().raw();
                if owner
                    && let Some(default) = build
                        .property(tag, name)
                        .and_then(|p| p.default_xml.as_deref())
                    && scalar(source, name) == Some(default)
                    && !elements(back).any(|field| field.name().raw() == name)
                {
                    continue;
                }
                if (owner && name == "ChildItems"
                    || !owner && attr(e, "id").is_some() && attr(e, "name").is_some())
                    && let Some(other) = counterpart(e, Some(back))
                {
                    children.push(XmlNode::Element(project(e, other, build, !owner)));
                    continue;
                }
            }
            children.push(child.clone());
        }
        source.with_children(children)
    }

    if form_source_input_equal(expected, actual) || managed_form_load_equal(expected, actual) {
        return true;
    }
    let (Ok(source), Ok(back)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let root = source.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some("http://v8.1c.ru/8.3/xcf/logform")
        || attr(root, "xml:space").is_some()
        || elements(root).any(|e| e.name().raw() == "BaseForm")
    {
        return false;
    }
    let build = match attr(root, "version") {
        Some("2.20") => Build::V827,
        Some("2.21") => Build::V851,
        Some("2.22") => Build::V854,
        _ => return false,
    };
    let mut projected = project(root, back.root(), build, true);
    // The form exporter always writes an Attributes section. A form
    // without declarations can omit the final empty section on input.
    // The overlay writer also verifies identical fresh bodies for both
    // spellings. Never accept a missing declaration or a duplicate block.
    if !elements(root).any(|e| e.name().raw() == "Attributes")
        && let Some(section) = elements(back.root()).last()
        && section.name().raw() == "Attributes"
        && section.attributes().is_empty()
        && section.children().is_empty()
    {
        let mut children = projected.children().to_vec();
        children.push(XmlNode::Element(section.clone()));
        projected = projected.with_children(children);
    }
    documents_equal(&source.with_root(projected), &back)
}

#[test]
fn overlay_readback_allows_only_the_empty_final_attribute_section() {
    let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="Bar" id="-1"/></Form>"#;
    let matches = |section: &str| {
        let back = form.replace("</Form>", &format!("{section}</Form>"));
        overlay_form_readback_equal(form.as_bytes(), back.as_bytes())
    };
    assert!(matches("<Attributes/>"));
    assert!(!matches("<Attributes/><Attributes/>"));
    assert!(!matches("<Attributes><Attribute/></Attributes>"));
    assert!(!matches("<Attributes extra='1'/>"));
}

#[test]
fn overlay_only_ignores_unique_explicit_defaults_on_the_measured_control() {
    let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoTitle>true</AutoTitle><ChildItems><Table name="Grid" id="1"><ChangeRowOrder>true</ChangeRowOrder></Table></ChildItems></Form>"#;
    let back = form
        .replace("<AutoTitle>true</AutoTitle>", "")
        .replace("<ChangeRowOrder>true</ChangeRowOrder>", "");
    assert!(overlay_form_readback_equal(
        form.as_bytes(),
        back.as_bytes()
    ));
    for edit in [
        form.replace("true", "false"),
        form.replace("ChangeRowOrder", "Unknown"),
        form.replace("</AutoTitle>", "</AutoTitle><AutoTitle>true</AutoTitle>"),
        form.replace("<ChangeRowOrder>", r#"<ChangeRowOrder extra="1">"#),
    ] {
        assert!(!overlay_form_readback_equal(
            edit.as_bytes(),
            back.as_bytes()
        ));
    }
}

/// Compare a stored export to an edit before import. A newly explicit table
/// property must trigger a rebuild even when import would supply that value.
pub fn form_edit_equal(stored: &[u8], edited: &[u8]) -> bool {
    compare(stored, edited, Comparison::FormEdit)
}

#[cfg(test)]
#[test]
fn form_command_representation_auto_is_omitted_only_at_the_measured_path() {
    let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Commands><Command name="Run" id="1"><Representation>Auto</Representation><Action>Run</Action></Command></Commands></Form>"#;
    let exported = source.replace("<Representation>Auto</Representation>", "");
    let text = source.replace("Auto", "Text");
    assert!(form_source_input_equal(
        source.as_bytes(),
        exported.as_bytes()
    ));
    assert!(form_source_input_equal(text.as_bytes(), text.as_bytes()));
    for (left, right) in [
        (text.clone(), exported.clone()),
        (text, source.replace("Auto", "Picture")),
        (source.to_owned(), source.replace("Auto", "Text")),
        (
            source.replace("Commands", "Buttons"),
            exported.replace("Commands", "Buttons"),
        ),
        (
            source.replace("Auto", "Auto</Representation><Representation>Auto"),
            exported,
        ),
    ] {
        assert!(!form_source_input_equal(left.as_bytes(), right.as_bytes()));
    }
}

#[cfg(test)]
#[test]
fn hidden_empty_form_command_bar_is_read_back_without_visibility() {
    let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"><Visible>false</Visible><Autofill>false</Autofill></AutoCommandBar></Form>"#;
    let exported = form.replace("<Visible>false</Visible>", "");
    assert!(form_source_input_equal(
        form.as_bytes(),
        exported.as_bytes()
    ));
    for source in [
        form.replace("Visible>false", "Visible>true"),
        form.replace("Autofill>false", "Autofill>true"),
        form.replace("<Visible>", "<Visible>false</Visible><Visible>"),
        form.replace("</Autofill>", "</Autofill><ChildItems/>"),
        form.replace("-1", "8"),
    ] {
        let out = source
            .replace("<Visible>false</Visible>", "")
            .replace("<Visible>true</Visible>", "");
        assert!(!form_source_input_equal(source.as_bytes(), out.as_bytes()));
    }
}

#[cfg(test)]
#[test]
fn measured_list_defaults_and_set_order_retain_all_values() {
    let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><ChildItems><Table name="Rows" id="1"><DataPath>Rows</DataPath><CommandSet><ExcludedCommand>Create</ExcludedCommand><ExcludedCommand>Copy</ExcludedCommand></CommandSet><ContextMenu name="Menu" id="2"/></Table></ChildItems><Attributes><Attribute name="Rows" id="1"><Type><v8:Type>cfg:DynamicList</v8:Type></Type><UseAlways><Field>Rows.Name</Field><Field>Rows.Code</Field></UseAlways></Attribute></Attributes></Form>"#;
    let returned = source
        .replace(
            "Create</ExcludedCommand><ExcludedCommand>Copy",
            "Copy</ExcludedCommand><ExcludedCommand>Create",
        )
        .replace(
            "Rows.Name</Field><Field>Rows.Code",
            "Rows.Code</Field><Field>Rows.Name",
        )
        .replace(
            "<ContextMenu",
            "<AutoRefresh>false</AutoRefresh><AutoRefreshPeriod>60</AutoRefreshPeriod><ContextMenu",
        );
    let equal = |out: &str| form_source_input_equal(source.as_bytes(), out.as_bytes());
    assert!(equal(&returned));
    assert!(!equal(&returned.replace("60", "61")));
    let explicit = source.replace(
        "<ContextMenu",
        "<AutoRefreshPeriod>30</AutoRefreshPeriod><ContextMenu",
    );
    assert!(form_source_input_equal(
        explicit.as_bytes(),
        returned.replace("60", "30").as_bytes(),
    ));
    assert!(!form_source_input_equal(
        explicit.as_bytes(),
        returned.as_bytes()
    ));
    assert!(!equal(&returned.replace("Rows.Code", "Rows.Name")));
    assert!(!equal(&returned.replace("Copy", "Delete")));
    assert!(!form_source_input_equal(
        source.replace("DynamicList", "ValueTable").as_bytes(),
        returned.replace("DynamicList", "ValueTable").as_bytes()
    ));
}

#[cfg(test)]
#[test]
fn measured_processor_command_order_keeps_parameters() {
    let xml = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><DataProcessor><ChildObjects><Command><Properties><Name>Run</Name><ParameterUseMode>Single</ParameterUseMode><ModifiesData>false</ModifiesData><Representation>Auto</Representation><ToolTip/><Picture/><Shortcut/></Properties></Command></ChildObjects></DataProcessor></MetaDataObject>"#;
    let parameters =
        "<ParameterUseMode>Single</ParameterUseMode><ModifiesData>false</ModifiesData>";
    let native = xml
        .replace(parameters, "")
        .replace("<Shortcut/>", &format!("<Shortcut/>{parameters}"));
    assert!(metadata_source_input_equal(
        xml.as_bytes(),
        native.as_bytes()
    ));
    assert!(!metadata_source_input_equal(
        xml.as_bytes(),
        native.replace("false", "true").as_bytes()
    ));
}

#[cfg(test)]
#[test]
fn adopted_form_with_snapshot_admits_only_default_before_call_types() {
    let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
        <Events><Event name="OnCreateAtServer">Create</Event></Events>
        <Commands><Command name="Own"><Action>ExecuteOwn</Action></Command></Commands>
        <BaseForm version="2.21"><Events><Event name="OnOpen">Open</Event></Events>
        <Commands><Command name="Run"><Action>Execute</Action></Command></Commands></BaseForm>
        </Form>"#;
    let exported = source
        .replace("<Event ", "<Event callType=\"Before\" ")
        .replace("<Action>", "<Action callType=\"Before\">");
    assert!(form_source_input_equal(
        source.as_bytes(),
        exported.as_bytes()
    ));
    assert!(!form_source_input_equal(
        source.as_bytes(),
        exported.replace("Before", "After").as_bytes(),
    ));
    assert!(!form_source_input_equal(
        source.as_bytes(),
        exported
            .replace(">Execute<", ">DifferentHandler<")
            .as_bytes(),
    ));
    let without_snapshot = |text: &str| {
        text.replace("<BaseForm version=\"2.21\">", "")
            .replace("</BaseForm>", "")
    };
    assert!(!form_source_input_equal(
        without_snapshot(source).as_bytes(),
        without_snapshot(&exported).as_bytes(),
    ));
}
/// Metadata descriptor equivalence; the 2.21 Form compatibility mode is the
/// only completed property. Opaque XML resources never use this comparison.
pub fn metadata_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, Comparison::Metadata)
}

/// Compare a form after completing the measured anonymous table and label
/// column services. The native exporter numbers them after existing items.
/// An explicit service, a nonempty service, or any other source change must
/// still match the original source exactly.
pub fn implicit_form_control_services_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    project_implicit_form_control_services(expected)
        .is_some_and(|projected| crate::equal_ignoring_source_formatting(&projected, actual))
}

fn max_item_id(node: &XmlElement, allow_zero_table: bool) -> Option<u64> {
    if matches!(
        node.name().raw(),
        "Attributes" | "Commands" | "Parameters" | "CommandInterface"
    ) {
        return Some(0);
    }
    if node.name().raw() == "BaseForm" || attr(node, "xml:space").is_some() {
        return None;
    }
    let own = if attr(node, "name").is_some() {
        match attr(node, "id") {
            // The reader preserves a zero table ID. Other zero IDs compete
            // with the generated service for the next free number.
            Some("0") if allow_zero_table && node.name().raw() == "Table" => 0,
            Some("-1") | None => 0,
            Some(id) => id.parse::<u64>().ok().filter(|id| *id > 0)?,
        }
    } else {
        0
    };
    elements(node).try_fold(own, |max, child| {
        Some(max.max(max_item_id(child, allow_zero_table)?))
    })
}

fn service(kind: &str, name: &str, next_id: &mut u64, body: Vec<XmlNode>) -> Option<XmlNode> {
    *next_id = next_id.checked_add(1)?;
    identified_service(kind, name, *next_id, body)
}

fn identified_service(kind: &str, name: &str, id: u64, body: Vec<XmlNode>) -> Option<XmlNode> {
    Some(XmlNode::Element(XmlElement::with_parts(
        QName::new(kind).ok()?,
        vec![
            Attribute::ordinary(QName::new("name").ok()?, name),
            Attribute::ordinary(QName::new("id").ok()?, id.to_string()),
        ],
        body,
    )))
}

/// The 2.20 usual-group probe has an empty ChildItems and an automatic
/// list without ListSettings. Complete only those defaults on the input
/// side, so the writer and the export comparison see the same service ID.
pub fn partial_form_defaults(xml: &[u8]) -> Option<Vec<u8>> {
    let document = XmlReader::from_slice(xml).ok()?;
    let root = document.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some("http://v8.1c.ru/8.3/xcf/logform")
        || attr(root, "version") != Some("2.20")
    {
        return None;
    }
    let mut next_id = max_item_id(root, false)?;
    let mut changed = false;
    let mut sections = root.children().to_vec();
    for section in &mut sections {
        let XmlNode::Element(container) = section else {
            continue;
        };
        if !matches!(container.name().raw(), "ChildItems" | "Attributes") {
            continue;
        }
        let mut items = container.children().to_vec();
        for item in &mut items {
            let XmlNode::Element(node) = item else {
                continue;
            };
            let mut children = node.children().to_vec();
            match (container.name().raw(), node.name().raw()) {
                ("ChildItems", "UsualGroup")
                    if !elements(node).any(|e| e.name().raw() == "ExtendedTooltip") =>
                {
                    let Some(last) = children
                        .iter_mut()
                        .rev()
                        .find(|n| matches!(n, XmlNode::Element(_)))
                    else {
                        continue;
                    };
                    if !matches!(last, XmlNode::Element(e) if e.name().raw() == "ChildItems"
                        && e.attributes().is_empty() && e.children().is_empty())
                    {
                        continue;
                    }
                    let name = attr(node, "name").filter(|s| !s.is_empty())?;
                    attr(node, "id")?;
                    *last = service(
                        "ExtendedTooltip",
                        &format!("{name}РасширеннаяПодсказка"),
                        &mut next_id,
                        Vec::new(),
                    )?;
                }
                ("Attributes", "Attribute")
                    if elements(node).any(|e| {
                        e.name().raw() == "Type" && scalar(e, "v8:Type") == Some("cfg:DynamicList")
                    }) =>
                {
                    let Some(XmlNode::Element(settings)) = children.iter_mut().find(|n| {
                        matches!(n,
                            XmlNode::Element(e) if e.name().raw() == "Settings"
                        )
                    }) else {
                        continue;
                    };
                    if attr(settings, "xsi:type") != Some("DynamicList")
                        || scalar(settings, "ManualQuery") != Some("false")
                        || scalar(settings, "MainTable").is_none()
                        || elements(settings).any(|e| e.name().raw() == "ListSettings")
                    {
                        continue;
                    }
                    let mut fields = settings.children().to_vec();
                    fields.push(XmlNode::Element(XmlElement::with_parts(
                        QName::new("ListSettings").ok()?,
                        Vec::new(),
                        Vec::new(),
                    )));
                    *settings = settings.with_children(fields);
                }
                _ => continue,
            }
            *node = node.with_children(children);
            changed = true;
        }
        *container = container.with_children(items);
    }
    if !changed {
        return None;
    }
    crate::XmlWriter::to_vec(
        &document.with_root(root.with_children(sections)),
        crate::LexicalPolicy::Preserve,
    )
    .ok()
}

pub fn project_implicit_form_control_services(expected: &[u8]) -> Option<Vec<u8>> {
    fn plain_element(kind: &str, children: Vec<XmlNode>) -> Option<XmlNode> {
        Some(XmlNode::Element(XmlElement::with_parts(
            QName::new(kind).ok()?,
            Vec::new(),
            children,
        )))
    }

    fn implicit_table_services(
        node: &XmlElement,
        attributes: &[(&str, &str, bool)],
        next_id: &mut u64,
    ) -> Option<Vec<XmlNode>> {
        use ibcmd_schema::form_source_defaults::IMPLICIT_TABLE_ADDITIONS;
        if node.name().raw() != "Table"
            || !elements(node).any(|child| child.name().raw() == "ContextMenu")
            || !elements(node).any(|child| child.name().raw() == "AutoCommandBar")
            || elements(node).any(|child| child.name().raw() == "ExtendedTooltip")
        {
            return Some(Vec::new());
        }
        let table = attr(node, "name").filter(|name| !name.is_empty())?;
        attr(node, "id")
            .and_then(|id| id.parse::<u64>().ok())
            .filter(|id| *id > 0)?;
        let mut services = vec![service(
            "ExtendedTooltip",
            &format!("{table}ExtendedTooltip"),
            next_id,
            Vec::new(),
        )?];
        let wants_additions = scalar(node, "DataPath").is_some_and(|path| {
            attributes.iter().any(|&(name, ty, main)| {
                (path == name && ty == "cfg:DynamicList")
                    || ibcmd_schema::form_source_defaults::is_catalog_section_path(
                        path, name, ty, main,
                    )
            })
        }) && !elements(node).any(|child| {
            IMPLICIT_TABLE_ADDITIONS
                .iter()
                .any(|(tag, _, _)| child.name().raw() == *tag)
        });
        if wants_additions {
            for (tag, suffix, source_type) in IMPLICIT_TABLE_ADDITIONS {
                let name = format!("{table}{suffix}");
                *next_id = next_id.checked_add(1)?;
                let addition_id = *next_id;
                let source = plain_element(
                    "AdditionSource",
                    vec![
                        plain_element("Item", vec![XmlNode::text(table)])?,
                        plain_element("Type", vec![XmlNode::text(source_type)])?,
                    ],
                )?;
                let menu = service(
                    "ContextMenu",
                    &format!("{name}ContextMenu"),
                    next_id,
                    Vec::new(),
                )?;
                let tip = service(
                    "ExtendedTooltip",
                    &format!("{name}ExtendedTooltip"),
                    next_id,
                    Vec::new(),
                )?;
                services.push(identified_service(
                    tag,
                    &name,
                    addition_id,
                    vec![source, menu, tip],
                )?);
            }
        }
        Some(services)
    }

    fn follows_table_services(element: &XmlElement) -> bool {
        matches!(
            element.name().raw(),
            "SearchStringAddition"
                | "ViewStatusAddition"
                | "SearchControlAddition"
                | "Events"
                | "ChildItems"
        )
    }

    fn complete_services(
        node: &XmlElement,
        parent: &str,
        parent_name: Option<&str>,
        grandparent: &str,
        attributes: &[(&str, &str, bool)],
        next_id: &mut u64,
    ) -> Option<XmlElement> {
        if matches!(
            node.name().raw(),
            "Attributes" | "Commands" | "Parameters" | "CommandInterface"
        ) {
            return Some(node.clone());
        }
        // The automatic command bar owns its button tooltips. Native IDs
        // follow those buttons, then the table services, then the columns.
        let mut table_services = None;
        let own_name = attr(node, "name");
        let mut children = node
            .children()
            .iter()
            .map(|child| {
                if let XmlNode::Element(element) = child {
                    if node.name().raw() == "Table"
                        && follows_table_services(element)
                        && table_services.is_none()
                    {
                        table_services = Some(implicit_table_services(node, attributes, next_id)?);
                    }
                    complete_services(
                        element,
                        node.name().raw(),
                        own_name,
                        parent,
                        attributes,
                        next_id,
                    )
                    .map(XmlNode::Element)
                } else {
                    Some(child.clone())
                }
            })
            .collect::<Option<Vec<_>>>()?;
        if parent == "Table"
            && let Some((_, _, source_type)) =
                ibcmd_schema::form_source_defaults::IMPLICIT_TABLE_ADDITIONS
                    .iter()
                    .find(|(tag, _, _)| *tag == node.name().raw())
        {
            let name = attr(node, "name").filter(|name| !name.is_empty())?;
            attr(node, "id")?;
            if !elements(node).any(|child| child.name().raw() == "AdditionSource")
                && let Some(table) = parent_name.filter(|table| !table.is_empty())
            {
                let source = plain_element(
                    "AdditionSource",
                    vec![
                        plain_element("Item", vec![XmlNode::text(table)])?,
                        plain_element("Type", vec![XmlNode::text(*source_type)])?,
                    ],
                )?;
                let pos = children
                    .iter()
                    .position(|child| {
                        matches!(
                            child,
                            XmlNode::Element(element)
                                if matches!(element.name().raw(), "ContextMenu" | "ExtendedTooltip")
                        )
                    })
                    .unwrap_or(children.len());
                children.insert(pos, source);
            }
            for kind in ["ContextMenu", "ExtendedTooltip"] {
                if !elements(node).any(|child| child.name().raw() == kind) {
                    children.push(service(
                        kind,
                        &format!("{name}{kind}"),
                        next_id,
                        Vec::new(),
                    )?);
                }
            }
        }
        let service_position = children
            .iter()
            .position(|child| matches!(child, XmlNode::Element(e) if follows_table_services(e)))
            .unwrap_or(children.len());
        let table_services = match table_services {
            Some(services) => services,
            None => implicit_table_services(node, attributes, next_id)?,
        };
        children.splice(service_position..service_position, table_services);
        if grandparent == "AutoCommandBar"
            && parent == "ChildItems"
            && node.name().raw() == "Button"
            && scalar(node, "Type") == Some("CommandBarButton")
            && !elements(node).any(|child| child.name().raw() == "ExtendedTooltip")
        {
            let name = own_name.filter(|name| !name.is_empty())?;
            attr(node, "id")?;
            children.push(service(
                "ExtendedTooltip",
                &format!("{name}ExtendedTooltip"),
                next_id,
                Vec::new(),
            )?);
        }
        if parent == "ChildItems"
            && ibcmd_schema::form_source_defaults::is_implicit_label_column(
                grandparent,
                node.name().raw(),
            )
            && !elements(node)
                .any(|child| matches!(child.name().raw(), "ContextMenu" | "ExtendedTooltip"))
        {
            let name = attr(node, "name").filter(|name| !name.is_empty())?;
            attr(node, "id")?;
            for kind in ["ContextMenu", "ExtendedTooltip"] {
                children.push(service(
                    kind,
                    &format!("{name}{kind}"),
                    next_id,
                    Vec::new(),
                )?);
            }
        }
        Some(node.with_children(children))
    }

    let expected = XmlReader::from_slice(expected).ok()?;
    let root = expected.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some("http://v8.1c.ru/8.3/xcf/logform")
        || !matches!(attr(root, "version"), Some("2.20" | "2.21" | "2.22"))
    {
        return None;
    }
    let initial_id = max_item_id(root, false)?;
    let attributes: Vec<_> = elements(root)
        .filter(|node| node.name().raw() == "Attributes")
        .flat_map(elements)
        .filter(|attribute| attribute.name().raw() == "Attribute")
        .filter_map(|attribute| {
            let ty = elements(attribute).find(|node| node.name().raw() == "Type")?;
            Some((
                attr(attribute, "name")?,
                scalar(ty, "v8:Type")?,
                scalar(attribute, "MainAttribute") == Some("true"),
            ))
        })
        .collect();
    let mut next_id = initial_id;
    let completed = complete_services(root, "", None, "", &attributes, &mut next_id)?;
    if next_id == initial_id {
        return None;
    }
    crate::XmlWriter::to_vec(
        &expected.with_root(completed),
        crate::LexicalPolicy::Preserve,
    )
    .ok()
}

const SPREADSHEET_NS: &str = "http://v8.1c.ru/8.2/data/spreadsheet";

/// Only the sheet and its optional base sheet own font tables. Chart fonts
/// and embedded documents have independent spelling rules.
fn without_default_font_scale(sheet: &XmlElement) -> XmlElement {
    let normalize = |child: &XmlNode| {
        let XmlNode::Element(node) = child else {
            return child.clone();
        };
        if namespace(node).is_some_and(|ns| ns != SPREADSHEET_NS) {
            return child.clone();
        }
        if sheet.name().raw() == "document" && node.name().raw() == "baseSheet" {
            return XmlNode::Element(without_default_font_scale(node));
        }
        if node.name().raw() != "font"
            || attr(node, "kind") != Some("Absolute")
            || attr(node, "scale") != Some("100")
        {
            return child.clone();
        }
        let attributes = node
            .attributes()
            .iter()
            .filter(|a| !matches!(a.kind(), AttributeKind::Ordinary(name) if name.raw() == "scale"))
            .cloned()
            .collect();
        XmlNode::Element(XmlElement::with_parts(
            node.name().clone(),
            attributes,
            node.children().to_vec(),
        ))
    };
    sheet.with_children(sheet.children().iter().map(normalize).collect())
}

/// Template readback may spell the default scale differently from the source
/// because the exported configuration's compatibility mode selects the spelling.
pub fn spreadsheet_font_scale_equal(expected: &[u8], actual: &[u8]) -> bool {
    let normalize = |bytes: &[u8]| {
        let doc = XmlReader::from_slice(bytes).ok()?;
        let root = doc.root();
        (root.name().raw() == "document" && namespace(root) == Some(SPREADSHEET_NS))
            .then(|| doc.with_root(without_default_font_scale(root)))
    };
    match (normalize(expected), normalize(actual)) {
        (Some(expected), Some(actual)) => documents_equal(&expected, &actual),
        _ => false,
    }
}

/// EDT can omit a picture placeholder's zero index and emit redundant height
/// values or repeated regions on full-column merges.
pub fn spreadsheet_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    fn full_column_merge_key(node: &XmlElement) -> Option<(&str, &str)> {
        if node.name().raw() != "merge"
            || !node.attributes().is_empty()
            || scalar(node, "r") != Some("-1")
        {
            return None;
        }
        let column = scalar(node, "c")?;
        let width = scalar(node, "w")?;
        if column.parse::<u32>().is_err() || width.parse::<u32>().ok()? == 0 {
            return None;
        }
        let height = scalar(node, "h");
        let names = if let Some(height) = height {
            height.parse::<u32>().ok()?;
            &["r", "c", "h", "w"][..]
        } else {
            &["r", "c", "w"][..]
        };
        if node.children().iter().any(|child| {
            !matches!(child, XmlNode::Text(text) if text.value().trim().is_empty())
                && !matches!(child, XmlNode::Element(_))
        }) || !elements(node)
            .map(|child| child.name().raw())
            .eq(names.iter().copied())
        {
            return None;
        }
        Some((column, width))
    }

    fn normalize_column_merges(root: XmlElement, collapse_duplicates: bool) -> XmlElement {
        let mut seen = std::collections::BTreeSet::new();
        let children = root
            .children()
            .iter()
            .filter_map(|child| {
                let XmlNode::Element(node) = child else {
                    return Some(child.clone());
                };
                let Some(key) = full_column_merge_key(node) else {
                    return Some(child.clone());
                };
                if collapse_duplicates && !seen.insert(key) {
                    return None;
                }
                let children = node
                    .children()
                    .iter()
                    .filter(|child| !matches!(child, XmlNode::Element(element) if element.name().raw() == "h"))
                    .cloned()
                    .collect();
                Some(XmlNode::Element(node.with_children(children)))
            })
            .collect();
        root.with_children(children)
    }

    fn without_sheet_defaults(root: &XmlElement) -> Option<XmlElement> {
        if root.name().raw() != "document"
            || namespace(root) != Some(SPREADSHEET_NS)
            || attr(root, "xml:space").is_some()
        {
            return None;
        }
        let root = without_default_font_scale(root);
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
        without_sheet_defaults(expected.root()),
        without_sheet_defaults(actual.root()),
    ) else {
        return false;
    };
    let expected = expected.with_root(normalize_column_merges(a, true));
    let actual = actual.with_root(normalize_column_merges(b, false));
    documents_equal(&expected, &actual) || spreadsheet_readback::equivalent(&expected, &actual)
}

#[cfg(test)]
mod tests {
    #[test]
    fn omitted_table_services_require_the_whole_empty_quartet_and_exact_source() {
        let wrap = |services: &str, field_services: &str| {
            format!(
                "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:v8='http://v8.1c.ru/8.1/data/core' version='2.20'><ChildItems><Table name='Rows' id='1'><DataPath>Rows</DataPath><ContextMenu name='RowsMenu' id='2'/><AutoCommandBar name='RowsBar' id='3'/>{services}<Events><Event name='Selection'>RowsSelection</Event></Events><ChildItems><LabelField name='Probe' id='4'>{field_services}</LabelField></ChildItems></Table></ChildItems><Attributes><Attribute name='Rows' id='1'><Type><v8:Type>cfg:DynamicList</v8:Type></Type></Attribute></Attributes></Form>"
            )
        };
        let tooltip = "<ExtendedTooltip name='RowsExtendedTooltip' id='5'/>";
        let services = concat!(
            "<ExtendedTooltip name='RowsExtendedTooltip' id='5'/>",
            "<SearchStringAddition name='RowsSearchString' id='6'><AdditionSource><Item>Rows</Item><Type>SearchStringRepresentation</Type></AdditionSource><ContextMenu name='RowsSearchStringContextMenu' id='7'/><ExtendedTooltip name='RowsSearchStringExtendedTooltip' id='8'/></SearchStringAddition>",
            "<ViewStatusAddition name='RowsViewStatus' id='9'><AdditionSource><Item>Rows</Item><Type>ViewStatusRepresentation</Type></AdditionSource><ContextMenu name='RowsViewStatusContextMenu' id='10'/><ExtendedTooltip name='RowsViewStatusExtendedTooltip' id='11'/></ViewStatusAddition>",
            "<SearchControlAddition name='RowsSearchControl' id='12'><AdditionSource><Item>Rows</Item><Type>SearchControl</Type></AdditionSource><ContextMenu name='RowsSearchControlContextMenu' id='13'/><ExtendedTooltip name='RowsSearchControlExtendedTooltip' id='14'/></SearchControlAddition>",
        );
        let field_services = "<ContextMenu name='ProbeContextMenu' id='15'/><ExtendedTooltip name='ProbeExtendedTooltip' id='16'/>";
        let source = wrap("", "");
        let actual = wrap(services, field_services);
        let eq = super::implicit_form_control_services_input_equal;
        assert!(eq(source.as_bytes(), actual.as_bytes()));
        let object_table = |xml: &str| {
            xml.replace(
                "<DataPath>Rows</DataPath>",
                "<DataPath>Book.Rows</DataPath>",
            )
            .replace("<Attribute name='Rows'", "<Attribute name='Book'")
            .replace(
                "cfg:DynamicList</v8:Type></Type>",
                "cfg:CatalogObject.Books</v8:Type></Type><MainAttribute>true</MainAttribute>",
            )
        };
        let before = object_table(&source);
        let after = object_table(&actual);
        assert!(eq(before.as_bytes(), after.as_bytes()));
        for negative in ["Other.Rows", "Book.Rows.Other"] {
            assert!(!eq(
                before.replace("Book.Rows", negative).as_bytes(),
                after.replace("Book.Rows", negative).as_bytes()
            ));
        }
        assert!(!eq(wrap(tooltip, "").as_bytes(), actual.as_bytes()));
        assert!(!eq(
            source.as_bytes(),
            wrap(tooltip, field_services).as_bytes()
        ));
        for changed in [
            actual.replace("RowsSelection", "OtherHandler"),
            actual.replace("<Item>Rows</Item>", "<Item>OtherRows</Item>"),
            actual.replace(
                "<Type>ViewStatusRepresentation</Type>",
                "<Type>SearchControl</Type>",
            ),
            actual.replace(
                "id='5'/>",
                "id='5'><Title>Authored</Title></ExtendedTooltip>",
            ),
            actual.replace("id='11'/>", "id='30'/>"),
        ] {
            assert!(!eq(source.as_bytes(), changed.as_bytes()));
        }
    }

    #[test]
    fn anonymous_label_column_services_are_the_only_accepted_completion() {
        let wrap = |table: &str, services: &str| {
            format!(
                "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.20'><ChildItems><{table} id='1' name='List'><ChildItems><LabelField id='2' name='Probe'>{services}</LabelField></ChildItems></{table}></ChildItems></Form>"
            )
        };
        let controls = "<ContextMenu name='ProbeContextMenu' id='3'/><ExtendedTooltip name='ProbeExtendedTooltip' id='4'/>";
        let source = wrap("Table", "");
        let actual = wrap("Table", controls);
        let eq = super::implicit_form_control_services_input_equal;
        assert!(eq(source.as_bytes(), actual.as_bytes()));
        assert!(!eq(
            wrap("UsualGroup", "").as_bytes(),
            wrap("UsualGroup", controls).as_bytes()
        ));
        assert!(!eq(
            wrap("Table", "<ContextMenu name='ProbeContextMenu' id='3'/>").as_bytes(),
            actual.as_bytes()
        ));
        for changed in [
            actual.replace("id='4'", "id='5'"),
            actual.replace("ProbeContextMenu", "OtherMenu"),
            actual.replace(
                "id='3'/>",
                "id='3'><Autofill>false</Autofill></ContextMenu>",
            ),
            actual.replace(
                "id='4'/>",
                "id='4'><Title>Authored</Title></ExtendedTooltip>",
            ),
        ] {
            assert!(!eq(source.as_bytes(), changed.as_bytes()));
        }
    }

    #[test]
    fn spreadsheet_preserves_effective_cell_formats_after_pool_renumbering() {
        let input = include_str!("../tests/fixtures/spreadsheet-editor-format.xml");
        let output = include_str!("../tests/fixtures/spreadsheet-native-format.xml");
        assert!(super::spreadsheet_source_input_equal(
            input.as_bytes(),
            output.as_bytes()
        ));
        for (original, changed) in [
            ("<f>1</f>", "<f>2</f>"),
            ("<font>0</font>", "<font>1</font>"),
            ("<border>0</border>", "<border>1</border>"),
            ("<i>3</i>", "<i>2</i>"),
            ("<h>1</h>", "<h>2</h>"),
            ("Example label", "Changed label"),
            ("<parameter>ExampleParameter", "<parameter>ChangedParameter"),
            (
                "<fillType>Parameter</fillType>",
                "<fillType>Template</fillType>",
            ),
        ] {
            let changed_output = output.replacen(original, changed, 1);
            assert_ne!(output, changed_output);
            assert!(
                !super::spreadsheet_source_input_equal(input.as_bytes(), changed_output.as_bytes()),
                "{original}"
            );
        }
    }

    #[test]
    fn spreadsheet_rejects_pool_rewrites_behind_scoped_attributes() {
        let form = |attributes: &str, widths: [u8; 2]| {
            format!(
                "<document xmlns='http://v8.1c.ru/8.2/data/spreadsheet'><rowsItem{attributes}><row><c><c><f>1</f></c></c></row></rowsItem><format><width>{}</width></format><format><width>{}</width></format></document>",
                widths[0], widths[1],
            )
        };
        let input = form(" xmlns:unused='urn:example'", [10, 20]);
        let actual = form("", [20, 10]);
        assert!(!super::spreadsheet_source_input_equal(
            input.as_bytes(),
            actual.as_bytes()
        ));
    }

    #[test]
    fn spreadsheet_rejects_font_pool_rewrites_behind_scoped_attributes() {
        let form = |format_attributes: &str, reference_attributes: &str, fonts: [&str; 2]| {
            format!(
                "<document xmlns='http://v8.1c.ru/8.2/data/spreadsheet'><font faceName='{}'/><font faceName='{}'/><format{format_attributes}><font{reference_attributes}>0</font></format></document>",
                fonts[0], fonts[1],
            )
        };
        let attribute = " xmlns:unused='urn:example'";
        let actual = form("", "", ["B", "A"]);
        for input in [
            form(attribute, "", ["A", "B"]),
            form("", attribute, ["A", "B"]),
        ] {
            assert!(!super::spreadsheet_source_input_equal(
                input.as_bytes(),
                actual.as_bytes()
            ));
        }
    }

    #[test]
    fn spreadsheet_checks_every_print_header_and_footer_format_reference() {
        let input = include_str!("../tests/fixtures/spreadsheet-editor-format.xml");
        let output = include_str!("../tests/fixtures/spreadsheet-native-format.xml");
        let equivalent = super::spreadsheet_source_input_equal;
        for tag in [
            "leftHeader",
            "leftFooter",
            "centerHeader",
            "centerFooter",
            "rightHeader",
            "rightFooter",
        ] {
            let with_format = |source: &str, index: usize| {
                source.replace(
                    "</document>",
                    &format!("<{tag}><f>{index}</f></{tag}></document>"),
                )
            };
            let expected = with_format(input, 1);
            assert!(
                !equivalent(expected.as_bytes(), with_format(output, 1).as_bytes()),
                "{tag} points to a different format"
            );
            assert!(
                equivalent(expected.as_bytes(), with_format(output, 2).as_bytes()),
                "{tag} points to the same format"
            );
        }
    }

    #[test]
    fn spreadsheet_collapses_only_exact_full_column_merges() {
        use super::spreadsheet_source_input_equal as equivalent;
        let wrap = |regions: &str| {
            format!("<document xmlns='http://v8.1c.ru/8.2/data/spreadsheet'>{regions}</document>")
        };
        let one = "<merge><r>-1</r><c>13</c><w>7</w></merge>";
        let other = "<merge><r>-1</r><c>13</c><w>8</w></merge>";
        let with_duplicates = wrap(&format!("{one}{other}{one}"));
        let unique = wrap(&format!("{one}{other}"));
        let measured = "<merge><r>-1</r><c>24</c><h>2</h><w>11</w></merge>";
        let native = "<merge><r>-1</r><c>24</c><w>11</w></merge>";
        assert!(equivalent(
            wrap(&format!("{measured}{measured}")).as_bytes(),
            wrap(native).as_bytes()
        ));
        assert!(equivalent(with_duplicates.as_bytes(), unique.as_bytes()));
        assert!(!equivalent(unique.as_bytes(), with_duplicates.as_bytes()));
        assert!(!equivalent(
            with_duplicates.as_bytes(),
            wrap(one).as_bytes()
        ));
        for distinct in [
            one.replace("<r>-1</r>", "<r>0</r>"),
            one.replace("<w>7</w>", "<h>-1</h><w>7</w>"),
            one.replace("<merge>", "<merge xmlns='other'>"),
            one.replace("<w>7</w>", "<w>7</w><!-- content -->"),
        ] {
            assert!(!equivalent(
                wrap(&format!("{one}{distinct}")).as_bytes(),
                wrap(one).as_bytes()
            ));
        }
    }

    #[test]
    fn command_bar_button_tooltip_precedes_its_table_services() {
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><Table name="Rows" id="1"><ContextMenu name="Menu" id="2"/><AutoCommandBar name="Bar" id="3"><ChildItems><Button name="Print" id="4"><Type>CommandBarButton</Type><CommandName>Form.Command.Print</CommandName></Button></ChildItems></AutoCommandBar></Table></ChildItems></Form>"#;
        let returned = source
            .replace(
                "</Button>",
                r#"<ExtendedTooltip name="PrintExtendedTooltip" id="5"/></Button>"#,
            )
            .replace(
                "</Table>",
                r#"<ExtendedTooltip name="RowsExtendedTooltip" id="6"/></Table>"#,
            );
        assert!(super::implicit_form_control_services_input_equal(
            source.as_bytes(),
            returned.as_bytes()
        ));
        assert!(!super::implicit_form_control_services_input_equal(
            source.as_bytes(),
            returned.replace("PrintExtendedTooltip", "Other").as_bytes()
        ));
    }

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

    #[test]
    fn table_omitted_extended_tooltip_matches_synthesized_service_in_v2_21() {
        let source = concat!(
            "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.21'>",
            "<ChildItems><Table name='Items' id='1'>",
            "<ContextMenu name='ItemsCM' id='2'/>",
            "<AutoCommandBar name='ItemsCB' id='3'/>",
            "<SearchStringAddition name='ItemsSS' id='4'/>",
            "<ChildItems/>",
            "</Table></ChildItems><Attributes/></Form>"
        );
        let rendered = source.replace(
            "<SearchStringAddition name='ItemsSS' id='4'/>",
            concat!(
                "<ExtendedTooltip name='ItemsExtendedTooltip' id='5'/>",
                "<SearchStringAddition name='ItemsSS' id='4'>",
                "<AdditionSource><Item>Items</Item><Type>SearchStringRepresentation</Type></AdditionSource>",
                "<ContextMenu name='ItemsSSContextMenu' id='6'/>",
                "<ExtendedTooltip name='ItemsSSExtendedTooltip' id='7'/>",
                "</SearchStringAddition>",
            ),
        );
        assert!(implicit_form_control_services_input_equal(
            source.as_bytes(),
            rendered.as_bytes()
        ));
        assert!(!implicit_form_control_services_input_equal(
            source.as_bytes(),
            rendered
                .replace("ItemsExtendedTooltip", "OtherTooltip")
                .as_bytes()
        ));
    }
}
