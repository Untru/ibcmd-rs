//! One isolated round trip per code, inactive default or structured property.
//! Compare the measured element with its native siblings. Generated service
//! names and the enclosing form's namespace declarations are outside the probe.
use super::slot_tests::at;
use super::*;
use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_schema::form_slots;
use quick_xml::{Reader, events::Event};

const FORM: &str = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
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
                "BackColor" | "BorderColor" | "ColumnsCount" | "EditFormat"
                | "EqualColumnsWidth" | "EqualItemsWidth" | "Font" | "ItemHeight"
                | "ItemTitleHeight" | "ItemWidth" | "TextColor" => {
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

fn probes<'a>(
    name: &str,
    spec: &'a form_slots::Property,
    raw: &'a serde_json::Value,
) -> Vec<&'a str> {
    let mut values: Vec<&str> = spec.wire_mappings.keys().map(String::as_str).collect();
    if let Some(default) = &spec.default_xml
        && !spec.wire_mappings.contains_key(default)
    {
        values.push(default);
    }
    if !values.is_empty() {
        return values;
    }
    if let Some(number) = raw["number_probe"].as_str() {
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

fn check_storage(
    layout: &str,
    tag: &str,
    name: &str,
    value: &str,
    spec: &form_slots::Property,
) -> Result<()> {
    let root = scan_braced_fields(layout, 0)?;
    let record = if tag == "Form" {
        layout
    } else {
        let span =
            form_layout_root_child_items_span(layout, &root).context("missing child span")?;
        anyhow::ensure!(span.count == 1, "expected one child");
        &layout[root[span.first_uuid_index + 1].clone()]
    };
    let ranges = scan_braced_fields(record, 0)?;
    let fields: Vec<_> = ranges.iter().map(|r| record[r.clone()].trim()).collect();
    let codes = spec.wire_mappings.get(value);
    for (i, path) in spec.slot_access.iter().enumerate() {
        let mut path = path.clone();
        if tag == "Table" && path[0] >= 62 {
            path[0] += fields.len().checked_sub(99).context("short table")?;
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
            let expected = if spec.slot_access.len() == 1 {
                "{3,2,{1}}"
            } else if i == 0 {
                "2"
            } else {
                "1"
            };
            anyhow::ensure!(stored == expected, "{path:?}: {stored}");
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
            anyhow::ensure!(stored == "{7,2,0,{-31},1,100}", "{path:?}: {stored}");
        } else if name == "RowPictureDataPath" {
            anyhow::ensure!(stored == "{1,{2}}", "{path:?}: {stored}");
        } else if name == "Mask" || value.starts_with('<') {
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

fn round_trip(tag: &str, name: &str, value: &str, spec: &form_slots::Property) -> Result<()> {
    let source = form(tag, name, &element(name, value));
    let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&body)?;
    let storage = check_storage(&parsed.layout, tag, name, value, spec);
    let xml = extract_form_body_xml_from_body_timed(
        &parsed,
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
    .context("reader refused generated form")?;
    let canonical = match spec.replacement.get(value) {
        Some(replacement) => replacement.as_deref(),
        None => Some(value),
    };
    let expected = canonical
        .filter(|v| Some(*v) != spec.default_xml.as_deref())
        .map(|v| element(name, v))
        .unwrap_or_default();
    let expected = projection(&form(tag, name, &expected), tag, name)?;
    let actual = projection(&xml, tag, name)?;
    anyhow::ensure!(
        actual == expected,
        "expected {expected:?}, got {actual:?}, storage {storage:?}"
    );
    storage
}

#[test]
fn every_measured_form_slot_round_trips_in_native_order() -> Result<()> {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../ibcmd-schema/data/form-oracle-slots-8.3.27.2214.json"
    ))?;
    let mut failures = Vec::new();
    let mut properties = 0;
    let mut cases = 0;
    for (tag, entries) in data["controls"].as_object().unwrap() {
        for (name, raw) in entries.as_object().unwrap() {
            properties += 1;
            let spec = form_slots::property(tag, name).unwrap();
            for value in probes(name, spec, raw) {
                cases += 1;
                if let Err(error) = round_trip(tag, name, value, spec) {
                    failures.push(format!("{tag}.{name}={value}: {error:#}"));
                }
            }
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

#[test]
fn bound_group_header_and_period_footer_use_the_declared_attribute() -> Result<()> {
    for (tag, name, path) in [
        ("ColumnGroup", "HeaderDataPath", &[20, 7][..]),
        ("PeriodField", "FooterDataPath", &[12][..]),
    ] {
        let spec = form_slots::Property {
            slot_access: vec![path.to_vec()],
            bag_key: None,
            default_xml: None,
            control_wire: Vec::new(),
            wire_mappings: BTreeMap::from([("Rows".to_owned(), vec!["{1,{1}}".to_owned()])]),
            replacement: BTreeMap::new(),
        };
        round_trip(tag, name, "Rows", &spec)?;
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
