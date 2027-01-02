//! One isolated probe per code, inactive default or structured property.
//! Compare the measured element with its native siblings. Generated service
//! names and the enclosing form's namespace declarations are outside the probe.
use super::slot_tests::at;
use super::*;
use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_schema::form_slots::{self, Build};
use quick_xml::{Reader, events::Event};

const FORM: &str = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
    xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
    xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema"
    xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"
    xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" version="2.20">"#;
const BAR: &str = r#"<AutoCommandBar name="Bar" id="-1"/>"#;
const MENU: &str = r#"<ContextMenu name="Menu" id="2"/>"#;
const TIP: &str = r#"<ExtendedTooltip name="Tip" id="3"/>"#;
const PATH: &str = "<DataPath>Rows</DataPath>";
const ATTRS: &str = r#"<Attributes><Attribute name="Rows" id="1"><Type><v8:Type>v8:ValueTable</v8:Type></Type>
    <Columns><Column name="Icon" id="2"><Type><v8:Type>xs:boolean</v8:Type></Type></Column></Columns>
    </Attribute></Attributes>"#;

fn addition(tag: &str, kind: &str, id: u32) -> String {
    format!(
        r#"<{tag} name="A{id}" id="{id}"><AdditionSource><Item>Probe</Item><Type>{kind}</Type></AdditionSource>
        <ContextMenu name="M{id}" id="{}"/><ExtendedTooltip name="T{id}" id="{}"/></{tag}>"#,
        id + 1,
        id + 2
    )
}

fn view_status() -> String {
    addition("ViewStatusAddition", "ViewStatusRepresentation", 8)
}

fn table_services() -> String {
    format!(
        r#"{MENU}<AutoCommandBar name="Tools" id="4"/>{TIP}{}{}{}"#,
        addition("SearchStringAddition", "SearchStringRepresentation", 5),
        view_status(),
        addition("SearchControlAddition", "SearchControl", 11),
    )
}

fn dynamic_list_form(root: &str, children: &str) -> String {
    let head = FORM.replace(
        "version=",
        r#"xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" version="#,
    );
    format!(
        r#"{head}{root}{BAR}{children}<Attributes><Attribute name="Rows" id="1">
        <Type><v8:Type>cfg:DynamicList</v8:Type></Type><MainAttribute>true</MainAttribute>
        <Settings xsi:type="DynamicList"><ManualQuery>false</ManualQuery>
        <DynamicDataRead>true</DynamicDataRead></Settings></Attribute></Attributes></Form>"#
    )
}

#[test]
fn new_list_root_materializes_the_empty_group_reference() -> Result<()> {
    for trigger in [
        r#"<Events><Event name="OnOpen">OpenForm</Event></Events>"#,
        "<CommandSet><ExcludedCommand>CustomizeForm</ExcludedCommand></CommandSet>",
    ] {
        let xml = dynamic_list_form(trigger, "");
        let packed = pack_native_form_body_blob_through(xml.as_bytes(), None, None, None)?;
        assert!(RootPatchDefaults::read_base(&packed.blob, false)?.empty_group_list);
        let old = compile_native_form_body_ordinary_with_defaults(
            xml.as_bytes(),
            None,
            None,
            None,
            RootPatchDefaults::default(),
        )?;
        let old_blob = deflate_raw(old.as_bytes())?;
        let patched = pack_native_form_body_blob_for_patch(
            xml.as_bytes(),
            None,
            None,
            None,
            Some(&old_blob),
        )?;
        assert!(!RootPatchDefaults::read_base(&patched.blob, false)?.empty_group_list);
        assert_eq!(
            export(&parse_form_body_blob(&patched.blob)?)?,
            export(&parse_form_body_blob(&packed.blob)?)?
        );
    }
    let quiet = dynamic_list_form("", "");
    let packed = pack_native_form_body_blob_through(quiet.as_bytes(), None, None, None)?;
    assert!(!RootPatchDefaults::read_base(&packed.blob, false)?.empty_group_list);
    Ok(())
}

#[test]
fn list_table_stores_defaults_around_its_settings_group() -> Result<()> {
    for (trigger, group, expected) in [
        (
            r#"<Events><Event name="OnActivateRow">Activate</Event></Events>"#,
            "",
            r#",15,{"U"},16,{"N",0},19,{"S",""},20,"#,
        ),
        (
            "<CommandSet><ExcludedCommand>Copy</ExcludedCommand></CommandSet>",
            "<UserSettingsGroup>Probe</UserSettingsGroup>",
            r#",15,{"U"},16,{"N",1},19,{"S",""},20,"#,
        ),
    ] {
        let children = format!(
            r#"<ChildItems><Table name="Probe" id="1">{PATH}
            <TopLevelParent xsi:nil="true"/>{group}{trigger}{}</Table></ChildItems>"#,
            table_services()
        );
        let xml = dynamic_list_form("", &children);
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        let table = only_child(&parsed.layout)?;
        assert!(table.contains(expected));
        let blob = deflate_raw(body.as_bytes())?;
        assert!(RootPatchDefaults::read_base(&blob, false)?.empty_group_list);
        let old = compile_native_form_body_ordinary_with_defaults(
            xml.as_bytes(),
            None,
            None,
            None,
            RootPatchDefaults::default(),
        )?;
        assert_eq!(export(&parsed)?, export(&parse_form_body_plain(&old)?)?);
    }
    Ok(())
}

#[test]
fn new_settings_tables_omit_the_empty_picture_string() -> Result<()> {
    for property in [
        "<ViewMode>All</ViewMode>",
        "<SettingsNamedItemDetailedRepresentation>false</SettingsNamedItemDetailedRepresentation>",
    ] {
        let xml = format!(
            r#"{FORM}{BAR}<ChildItems><Table name="Probe" id="1">{PATH}{property}{}
            </Table></ChildItems>{ATTRS}</Form>"#,
            table_services()
        );
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        let old = compile_native_form_body_ordinary_with_defaults(
            xml.as_bytes(),
            None,
            None,
            None,
            RootPatchDefaults::default(),
        )?;
        let current = parse_form_body_plain(&body)?;
        let previous = parse_form_body_plain(&old)?;
        let picture = r#",19,{"S",""},"#;
        assert!(only_child(&previous.layout)?.contains(picture));
        assert!(!only_child(&current.layout)?.contains(picture));
        assert_eq!(export(&current)?, export(&previous)?);
    }
    Ok(())
}

fn standard_button(command: &str) -> String {
    format!(
        r#"<Button name="Run" id="91"><Type>UsualButton</Type>
        <CommandName>{command}</CommandName><ExtendedTooltip name="RunTip" id="92"/></Button>"#
    )
}

#[test]
fn table_defaults_follow_the_standard_command_target() -> Result<()> {
    let button = standard_button("Form.Item.Probe.StandardCommand.Add");
    let filter = r#"<RowFilter xsi:nil="true"/>"#;
    for (property, target, picture) in [
        ("", "", false),
        (filter, "", false),
        (filter, button.as_str(), true),
        ("<ViewMode>All</ViewMode>", button.as_str(), true),
    ] {
        let xml = format!(
            r#"{FORM}{BAR}<ChildItems><Table name="Probe" id="1">{PATH}{property}{}
            </Table>{target}</ChildItems>{ATTRS}</Form>"#,
            table_services()
        );
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        assert_eq!(body.contains(r#",19,{"S",""},"#), picture);
        let old = compile_native_form_body_ordinary_with_defaults(
            xml.as_bytes(),
            None,
            None,
            None,
            RootPatchDefaults::default(),
        )?;
        assert_eq!(
            export(&parse_form_body_plain(&body)?)?,
            export(&parse_form_body_plain(&old)?)?
        );
    }

    let children = format!(
        r#"<ChildItems>{}<Table name="Probe" id="1">{PATH}
        <TopLevelParent xsi:nil="true"/>{}</Table></ChildItems>"#,
        standard_button("Form.Item.Probe.StandardCommand.Create"),
        table_services()
    );
    let xml = dynamic_list_form("", &children);
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    assert!(body.contains(r#",15,{"U"},16,{"N",0},19,{"S",""},20,"#));
    Ok(())
}

#[test]
fn only_main_list_tables_share_form_standard_commands() -> Result<()> {
    for (root, button, defaults) in [
        (
            "",
            standard_button("Form.StandardCommand.CustomizeForm"),
            true,
        ),
        (
            "<CommandSet><ExcludedCommand>CustomizeForm</ExcludedCommand></CommandSet>",
            String::new(),
            true,
        ),
        (
            r#"<Events><Event name="OnOpen">OpenForm</Event></Events>"#,
            String::new(),
            false,
        ),
    ] {
        let children = format!(
            r#"<ChildItems><Table name="Probe" id="1">{PATH}
            <TopLevelParent xsi:nil="true"/>{}</Table>{button}</ChildItems>"#,
            table_services()
        );
        let xml = dynamic_list_form(root, &children);
        let other = xml.replace("<MainAttribute>true</MainAttribute>", "");
        let stored = r#",15,{"U"},16,{"N",0},19,{"S",""},20,"#;
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        assert_eq!(body.contains(stored), defaults);
        let blob = deflate_raw(body.as_bytes())?;
        assert!(RootPatchDefaults::read_base(&blob, false)?.empty_group_list);
        let secondary = compile_native_form_body_through(other.as_bytes(), None, None, None)?;
        assert!(!secondary.contains(stored));
    }
    Ok(())
}

fn element(name: &str, value: &str) -> String {
    if let Some(attrs) = value.strip_prefix('@') {
        format!("<{name} {attrs}/>")
    } else {
        format!("<{name}>{value}</{name}>")
    }
}

fn root_properties(name: &str, property: &str) -> String {
    let document = [
        ("AutoTime", "CurrentOrLast"),
        ("UsePostingMode", "Auto"),
        ("RepostOnWrite", "true"),
    ];
    let report = [
        ("ReportFormType", "Main"),
        ("AutoShowState", "Auto"),
        ("ReportResultViewMode", "Auto"),
        ("ViewModeApplicationOnSetReportResult", "Auto"),
    ];
    for group in [document.as_slice(), report.as_slice()] {
        if group.iter().any(|(key, _)| *key == name) {
            return group
                .iter()
                .map(|&(key, default)| {
                    if key == name {
                        property.to_string()
                    } else {
                        element(key, default)
                    }
                })
                .collect();
        }
    }
    if name == "UseForFoldersAndItems" {
        return property.to_string();
    }
    format!("{property}<UseForFoldersAndItems>Items</UseForFoldersAndItems>")
}

// Independent sibling anchors from the single-property native exports.
fn form(tag: &str, name: &str, property: &str) -> String {
    if tag == "Form" {
        let root = root_properties(name, property);
        return format!("{FORM}{root}{BAR}<Attributes/></Form>");
    }
    let body = match tag {
        "Button" => {
            let kind = if name == "Type" {
                ""
            } else {
                "<Type>UsualButton</Type>"
            };
            let binding = format!("<CommandName>0</CommandName>{PATH}");
            match name {
                "BackColor"
                | "BackPicture"
                | "BackPictureEffect"
                | "ButtonImportance"
                | "CardPictureAndTitleAlign"
                | "PictureHeight"
                | "ShowAsCard"
                | "BorderColor"
                | "CommandUniqueness"
                | "Font"
                | "LocationInCommandBar"
                | "OnMainServerUnavalableBehavior"
                | "Picture"
                | "PictureLocation"
                | "RepresentationInContextMenu"
                | "Shape"
                | "ShapeRepresentation"
                | "TextColor"
                | "Title"
                | "ToolTipRepresentation" => {
                    format!("{kind}{binding}{property}{TIP}")
                }
                _ => format!("{kind}{property}{binding}{TIP}"),
            }
        }
        "Table" => {
            let services = table_services();
            match name {
                "AllowGettingCurrentRowURL"
                | "AutoMaxCardHeight"
                | "MaxCardHeight"
                | "CardBehaviorOnVerticalCompression"
                | "CellHyperlinksRepresentation"
                | "MobileDeviceTableType"
                | "AllowRootChoice"
                | "AutoRefresh"
                | "AutoRefreshPeriod"
                | "BackColor"
                | "BehaviorOnHorizontalCompression"
                | "BorderColor"
                | "ChoiceFoldersAndItems"
                | "CurrentRowUse"
                | "Font"
                | "GroupHorizontalAlign"
                | "GroupVerticalAlign"
                | "OnMainServerUnavalableBehavior"
                | "RefreshRequest"
                | "RestoreCurrentRow"
                | "RowPictureDataPath"
                | "RowsPicture"
                | "SearchControlLocation"
                | "SearchStringLocation"
                | "SettingsNamedItemDetailedRepresentation"
                | "ShowRoot"
                | "TextColor"
                | "Title"
                | "TitleFont"
                | "TitleTextColor"
                | "ToolTip"
                | "ToolTipRepresentation"
                | "UpdateOnDataChange"
                | "ViewStatusLocation" => format!("{PATH}{property}{services}"),
                _ => format!("{property}{PATH}{services}"),
            }
        }
        "CheckBoxField" | "RadioButtonField" => {
            let kind = format!("{}Type", tag.trim_end_matches("Field"));
            let anchor = if name == kind {
                String::new()
            } else {
                element(&kind, "Auto")
            };
            match name {
                "BackColor"
                | "BorderColor"
                | "ColumnsCount"
                | "EditFormat"
                | "EqualColumnsWidth"
                | "EqualItemsWidth"
                | "Font"
                | "ItemHeight"
                | "ItemTitleHeight"
                | "ItemWidth"
                | "TextColor"
                | "TumblerRepresentation" => {
                    format!("{PATH}{anchor}{property}{MENU}{TIP}")
                }
                _ => format!("{PATH}{property}{anchor}{MENU}{TIP}"),
            }
        }
        "ContextMenu" | "AutoCommandBar" => property.to_string(),
        "PDFDocumentField" => format!("{PATH}{property}{MENU}{TIP}{}", view_status()),
        _ if tag.ends_with("Field") => format!("{PATH}{property}{MENU}{TIP}"),
        _ if tag.ends_with("Addition") || tag.ends_with("Decoration") => {
            format!("{property}{MENU}{TIP}")
        }
        _ => format!("{property}{TIP}"),
    };
    let attributes = if name == "RowPictureDataPath" {
        ATTRS
    } else {
        r#"<Attributes><Attribute name="Rows" id="1"><Type><v8:Type>xs:boolean</v8:Type></Type></Attribute></Attributes>"#
    };
    format!(
        r#"{FORM}{BAR}<ChildItems><{tag} name="Probe" id="1">{body}</{tag}></ChildItems>{attributes}</Form>"#
    )
}

fn probes<'a>(name: &str, spec: &'a form_slots::Property) -> Vec<&'a str> {
    let mut values: Vec<&str> = spec.wire_mappings.keys().map(String::as_str).collect();
    if let Some(default) = &spec.default_xml
        && !spec.wire_mappings.contains_key(default)
    {
        values.push(default);
    }
    if !values.is_empty() {
        return values;
    }
    if let Some(number) = spec.number_probe.as_deref() {
        return vec![number];
    }
    vec![match name {
        "RowPictureDataPath" => "Rows.Icon",
        "Mask" => "Example",
        "Title"
        | "ToolTip"
        | "HeaderFormat"
        | "Format"
        | "EditFormat"
        | "InputHint"
        | "CreateButtonsGroupTitle"
        | "DropListHint"
        | "ChoiceButtonTitle"
        | "NonselectedPictureText"
        | "CollapsedRepresentationTitle"
        | "FooterText"
        | "WarningOnEdit" => {
            "<v8:item><v8:lang>en</v8:lang><v8:content>Example</v8:content></v8:item>"
        }
        _ if name.ends_with("Color") => "web:AliceBlue",
        _ if name.ends_with("Font") => r#"@ref="style:NormalTextFont" kind="StyleItem""#,
        _ if name.ends_with("Picture") => {
            "<xr:Ref>StdPicture.Refresh</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent>"
        }
        _ => panic!("missing probe for {name}"),
    }]
}

const SYSTEM_FONT: &str = r#"@bold="true" kind="WindowsFont" ref="sys:DefaultGUIFont""#;
const ABSOLUTE_FONT: &str = r#"@bold="false" faceName="Arial" height="10" italic="false" kind="Absolute" scale="100" strikeout="false" underline="false""#;

// Both specimen sets use two consecutive numbers above the control,
// except for the two PeriodField dimensions and the keyed refresh period.
fn modern_probes(tag: &str, name: &str, spec: &form_slots::Property) -> Vec<String> {
    if spec.number_probe.is_some() {
        let first = match (tag, name) {
            ("PeriodField", "Height") => 10,
            ("PeriodField", "Width") => 17,
            ("Table", "AutoRefreshPeriod") => 1,
            _ => spec.control_wire[0].parse::<u32>().unwrap() + 1,
        };
        return vec![first.to_string(), (first + 1).to_string()];
    }
    let mut values = probes(name, spec);
    if name.ends_with("Color") {
        values.extend(["#12AB34", "win:ButtonFace", "style:FormTextColor"]);
    } else if name.ends_with("Font") {
        values.extend([SYSTEM_FONT, ABSOLUTE_FONT]);
    } else if name.ends_with("Picture") {
        values.push(
            "<xr:Ref>StdPicture.AddListItem</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent>",
        );
    } else if name == "Mask" {
        values.push("Example2");
    }
    values.into_iter().map(str::to_owned).collect()
}

fn only_child(layout: &str) -> Result<&str> {
    let root = scan_braced_fields(layout, 0)?;
    if layout.starts_with("{59,") {
        // The fixture has a 24-member base trailer plus 12 modern members.
        let child = root.len().checked_sub(37).context("short modern form")?;
        anyhow::ensure!(child >= 2 && &layout[root[child - 2].clone()] == "1");
        return Ok(&layout[root[child].clone()]);
    }
    let span = form_layout_root_child_items_span(layout, &root).context("missing child span")?;
    anyhow::ensure!(span.count == 1, "expected one child");
    Ok(&layout[root[span.first_uuid_index + 1].clone()])
}

fn check_storage(
    layout: &str,
    tag: &str,
    name: &str,
    value: &str,
    spec: &form_slots::Property,
) -> Result<()> {
    let modern = layout.starts_with("{59,");
    let record = if tag == "Form" {
        layout
    } else {
        only_child(layout)?
    };
    // These probes address a group in ChildItems, independently of the
    // form's own command bar or a field's companion menu.
    if let Some(kind) = match tag {
        "ContextMenu" => Some("8"),
        "AutoCommandBar" => Some("9"),
        "CommandBar" => Some("0"),
        _ => None,
    } {
        anyhow::ensure!(at(record, &[0])? == "22" && at(record, &[5])? == kind);
        anyhow::ensure!(at(record, &[1, 0])? == "1");
    }
    let ranges = scan_braced_fields(record, 0)?;
    let fields: Vec<_> = ranges.iter().map(|r| record[r.clone()].trim()).collect();
    let codes = spec.wire_mappings.get(value);
    for (i, path) in spec.slot_access.iter().enumerate() {
        let mut path = path.clone();
        if tag == "Table" && path[0] >= 62 {
            let size = if modern { 127 } else { 99 };
            path[0] += fields.len().checked_sub(size).context("short table")?;
        }
        if let Some(key) = spec.bag_key {
            let count = path[0];
            let pairs = fields[count].parse::<usize>()?;
            let key = key.to_string();
            let entry = fields[count + 1..count + 1 + pairs * 2]
                .chunks_exact(2)
                .find(|pair| pair[0] == key)
                .context("missing counted property")?;
            let code = codes.map_or(value, |v| v[i].as_str());
            anyhow::ensure!(
                entry[1].ends_with(&format!(",{code}}}")),
                "bag {key}: {entry:?}"
            );
            continue;
        }
        if codes.is_none() && spec.default_xml.as_deref() == Some(value) {
            let parent = at(record, &path[..path.len() - 1])?;
            anyhow::ensure!(parent == "{0}", "expected inactive tuple, got {parent}");
            continue;
        }
        let stored = at(record, &path)?;
        if let Some(codes) = codes {
            anyhow::ensure!(stored == codes[i], "{path:?}: {stored} != {}", codes[i]);
        } else if name.ends_with("Color") {
            let (space, payload) = match value {
                "#12AB34" => ("0", "3451666"),
                "win:ButtonFace" => ("1", "15"),
                "web:AliceBlue" => ("2", "1"),
                "style:FormTextColor" => ("3", "-3"),
                _ => anyhow::bail!("unknown color probe"),
            };
            let expected = if spec.slot_access.len() == 1 {
                if modern {
                    format!("{{4,{space},{{{payload}}},{space}}}")
                } else {
                    format!("{{3,{space},{{{payload}}}}}")
                }
            } else if i % 3 == 1 {
                payload.to_owned()
            } else {
                space.to_owned()
            };
            anyhow::ensure!(stored == expected, "{path:?}: {stored}");
        } else if name == "MultipleValuesPicture" {
            anyhow::ensure!(stored.starts_with("{4,1,{0,"), "{path:?}: {stored}");
        } else if name.ends_with("Picture") {
            anyhow::ensure!(
                if i == 0 {
                    stored == "1"
                } else {
                    stored.starts_with("{0,")
                },
                "{path:?}: {stored}"
            );
        } else if name.ends_with("Font") {
            let expected = match value {
                ABSOLUTE_FONT => r#"{8,0,575,100,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1,100,0}"#,
                SYSTEM_FONT => "{8,1,4,{0},700,1,100}",
                _ if modern => "{8,2,0,{-31},1,100}",
                _ => "{7,2,0,{-31},1,100}",
            };
            anyhow::ensure!(stored == expected, "{path:?}: {stored}");
        } else if name == "RowPictureDataPath" {
            anyhow::ensure!(stored == "{1,{2}}", "{path:?}: {stored}");
        } else if matches!(tag, "ContextMenu" | "AutoCommandBar")
            && matches!(name, "Title" | "ToolTip")
        {
            anyhow::ensure!(stored == r#"{1,1,{"en","Example"}}"#, "{path:?}: {stored}");
        } else if name == "Mask" {
            anyhow::ensure!(stored.contains(value), "{path:?}: {stored}");
        } else if value.starts_with('<') {
            anyhow::ensure!(stored.contains("Example"), "{path:?}: {stored}");
        } else {
            anyhow::ensure!(stored == value, "{path:?}: {stored}");
        }
    }
    Ok(())
}

// Keep direct siblings in order, including the full XML of the property
// and its scalar neighbours. Service subtrees carry generated identities.
fn projection(xml: &str, tag: &str, property: &str) -> Result<Vec<String>> {
    let mut reader = Reader::from_str(xml);
    let mut stack = Vec::<String>::new();
    let mut result = Vec::new();
    let depth = if tag == "Form" { 1 } else { 3 };
    let mut found = false;
    let mut capture = false;
    loop {
        let event = reader.read_event()?;
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                let name = std::str::from_utf8(e.name().as_ref())?.to_owned();
                let empty = matches!(event, Event::Empty(_));
                if stack.len() + 1 == depth
                    && name == tag
                    && (depth == 1 || stack[1] == "ChildItems")
                {
                    found = true;
                }
                if stack.len() == depth && stack.last().is_some_and(|t| t == tag) && found {
                    capture = name == property
                        || !matches!(
                            name.as_str(),
                            "ContextMenu"
                                | "AutoCommandBar"
                                | "ExtendedTooltip"
                                | "SearchStringAddition"
                                | "ViewStatusAddition"
                                | "SearchControlAddition"
                        );
                    if !capture {
                        result.push(name.clone());
                    }
                }
                if capture {
                    let mut attrs = Vec::new();
                    for attr in e.attributes() {
                        let a = attr?;
                        attrs.push((a.key.as_ref().to_vec(), a.value.into_owned()));
                    }
                    attrs.sort();
                    result.push(format!("<{name}{attrs:?}>"));
                    if empty {
                        result.push(format!("</{name}>"));
                    }
                }
                if !empty {
                    stack.push(name);
                } else if stack.len() == depth {
                    capture = false;
                }
            }
            Event::End(_) => {
                let name = stack.pop().context("unexpected end tag")?;
                if capture {
                    result.push(format!("</{name}>"));
                }
                if stack.len() == depth {
                    capture = false;
                }
                if found && stack.len() + 1 == depth && name == tag {
                    break;
                }
            }
            Event::Text(text) if capture => {
                let text = std::str::from_utf8(text.as_ref())?.trim();
                if !text.is_empty() {
                    result.push(text.to_owned());
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    anyhow::ensure!(found, "missing {tag}");
    Ok(result)
}

fn export(parsed: &ParsedFormBodyBlob) -> Result<String> {
    extract_form_body_xml_from_body_timed(
        parsed,
        &FormParseContext::new(
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            None,
            None,
        ),
        None,
    )
    .context("reader refused generated form")
}

fn check_probe(tag: &str, name: &str, value: &str, spec: &form_slots::Property) -> Result<()> {
    let source = form(tag, name, &element(name, value));
    let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    let storage = check_storage(&parsed.layout, tag, name, value, spec);
    let xml = export(&parsed)?;
    let canonical = match spec.replacement.get(value) {
        Some(replacement) => replacement.as_deref(),
        None => Some(value),
    };
    let mut expected = canonical
        .filter(|v| Some(*v) != spec.default_xml.as_deref())
        .map(|v| element(name, v))
        .unwrap_or_default();
    // Only this probe binds a ValueTable. The 8.3.27.2214 export adds
    // its nil filter after the picture path, before the service controls.
    if tag == "Table" && name == "RowPictureDataPath" {
        expected.push_str(r#"<RowFilter xsi:nil="true"/>"#);
    }
    let expected = projection(&form(tag, name, &expected), tag, name)?;
    let actual = projection(&xml, tag, name)?;
    anyhow::ensure!(
        actual == expected,
        "expected {expected:?}, got {actual:?}, storage {storage:?}"
    );
    storage?;
    Ok(())
}

fn period_record() -> Result<String> {
    let xml = form("PeriodField", "MinWidth", "");
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    Ok(only_child(&parsed.layout)?.to_owned())
}

// The native comparison fixes the coordinates independently of the writer.
fn period_with_width(record: &str, width: &str) -> Result<String> {
    let options = scan_braced_fields(record, 0)?[39].start;
    let cell = scan_braced_fields(record, options)?[11].clone();
    let mut result = record.to_owned();
    result.replace_range(cell, width);
    Ok(result)
}

fn period_body(records: &[&str]) -> Result<Vec<u8>> {
    let kind = native_child_kind_uuid("PeriodField").unwrap();
    let mut layout = format!("{{59,{}", records.len());
    for record in records {
        layout.push_str(&format!(",{kind},{record}"));
    }
    layout.push('}');
    deflate_raw(format!(r#"{{4,{layout},"module",{{0}}}}"#).as_bytes())
}

fn patch_period(base: &[u8], property: &str) -> Result<Vec<u8>> {
    let xml = format!(
        r#"{FORM}<ChildItems><PeriodField name="Probe" id="1">{property}</PeriodField></ChildItems></Form>"#
    );
    let packed = pack_form_body_blob_from_form_xml_through(base, xml.as_bytes(), None, None, None)?;
    Ok(packed.blob)
}

#[test]
fn stored_period_min_width_changes_only_the_measured_cell() -> Result<()> {
    let record = period_record()?;
    for (before, after) in [("1", "17"), ("0", "300"), ("17", "0")] {
        let base = period_body(&[&period_with_width(&record, before)?])?;
        let expected = period_body(&[&period_with_width(&record, after)?])?;
        assert_eq!(patch_period(&base, &element("MinWidth", after))?, expected);
    }
    Ok(())
}

#[test]
fn stored_period_min_width_equal_or_omitted_preserves_bytes() -> Result<()> {
    let record = period_with_width(&period_record()?, "17")?;
    let base = period_body(&[&record])?;
    assert_eq!(patch_period(&base, "<MinWidth>17</MinWidth>")?, base);
    assert_eq!(patch_period(&base, "")?, base);
    let duplicate = period_body(&[&record, &record])?;
    assert_eq!(patch_period(&duplicate, "")?, duplicate);
    Ok(())
}

#[test]
fn stored_period_min_width_requires_a_unique_measured_record() -> Result<()> {
    let record = period_record()?;
    let mut unknown_header = record.clone();
    unknown_header.replace_range(scan_braced_fields(&record, 0)?[0].clone(), "999");
    let mut unknown = record.clone();
    let options = scan_braced_fields(&record, 0)?[39].start;
    unknown.replace_range(scan_braced_fields(&record, options)?[0].clone(), "999");
    for base in [
        period_body(&[&unknown_header])?,
        period_body(&[&unknown])?,
        period_body(&[])?,
        period_body(&[&record, &record])?,
    ] {
        let error = patch_period(&base, "<MinWidth>17</MinWidth>").unwrap_err();
        assert!(
            format!("{error:#}").contains("PeriodField.MinWidth"),
            "{error:#}"
        );
    }
    Ok(())
}

#[test]
fn stored_period_min_width_rejects_invalid_or_duplicate_values() -> Result<()> {
    let base = period_body(&[&period_record()?])?;
    for property in [
        "<MinWidth/>",
        "<MinWidth>-1</MinWidth>",
        "<MinWidth>4294967296</MinWidth>",
        "<MinWidth>1</MinWidth><MinWidth>17</MinWidth>",
    ] {
        let error = patch_period(&base, property).unwrap_err();
        assert!(format!("{error:#}").contains("MinWidth"), "{error:#}");
    }
    Ok(())
}

#[test]
fn replacement_rebuilds_explicit_period_min_width() -> Result<()> {
    let xml = form("PeriodField", "MinWidth", "<MinWidth>17</MinWidth>");
    let stored = pack_native_form_body_blob_through(xml.as_bytes(), None, None, None)?;
    let render =
        |blob: &[u8]| -> Result<Vec<u8>> { Ok(export(&parse_form_body_blob(blob)?)?.into_bytes()) };
    let before = String::from_utf8(render(&stored.blob)?)?;
    let edit = before.replace("<MinWidth>17</MinWidth>", "<MinWidth>300</MinWidth>");
    assert_ne!(before, edit);
    let rebuilt = replace_form_body(
        &stored.blob,
        edit.as_bytes(),
        FormModule::Keep,
        None,
        None,
        false,
        render,
    )?;
    assert!(overlay_form_xml_equal(
        &render(&rebuilt.blob)?,
        edit.as_bytes()
    ));
    Ok(())
}

#[test]
fn period_field_min_width_round_trips_as_u32() -> Result<()> {
    let tag = "PeriodField";
    let name = "MinWidth";
    let spec = form_slots::property(tag, name).unwrap();
    for value in ["1", "17", "300", "4294967295"] {
        check_probe(tag, name, value, spec)?;
    }
    let source = form(tag, name, &element(name, "0"));
    let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    check_storage(&parsed.layout, tag, name, "0", spec)?;
    assert_eq!(
        projection(&export(&parsed)?, tag, name)?,
        projection(&form(tag, name, ""), tag, name)?
    );
    Ok(())
}

#[test]
fn measured_form_slots_check_storage_and_native_readback() -> Result<()> {
    let mut failures = Vec::new();
    let mut properties = 0;
    let mut cases = 0;
    for (tag, entries) in Build::V827.controls() {
        for (name, spec) in entries {
            properties += 1;
            for value in probes(name, spec) {
                cases += 1;
                if let Err(error) = check_probe(tag, name, value, spec) {
                    failures.push(format!("{tag}.{name}={value}: {error:#}"));
                }
            }
        }
    }
    // Relative bindings require a typed owner outside the scalar oracle.
    // Keep the oracle counts independent and run these in the same sweep.
    for (name, member, slot, wire) in LIST_BINDINGS {
        if let Err(error) = list_binding_round_trip(name, member, slot, wire) {
            failures.push(format!("InputField.{name}=Rows.{member}: {error:#}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(properties, 1446);
    assert_eq!(cases, 2796 + 573);
    Ok(())
}

fn modern_xml(tag: &str, name: &str, property: &str, dialect: &str) -> String {
    form(tag, name, property)
        .replace("2.20", dialect)
        .replace(
            "xmlns:web=",
            r#"xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:web="#,
        )
        .replace("<CheckBoxType>Auto</CheckBoxType>", "")
}

fn modern_export(parsed: &ParsedFormBodyBlob, dialect: &str) -> Result<String> {
    let (base, facts) = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(parsed)?;
    use ibcmd_form_body::form_body::{
        DetailedFormBodyExtraction, extract_form_body_xml_for_dialect,
    };

    let result = extract_form_body_xml_for_dialect(
        &base,
        &FormParseContext::new(
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            None,
            None,
        ),
        None,
        None,
        |xml| -> Result<String> {
            let (xml, assets) = crate::form::xml_2_21_writer::apply_form_facts_for_dialect(
                xml,
                &facts,
                &BTreeMap::new(),
                None,
                true,
                dialect == "2.21",
            )?;
            anyhow::ensure!(assets.is_empty(), "unexpected inline resource");
            Ok(xml)
        },
    )?;
    match result {
        Some(DetailedFormBodyExtraction::Emitted { xml, .. }) => Ok(xml),
        Some(DetailedFormBodyExtraction::Rejected { error, .. }) => anyhow::bail!("{error:?}"),
        _ => anyhow::bail!("reader refused generated form"),
    }
}

fn modern_round_trip(
    dialect: &str,
    tag: &str,
    name: &str,
    value: &str,
    spec: &form_slots::Property,
) -> Result<()> {
    let mut input = element(name, value);
    let canonical = match spec.replacement.get(value) {
        Some(replacement) => replacement.as_deref(),
        None => Some(value),
    };
    let mut expected = canonical
        .filter(|v| spec.non_default(v))
        .map(|v| element(name, v))
        .unwrap_or_default();
    match (tag, name, value) {
        ("Table", "RowPictureDataPath", _) => expected.push_str(r#"<RowFilter xsi:nil="true"/>"#),
        (_, "EditMode", "Auto") => expected.push_str("<AutoEditMode>true</AutoEditMode>"),
        (_, "OnMainServerUnavalableBehavior", _) if tag.ends_with("Field") => {
            expected = expected.repeat(3);
        }
        (_, "CellHyperlinkRepresentation", "DontShow") => {
            // The isolated contrast holds the display variant fixed.
            let companion = element("CellHyperlinkDisplayVariant", "Always");
            input.push_str(&companion);
            expected.push_str(&companion);
        }
        _ => {}
    }
    let source = if tag == "CheckBoxField" && name == "CheckBoxType" {
        form(tag, name, &input).replace("2.20", dialect)
    } else {
        modern_xml(tag, name, &input, dialect)
    };
    let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    let layout = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
    anyhow::ensure!(layout.starts_with("{59,"), "expected a modern root");
    check_storage(&layout, tag, name, value, spec)?;
    let xml = modern_export(&parsed, dialect)?;
    let actual = projection(&xml, tag, name)?;
    let expected = projection(&modern_xml(tag, name, &expected, dialect), tag, name)?;
    anyhow::ensure!(actual == expected, "expected {expected:?}, got {actual:?}");
    Ok(())
}

#[test]
fn shared_form_enums_match_measured_storage_and_export() -> Result<()> {
    use ibcmd_format_schema::form::{
        CHILD_ITEMS_WIDTH_VALUES, ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR_2_21_VALUES,
    };
    use ibcmd_format_schema::form_v85_slots::SERVER_BEHAVIOR;

    let width = &CHILD_ITEMS_WIDTH_VALUES;
    let behavior = &ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR_2_21_VALUES;
    for (build, dialect) in [(Build::V851, "2.21"), (Build::V854, "2.22")] {
        for (tag, name, map) in [
            ("Form", "ChildItemsWidth", width),
            ("Page", "ChildItemsWidth", width),
            ("UsualGroup", "ChildItemsWidth", width),
            ("Button", SERVER_BEHAVIOR, behavior),
        ] {
            let spec = build.property(tag, name).unwrap();
            assert_eq!(map.entries.len(), spec.wire_mappings.len());
            for value in spec.wire_mappings.keys() {
                let xml = spec.non_default(value).then_some(value.as_str());
                let code = spec.code(value).unwrap();
                let entry = map.from_brace(code).unwrap();
                assert_eq!(entry.xml, xml, "{dialect} {tag}.{name}={value}");
                assert_eq!(map.from_xml(xml), Some(entry));
                modern_round_trip(dialect, tag, name, value, spec)?;
            }
        }
    }
    Ok(())
}

#[test]
fn modern_codes_in_shared_slots_are_checked_after_dialect_writing() -> Result<()> {
    for (build, dialect) in [(Build::V851, "2.21"), (Build::V854, "2.22")] {
        for (tag, name, value) in [
            (
                "UsualGroup",
                "ControlRepresentation",
                "ButtonInParentElement",
            ),
            ("Button", "PictureLocation", "Bottom"),
            ("ProgressBarField", "Orientation", "HorizontalIfPossible"),
            ("TrackBarField", "Orientation", "HorizontalIfPossible"),
        ] {
            modern_round_trip(
                dialect,
                tag,
                name,
                value,
                build.property(tag, name).unwrap(),
            )?;
        }
    }
    Ok(())
}

#[test]
fn both_modern_sweeps_round_trip_storage_and_ordered_xml() {
    let mut failures = Vec::new();
    for (build, dialect, count, cases) in [
        (Build::V851, "2.21", 1581, 4611),
        (Build::V854, "2.22", 1583, 4619),
    ] {
        let mut properties = 0;
        let mut probes = 0;
        for (tag, entries) in build.controls() {
            for (name, spec) in entries {
                properties += 1;
                for value in modern_probes(tag, name, spec) {
                    probes += 1;
                    if let Err(error) = modern_round_trip(dialect, tag, name, &value, spec) {
                        failures.push(format!("{dialect} {tag}.{name}={value}: {error:#}"));
                    }
                }
            }
        }
        assert_eq!((properties, probes), (count, cases), "{dialect}");
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn stored_modern_period_min_width_preserves_the_record_or_refuses_the_dialect() -> Result<()> {
    for dialect in ["2.21", "2.22"] {
        let source = modern_xml("PeriodField", "MinWidth", "<MinWidth>1</MinWidth>", dialect);
        let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        let layout = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
        let record = only_child(&layout)?;
        assert_eq!(at(record, &[0])?, "48");
        assert_eq!(at(record, &[39, 11])?, "1");
        let base = period_body(&[record])?;
        let overlay = |property: &str| {
            let head = FORM.replace("2.20", dialect);
            let xml = format!(
                r#"{head}<ChildItems><PeriodField name="Probe" id="1">{property}</PeriodField></ChildItems></Form>"#
            );
            pack_form_body_blob_from_form_xml_through(&base, xml.as_bytes(), None, None, None)
        };
        let edit = overlay("<MinWidth>17</MinWidth>");
        if dialect == "2.22" {
            let error = edit.unwrap_err();
            assert!(
                format!("{error:#}").contains("2.22 Form overlay"),
                "{error:#}"
            );
            continue;
        }
        let expected = period_body(&[&period_with_width(record, "17")?])?;
        assert_eq!(edit?.blob, expected);
        assert_eq!(overlay("")?.blob, base);
        assert_eq!(overlay("<MinWidth>1</MinWidth>")?.blob, base);
    }
    Ok(())
}

#[test]
fn modern_period_field_min_width_round_trips_as_u32() -> Result<()> {
    let tag = "PeriodField";
    let name = "MinWidth";
    for (build, dialect) in [(Build::V851, "2.21"), (Build::V854, "2.22")] {
        let spec = build.property(tag, name).unwrap();
        for value in ["1", "17", "300", "4294967295"] {
            modern_round_trip(dialect, tag, name, value, spec)?;
        }
        let source = modern_xml(tag, name, &element(name, "0"), dialect);
        let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        let layout = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
        check_storage(&layout, tag, name, "0", spec)?;
        assert_eq!(
            projection(&modern_export(&parsed, dialect)?, tag, name)?,
            projection(&modern_xml(tag, name, "", dialect), tag, name)?
        );
        let invalid = modern_xml(tag, name, &element(name, "not-number"), dialect);
        assert!(compile_native_form_body_through(invalid.as_bytes(), None, None, None).is_err());
    }
    Ok(())
}

#[test]
fn modern_field_companions_and_duplicate_behavior_are_exact() -> Result<()> {
    let behavior = "OnMainServerUnavalableBehavior";
    let server = element(behavior, "MakeDisable");
    let joint = [
        element("CellHyperlink", "true"),
        element("CellHyperlinkRepresentation", "Show"),
        element("CellHyperlinkDisplayVariant", "Always"),
    ]
    .concat();
    for dialect in ["2.21", "2.22"] {
        for &tag in crate::form::xml_2_21_writer::FIELD_TAGS {
            for (name, properties) in [
                (behavior, server.repeat(3)),
                ("CellHyperlink", joint.clone()),
                (
                    "EditMode",
                    element("EditMode", "EnterOnInput") + &element("AutoEditMode", "true"),
                ),
            ] {
                let xml = modern_xml(tag, name, &properties, dialect);
                let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
                let actual = modern_export(&parse_form_body_plain(&body)?, dialect)?;
                assert_eq!(
                    projection(&actual, tag, name)?,
                    projection(&xml, tag, name)?,
                    "{dialect} {tag}.{name}"
                );
            }
            for invalid in [
                server.repeat(2),
                server
                    .repeat(3)
                    .replacen("MakeDisable", "DontChangeBehavior", 1),
            ] {
                let xml = modern_xml(tag, behavior, &invalid, dialect);
                assert!(
                    compile_native_form_body_through(xml.as_bytes(), None, None, None).is_err()
                );
            }
        }
    }
    Ok(())
}

#[test]
fn modern_default_button_and_command_bar_keep_their_companions() -> Result<()> {
    for dialect in ["2.21", "2.22"] {
        let button = modern_xml(
            "Button",
            "DefaultButton",
            "<DefaultButton>true</DefaultButton>",
            dialect,
        )
        .replace(
            TIP,
            &format!("<ButtonImportance>Main</ButtonImportance>{TIP}"),
        );
        let body = compile_native_form_body_through(button.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        let layout = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
        let record = only_child(&layout)?;
        assert_eq!(at(record, &[11])?, "1");
        assert_eq!(at(record, &[57])?, "0");
        let actual = modern_export(&parsed, dialect)?;
        assert_eq!(
            projection(&actual, "Button", "DefaultButton")?,
            projection(&button, "Button", "DefaultButton")?
        );
        for (location, shown) in [("None", "false"), ("Top", "true"), ("Bottom", "true")] {
            let name = "CommandBarLocation";
            let pair = element(name, location) + &element("ShowCommandBar", shown);
            let source = modern_xml("Form", name, &pair, dialect);
            let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
            let actual = modern_export(&parse_form_body_plain(&body)?, dialect)?;
            assert_eq!(
                projection(&actual, "Form", name)?,
                projection(&source, "Form", name)?
            );
        }
    }
    Ok(())
}

#[test]
fn modern_picture_alias_follows_the_stored_bag_and_target_dialect() -> Result<()> {
    for (tag, bag, last, old, new) in [
        ("PictureDecoration", 18, 14, "6", "8"),
        ("PictureField", 39, 25, "12", "14"),
    ] {
        for (dialect, revision) in [("2.21", old), ("2.22", new)] {
            let input = element("TextColor", "web:AliceBlue") + &element("PictureColor", "#12AB34");
            let xml = modern_xml(tag, "TextColor", &input, dialect);
            let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
            let parsed = parse_form_body_plain(&body)?;
            let layout = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
            let record = only_child(&layout)?;
            assert_eq!(at(record, &[bag, 0])?, revision);
            let (stored, text) = match (dialect, tag) {
                ("2.21", _) => ("{4,0,{3451666},0}", "#12AB34"),
                (_, "PictureDecoration") => ("{4,0,{0},0}", "web:AliceBlue"),
                _ => ("{4,2,{1},2}", "web:AliceBlue"),
            };
            assert_eq!(at(record, &[bag, last])?, stored);
            for target in ["2.21", "2.22"] {
                let value = if revision == "8" && target == "2.21" {
                    "#000000"
                } else {
                    text
                };
                let mut expected = element("TextColor", value);
                if target == "2.21" {
                    expected.push_str(&element("PictureColor", value));
                }
                let expected = modern_xml(tag, "TextColor", &expected, target);
                let actual = modern_export(&parsed, target)?;
                assert_eq!(
                    projection(&actual, tag, "TextColor")?,
                    projection(&expected, tag, "TextColor")?
                );
            }
        }
    }
    Ok(())
}

#[test]
fn modern_dimensions_use_unsigned_numbers_beyond_the_probes() -> Result<()> {
    for (build, dialect) in [(Build::V851, "2.21"), (Build::V854, "2.22")] {
        for (tag, name) in [("Button", "PictureHeight"), ("Table", "MaxCardHeight")] {
            let spec = build.property(tag, name).context("missing dimension")?;
            assert!(spec.number_probe.is_some());
            for value in ["3", "4294967295"] {
                modern_round_trip(dialect, tag, name, value, spec)?;
            }
            let source = |value| modern_xml(tag, name, &element(name, value), dialect);
            let body = compile_native_form_body_through(source("0").as_bytes(), None, None, None)?;
            let actual = modern_export(&parse_form_body_plain(&body)?, dialect)?;
            assert!(
                !actual.contains(&format!("<{name}>")),
                "{dialect} {tag}.{name}"
            );
            for invalid in ["-1", "1.5", "4294967296", ""] {
                let xml = source(invalid);
                let error = compile_native_form_body_through(xml.as_bytes(), None, None, None)
                    .expect_err("invalid dimension");
                let message = format!("{error:#}");
                assert!(message.contains(tag) && message.contains(name), "{message}");
            }
        }
    }
    Ok(())
}

#[test]
fn modern_sweeps_refuse_unknown_values_and_the_rejected_row_action() {
    for dialect in ["2.21", "2.22"] {
        for (tag, name, value) in [
            ("Table", "RowActionsShowType", "ShowAlways"),
            ("Button", "PictureLocation", "Unknown"),
            ("InputField", "TimeChoiceMode", "Unknown"),
        ] {
            let xml = modern_xml(tag, name, &element(name, value), dialect);
            assert!(compile_native_form_body_through(xml.as_bytes(), None, None, None).is_err());
        }
    }
}

#[test]
fn bound_group_header_and_period_footer_use_the_declared_attribute() -> Result<()> {
    for (tag, name, path) in [
        ("ColumnGroup", "HeaderDataPath", &[20, 7][..]),
        ("PeriodField", "FooterDataPath", &[12][..]),
    ] {
        let spec = form_slots::Property {
            slot_access: vec![path.to_vec()],
            bag_key: None,
            number_probe: None,
            default_xml: None,
            control_wire: Vec::new(),
            wire_mappings: BTreeMap::from([("Rows".to_owned(), vec!["{1,{1}}".to_owned()])]),
            replacement: BTreeMap::new(),
        };
        check_probe(tag, name, "Rows", &spec)?;
        for dialect in ["2.21", "2.22"] {
            modern_round_trip(dialect, tag, name, "Rows", &spec)?;
        }
        for bad in [
            element(name, "Missing"),
            element(name, "Rows.Icon"),
            format!("<{name}/>"),
        ] {
            let xml = form(tag, name, &bad);
            assert!(
                compile_native_form_body_through(xml.as_bytes(), None, None, None).is_err(),
                "{tag}: {bad}"
            );
        }
    }
    Ok(())
}

const LIST: &str =
    r#"<Attribute name="Rows" id="7"><Type><v8:Type>v8:ValueListType</v8:Type></Type></Attribute>"#;

fn list_form(properties: &str) -> String {
    format!(
        r#"{FORM}{BAR}<ChildItems><InputField name="Probe" id="1">{PATH}{properties}{MENU}{TIP}</InputField></ChildItems><Attributes>{LIST}</Attributes></Form>"#
    )
}

const LIST_BINDINGS: [(&str, &str, usize, &str); 3] = [
    ("MultipleValueDataPath", "Value", 9, "{1,{0}}"),
    ("MultipleValuePictureDataPath", "Picture", 12, "{1,{3}}"),
    (
        "MultipleValuePresentDataPath",
        "Presentation",
        15,
        "{1,{1}}",
    ),
];

fn list_binding_round_trip(name: &str, member: &str, slot: usize, wire: &str) -> Result<()> {
    let xml = list_form(&element(name, &format!("Rows.{member}")));
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let expected = projection(&xml, "InputField", name)?;
    let parsed = parse_form_body_plain(&body)?;
    let field = only_child(&parsed.layout)?;
    anyhow::ensure!(at(field, &[11])? == "{1,{7}}", "wrong owner");
    let stored = at(field, &[39, 62, slot])?;
    anyhow::ensure!(stored == wire, "expected {wire}, got {stored}");
    let actual = projection(&export(&parsed)?, "InputField", name)?;
    anyhow::ensure!(actual == expected, "expected {expected:?}, got {actual:?}");
    Ok(())
}

#[test]
fn multiple_value_paths_share_one_editor() -> Result<()> {
    let all: String = LIST_BINDINGS
        .iter()
        .map(|&(name, member, _, _)| element(name, &format!("Rows.{member}")))
        .collect();
    let xml = list_form(&all);
    let full = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let actual = export(&parse_form_body_plain(&full)?)?;
    assert_eq!(
        projection(&actual, "InputField", "DataPath")?,
        projection(&xml, "InputField", "DataPath")?
    );
    Ok(())
}

#[test]
fn multiple_value_paths_use_declared_table_column_ids() -> Result<()> {
    let properties = concat!(
        "<MultipleValueDataPath>Rows.Key</MultipleValueDataPath>",
        "<MultipleValuePictureDataPath>Rows.Icon</MultipleValuePictureDataPath>",
        "<MultipleValuePresentDataPath>Rows.Text</MultipleValuePresentDataPath>"
    );
    let table = r#"<Attribute name="Rows" id="7"><Type><v8:Type>v8:ValueTable</v8:Type></Type>
        <Columns>
        <Column name="Text" id="3"><Type><v8:Type>xs:string</v8:Type></Type></Column>
        <Column name="Key" id="1"><Type><v8:Type>xs:boolean</v8:Type></Type></Column>
        <Column name="Icon" id="2"><Type><v8:Type>xs:boolean</v8:Type></Type></Column>
        </Columns></Attribute>"#;
    let xml = list_form(properties).replace(LIST, table);
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    let field = only_child(&parsed.layout)?;
    for (slot, wire) in [(9, "{1,{1}}"), (12, "{1,{2}}"), (15, "{1,{3}}")] {
        assert_eq!(at(field, &[39, 62, slot])?, wire);
    }
    assert_eq!(
        projection(&export(&parsed)?, "InputField", "DataPath")?,
        projection(&xml, "InputField", "DataPath")?
    );
    Ok(())
}

#[test]
fn multiple_value_paths_cannot_change_owner_or_guess_a_member() -> Result<()> {
    let other = LIST.replace("Rows", "Other").replace('7', "8");
    let xml = |property: &str| list_form(property).replace(LIST, &format!("{LIST}{other}"));
    for name in [
        "MultipleValueDataPath",
        "MultipleValuePictureDataPath",
        "MultipleValuePresentDataPath",
    ] {
        for bad in [
            element(name, "Other.Picture"),
            element(name, "Rows.Unknown"),
            element(name, "Rows.RowsCount"),
            format!("<{name}/>"),
        ] {
            let source = xml(&bad);
            assert!(
                compile_native_form_body_through(source.as_bytes(), None, None, None).is_err(),
                "{bad}"
            );
        }
    }
    Ok(())
}

#[test]
fn standalone_service_autofill_uses_its_own_payload() -> Result<()> {
    for (tag, off, on) in [
        ("ContextMenu", "{1,0}", "{1,1}"),
        ("AutoCommandBar", "{0,0,0}", "{0,0,1}"),
    ] {
        let source = |value| form(tag, "Autofill", &element("Autofill", value));
        let disabled = source("false");
        let enabled = source("true");
        let compile =
            |xml: &str| compile_native_form_body_through(xml.as_bytes(), None, None, None);
        let default = form(tag, "Autofill", "");
        for (source, wire, expected) in [
            (&disabled, off, &disabled),
            (&enabled, on, &default),
            (&default, on, &default),
        ] {
            let parsed = parse_form_body_plain(&compile(source)?)?;
            assert_eq!(at(only_child(&parsed.layout)?, &[20])?, wire, "{tag}");
            assert_eq!(
                projection(&export(&parsed)?, tag, "Autofill")?,
                projection(expected, tag, "Autofill")?,
                "{tag}"
            );
        }
    }
    let companion = list_form("").replace(
        MENU,
        r#"<ContextMenu name="Menu" id="2"><Autofill>false</Autofill></ContextMenu>"#,
    );
    let body = compile_native_form_body_through(companion.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    assert_eq!(at(only_child(&parsed.layout)?, &[42, 20])?, "{1,0}");
    Ok(())
}

fn round_trip_control(source: &str, dialect: &str) -> Result<String> {
    let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    if dialect == "2.20" {
        export(&parsed)
    } else {
        modern_export(&parsed, dialect)
    }
}

#[test]
fn importance_survives_field_services_and_empty_groups() -> Result<()> {
    for tag in [
        "GanttChartField",
        "DendrogramField",
        "GeographicalSchemaField",
        "PeriodField",
        "PDFDocumentField",
        "ContextMenu",
    ] {
        let source = form(tag, "", "")
            .replace(
                r#"name="Probe" id="1""#,
                r#"name="Probe" id="1" DisplayImportance="Low""#,
            )
            .replace(r#"id="-1""#, r#"id="-1" DisplayImportance="High""#);
        let xml = round_trip_control(&source, "2.20")?;
        let end = if tag == "ContextMenu" { "/>" } else { ">" };
        assert!(
            xml.contains(&format!(
                r#"<{tag} name="Probe" id="1" DisplayImportance="Low"{end}"#
            )),
            "{xml}"
        );
        assert!(
            xml.contains(r#"id="-1" DisplayImportance="High"/>"#),
            "{xml}"
        );
    }
    Ok(())
}

#[test]
fn common_shortcut_survives_field_group_and_button_headers() -> Result<()> {
    for tag in [
        "PeriodField",
        "TrackBarField",
        "PDFDocumentField",
        "ContextMenu",
        "Popup",
        "ColumnGroup",
        "Button",
        "Page",
        "Pages",
        "UsualGroup",
    ] {
        let shortcut = "<Shortcut>F9</Shortcut>";
        let source = form(tag, "Shortcut", shortcut);
        let xml = round_trip_control(&source, "2.20")?;
        assert_eq!(xml.matches(shortcut).count(), 1, "{tag}: {xml}");
    }
    Ok(())
}

#[test]
fn conditional_visibility_preserves_controls_and_services() -> Result<()> {
    let rights = "<UserVisible><xr:Common>false</xr:Common></UserVisible>";
    for tag in [
        "CalendarField",
        "PeriodField",
        "TrackBarField",
        "PDFDocumentField",
        "ContextMenu",
        "ViewStatusAddition",
    ] {
        let source = form(tag, "UserVisible", rights);
        let xml = round_trip_control(&source, "2.20")?;
        assert_eq!(
            xml.matches("<xr:Common>false</xr:Common>").count(),
            1,
            "{tag}: {xml}"
        );
    }
    Ok(())
}

#[test]
fn modern_field_tail_values_round_trip_outside_input_fields() -> Result<()> {
    for dialect in ["2.21", "2.22"] {
        for (tag, name, value) in [
            ("PeriodField", "AutoWidthInTable", "ByDataAndTitle"),
            ("PeriodField", "CellMark", "IconCircle"),
            ("CalendarField", "CellMark", "ShapeUnderTextOval"),
            ("RadioButtonField", "Orientation", "Horizontal"),
            ("SpreadSheetDocumentField", "PointerType", "Regular"),
        ] {
            let property = element(name, value);
            let source = modern_xml(tag, name, &property, dialect);
            let xml = round_trip_control(&source, dialect)?;
            assert_eq!(
                xml.matches(property.as_str()).count(),
                1,
                "{dialect} {tag}: {xml}"
            );
        }
    }
    Ok(())
}

#[test]
fn modern_table_color_settings_use_separate_tail_members() -> Result<()> {
    for dialect in ["2.21", "2.22"] {
        for (name, value) in [
            ("SaveColors", "ByKeyForUser"),
            ("IconSaveColorsKey", "Icon&amp;Key"),
            ("ShapeSaveColorsKey", "Shape"),
        ] {
            let property = element(name, value);
            let source = modern_xml("Table", name, &property, dialect);
            let xml = round_trip_control(&source, dialect)?;
            assert_eq!(xml.matches(property.as_str()).count(), 1, "{xml}");
        }
    }
    Ok(())
}

#[test]
fn empty_typed_strings_are_distinct_from_absent_properties() -> Result<()> {
    for (tag, name) in [
        ("InputField", "MinValue"),
        ("InputField", "MaxValue"),
        ("Pages", "AssociatedTableElementId"),
        ("UsualGroup", "AssociatedTableElementId"),
    ] {
        let property = format!(r#"<{name} xsi:type="xs:string"/>"#);
        let source = form(tag, name, &property);
        assert!(round_trip_control(&source, "2.20")?.contains(&property));
    }
    Ok(())
}

#[test]
fn addition_source_kind_is_independent_of_control_kind() -> Result<()> {
    let source = form("Table", "", "")
        .replace(">ViewStatusRepresentation<", ">SearchStringRepresentation<")
        .replace(">SearchControl<", ">SearchStringRepresentation<");
    let xml = round_trip_control(&source, "2.20")?;
    assert_eq!(
        xml.matches("<Type>SearchStringRepresentation</Type>")
            .count(),
        3,
        "{xml}"
    );
    assert!(xml.contains("<ViewStatusAddition "));
    assert!(xml.contains("<SearchControlAddition "));
    Ok(())
}

#[test]
fn isolated_empty_table_values_are_strings_not_undefined() -> Result<()> {
    for (name, key) in [("TopLevelParent", "10"), ("RowFilter", "13")] {
        let property = format!("<{name}/>");
        let source = form("Table", name, &property);
        let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        let record = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
        assert!(record.contains(&format!(r#",1,{key},{{"S",""}},"#)));
        assert!(export(&parsed)?.contains(&property));
    }
    Ok(())
}

#[test]
fn table_bar_visibility_follows_its_direct_owner_and_location() -> Result<()> {
    use ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1;

    for dialect in ["2.21", "2.22"] {
        for owner in ["", "GanttChartField", "CalendarField"] {
            for (location, shown, stored, code) in [
                ("", "", "", "2"),
                ("Auto", "", "", "2"),
                ("None", "", "None", "0"),
                ("Top", "", "Top", "1"),
                ("Bottom", "", "Bottom", "1"),
                ("", "false", "None", "0"),
                ("", "true", "Top", "1"),
                ("Bottom", "true", "Bottom", "1"),
                ("None", "true", "Top", "1"),
                ("Bottom", "false", "None", "0"),
                ("Top", "auto", "", "2"),
            ] {
                let property = |name, value: &str| {
                    if value.is_empty() {
                        String::new()
                    } else {
                        element(name, value)
                    }
                };
                let table = format!(
                    r#"<Table name="Probe" id="1">{}{PATH}{}{}</Table>"#,
                    property("CommandBarLocation", location),
                    property("ShowCommandBar", shown),
                    table_services()
                );
                let child = if owner.is_empty() {
                    table
                } else {
                    format!(
                        r#"<{owner} name="Graph" id="21">{PATH}<ContextMenu name="FieldMenu" id="22"/>
                        <ExtendedTooltip name="FieldTip" id="23"/>{table}</{owner}>"#
                    )
                };
                let source = format!("{FORM}{BAR}<ChildItems>{child}</ChildItems>{ATTRS}</Form>")
                    .replace("2.20", dialect);
                let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
                let parsed = parse_form_body_plain(&body)?;
                let (_, facts) = down_convert_form_body_8_5_1(&parsed)?;
                let table = &facts.items["1"];
                let set = !owner.is_empty() || !shown.is_empty();
                assert_eq!(table.tail[11].as_leaf(), Some(if set { "1" } else { "0" }));
                assert_eq!(table.tail[12].as_leaf(), Some(code));
                let xml = modern_export(&parsed, dialect)?;
                let (_, rest) = xml.split_once("<Table ").context("no table")?;
                let (head, _) = rest.split_once("<ContextMenu ").context("no menu")?;
                let value = match code {
                    "0" => "false",
                    "1" => "true",
                    _ => "auto",
                };
                for (name, expected) in [
                    ("ShowCommandBar", if set { value } else { "" }),
                    ("CommandBarLocation", stored),
                ] {
                    let actual = head
                        .split_once(&format!("<{name}>"))
                        .and_then(|(_, text)| text.split_once('<'))
                        .map_or("", |(value, _)| value);
                    assert_eq!(actual, expected, "{source}\n{xml}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn stored_and_adopted_field_tables_materialize_on_a_group_edit() -> Result<()> {
    use ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1;

    // Reproduce a previously unset pair without using the patcher's slot lookup.
    fn unset(body: &str, count: usize) -> Result<Vec<u8>> {
        let mut old = body.to_owned();
        let mut changed = 0;
        for (start, _) in body.match_indices("{73,") {
            let fields = scan_braced_fields(body, start)?;
            if fields.len() == 127 {
                assert_eq!(&body[fields[110].clone()], "1");
                assert_eq!(&body[fields[111].clone()], "2");
                old.replace_range(fields[110].clone(), "0");
                changed += 1;
            }
        }
        assert_eq!(changed, count);
        deflate_raw(old.as_bytes())
    }

    let controls = format!(
        r#"{BAR}<ChildItems><GanttChartField name="Graph" id="21">{PATH}
        <ContextMenu name="FieldMenu" id="22"/><ExtendedTooltip name="FieldTip" id="23"/>
        <Table name="Probe" id="1">{PATH}{}</Table></GanttChartField></ChildItems>
        <Attributes><Attribute name="Rows" id="1"><Type>
        <v8:Type xmlns:d5p1="http://v8.1c.ru/8.2/data/chart">d5p1:GanttChart</v8:Type>
        </Type></Attribute></Attributes>"#,
        table_services()
    );
    for version in ["2.21", "2.22"] {
        let root = FORM.replace("2.20", version);
        let form = |snapshot: &str| format!("{root}{controls}{snapshot}</Form>");
        let edit = |xml: &str| xml.replacen(BAR, &format!("<Group>Vertical</Group>{BAR}"), 1);
        let compile =
            |xml: &str| compile_native_form_body_through(xml.as_bytes(), None, None, None);
        let ordinary = form("");
        let base = unset(&compile(&ordinary)?, 1)?;
        let patched = pack_native_form_body_blob_for_patch(
            edit(&ordinary).as_bytes(),
            None,
            None,
            None,
            Some(&base),
        )?;
        let (_, facts) = down_convert_form_body_8_5_1(&parse_form_body_blob(&patched.blob)?)?;
        assert_eq!(facts.items["1"].tail[11].as_leaf(), Some("1"));

        let adopted = form(&format!(
            r#"<BaseForm version="{version}">{controls}</BaseForm>"#
        ));
        let original = compile(&adopted)?;
        let unset_base = unset(&original, 2)?;
        let blob = crate::adopted_form::adopted_form_body(
            edit(&adopted).as_bytes(),
            None,
            None,
            None,
            &unset_base,
        )?;
        let own = parse_form_body_blob(&blob)?;
        let expected = parse_form_body_plain(&original)?;
        let slot = ibcmd_form_body::adopted_base_record_slot(&own).context("missing snapshot")?;
        assert_eq!(own.trailing[slot], expected.trailing[slot]);
        let (_, facts) = down_convert_form_body_8_5_1(&own)?;
        assert_eq!(facts.items["1"].tail[11].as_leaf(), Some("1"));

        let changed = controls.replace(
            r#"<Table name="Probe" id="1">"#,
            r#"<Table name="Probe" id="1"><CommandBarLocation>Bottom</CommandBarLocation>"#,
        );
        let changed = form(&format!(
            r#"<BaseForm version="{version}">{changed}</BaseForm>"#
        ));
        let error = crate::adopted_form::adopted_form_body(
            changed.as_bytes(),
            None,
            None,
            None,
            &unset_base,
        )
        .unwrap_err();
        assert!(error.to_string().contains("inconsistent snapshot table"));
    }
    Ok(())
}

#[test]
fn nested_table_handlers_keep_the_empty_picture_path_on_modern_import() -> Result<()> {
    let handler = r#"<Events><Event name="OnActivateRow">Activate</Event></Events>"#;
    for dialect in ["2.20", "2.21", "2.22"] {
        for (events, ty) in [
            ("", "v8:ValueTable"),
            (handler, "v8:ValueTable"),
            (handler, "v8:ValueTree"),
            (handler, "v8:ValueListType"),
            (handler, "d5p1:GanttChart"),
        ] {
            let xml = format!(
                r#"{FORM}{BAR}<ChildItems><GanttChartField name="Graph" id="21">{PATH}
                <ContextMenu name="FieldMenu" id="22"/><ExtendedTooltip name="FieldTip" id="23"/>
                <Table name="Probe" id="1">{PATH}{}{events}</Table>
                </GanttChartField></ChildItems><Attributes><Attribute name="Rows" id="1">
                <Type><v8:Type xmlns:d5p1="http://v8.1c.ru/8.2/data/chart">{ty}</v8:Type></Type>
                </Attribute></Attributes></Form>"#,
                table_services()
            )
            .replace("2.20", dialect);
            let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
            let parsed = parse_form_body_plain(&body)?;
            let layout = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
            let active = dialect != "2.20" && !events.is_empty();
            assert_eq!(layout.contains(r#",19,{"S",""},"#), active, "{xml}");
            assert_eq!(
                layout.contains(r#",13,{"U"},19,{"S",""},"#),
                active && ty == "v8:ValueTable",
                "{xml}"
            );
        }
    }
    Ok(())
}

#[test]
fn fields_keep_their_counted_table_as_a_direct_service() -> Result<()> {
    let services = table_services()
        .replace(r#"name="Menu""#, r#"name="TableMenu""#)
        .replace(r#"name="Tip""#, r#"name="TableTip""#)
        .replace(r#"id="2""#, r#"id="21""#)
        .replace(r#"id="3""#, r#"id="22""#)
        .replace("<Item>Probe</Item>", "<Item>Nested</Item>");
    for tag in [
        "CalendarField",
        "PeriodField",
        "TrackBarField",
        "PDFDocumentField",
    ] {
        let table = format!(r#"<Table name="Nested" id="20">{PATH}{services}</Table>"#);
        let (name, property) = match tag {
            "CalendarField" => ("MaxWidth", "<MaxWidth>52</MaxWidth>"),
            "TrackBarField" => ("MaxHeight", "<MaxHeight>52</MaxHeight>"),
            _ => ("", ""),
        };
        let source = form(tag, name, property)
            .replace(&view_status(), "")
            .replace(TIP, &format!("{TIP}{table}"));
        let xml = round_trip_control(&source, "2.20")?;
        assert!(
            xml.contains("\t\t\t<Table name=\"Nested\" id=\"20\">"),
            "{xml}"
        );
        assert_eq!(xml.matches("<Item>Nested</Item>").count(), 3, "{xml}");
        if !property.is_empty() {
            assert!(xml.contains(property), "{xml}");
        }
    }
    Ok(())
}

#[test]
fn calendar_limits_are_independent_dates() -> Result<()> {
    for name in ["BeginOfRepresentationPeriod", "EndOfRepresentationPeriod"] {
        let property = element(name, "2024-01-01T00:00:00");
        let source = form("CalendarField", name, &property);
        let xml = round_trip_control(&source, "2.20")?;
        assert!(xml.contains(&property), "{xml}");
        assert!(!xml.contains("0001-01-01T00:00:00"));
        assert!(round_trip_control(&source.replace("2024-01-01T00:00:00", "bad"), "2.20").is_err());
    }
    Ok(())
}

#[test]
fn zero_width_border_is_an_explicit_style() -> Result<()> {
    let border = r#"<Border width="0"><v8ui:style xsi:type="v8ui:ControlBorderType">WithoutBorder</v8ui:style></Border>"#;
    for (tag, dialect) in [
        ("PeriodField", "2.20"),
        ("ViewStatusAddition", "2.20"),
        ("HTMLDocumentField", "2.22"),
    ] {
        let source = if tag == "ViewStatusAddition" {
            form("Table", "", "").replace(
                r#"<ViewStatusAddition name="A8" id="8">"#,
                &format!(r#"<ViewStatusAddition name="A8" id="8">{border}"#),
            )
        } else {
            form(tag, "Border", border)
        };
        let source = source.replace(
            "version=\"2.20\"",
            &format!(r#"xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" version="{dialect}""#),
        );
        let xml = round_trip_control(&source, dialect)?;
        assert_eq!(xml.matches("<Border width=\"0\">").count(), 1, "{xml}");
        assert!(xml.contains(">WithoutBorder</v8ui:style>"));
    }
    Ok(())
}

#[test]
fn collapsed_group_distinguishes_absent_and_empty_item() -> Result<()> {
    let property = r#"<CollapsedRepresentationItem xsi:type="xs:string"/>"#;
    for dialect in ["2.21", "2.22"] {
        let source = modern_xml(
            "UsualGroup",
            "CollapsedRepresentationItem",
            property,
            dialect,
        );
        let xml = round_trip_control(&source, dialect)?;
        assert!(xml.contains(property), "{xml}");
        let absent = round_trip_control(&source.replace(property, ""), dialect)?;
        assert!(!absent.contains("CollapsedRepresentationItem"));
        assert!(round_trip_control(&source.replace("xs:string", "xs:int"), dialect).is_err());
    }
    Ok(())
}

#[test]
fn representable_document_has_its_own_kind_and_no_html_border() -> Result<()> {
    let tag = "RepresentableDocumentField";
    let source = modern_xml(
        tag,
        "Output",
        "<Output>Disable</Output><Width>52</Width>",
        "2.22",
    );
    validate_form_xml_document(source.as_bytes())?;
    let xml = round_trip_control(&source, "2.22")?;
    assert!(xml.contains("<RepresentableDocumentField "), "{xml}");
    assert!(xml.contains("</RepresentableDocumentField>"));
    assert!(xml.contains("<Output>Disable</Output>"));
    assert!(xml.contains("<Width>52</Width>"));
    assert!(!xml.contains("HTMLDocumentField"));
    assert!(round_trip_control(&source.replace("2.22", "2.21"), "2.21").is_err());
    assert!(
        round_trip_control(&source.replace(MENU, &format!("<Border/>{MENU}")), "2.22").is_err()
    );
    Ok(())
}

#[test]
fn modern_unprojected_members_only_accept_recorded_defaults() -> Result<()> {
    use ibcmd_form_body::layout_8_5_1::{Node, down_convert_form_body_8_5_1};
    for (tag, index, message) in [
        ("CalendarField", 5, "item revision 48 tail member 5"),
        ("Table", 21, "item revision 73 tail member 21"),
        ("ColumnGroup", 1, "property bag 5 tail member 1"),
    ] {
        let source = modern_xml(tag, "", "", "2.22");
        let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        modern_export(&parsed, "2.22")?;
        let (base, mut facts) = down_convert_form_body_8_5_1(&parsed)?;
        let item = facts.items.get_mut("1").unwrap();
        let tail = if tag == "ColumnGroup" {
            &mut item.bag_tail
        } else {
            &mut item.tail
        };
        tail[index] = Node::Leaf("99".to_owned());
        let result = crate::form::xml_2_21_writer::apply_form_facts_for_dialect(
            export(&base)?,
            &facts,
            &BTreeMap::new(),
            None,
            true,
            false,
        );
        let Err(error) = result else {
            panic!("unexpected success for {tag}")
        };
        let text = format!("{error:#}");
        assert!(text.contains(tag) && text.contains(message), "{text}");
    }
    Ok(())
}
