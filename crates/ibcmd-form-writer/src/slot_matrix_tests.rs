//! One isolated round trip per code, inactive default or structured property.
//! Compare the measured element with its native siblings. Generated service
//! names and the enclosing form's namespace declarations are outside the probe.
use super::slot_tests::at;
use super::*;
use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_schema::form_slots;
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

fn only_child(layout: &str) -> Result<&str> {
    let root = scan_braced_fields(layout, 0)?;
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
        } else if matches!(tag, "ContextMenu" | "AutoCommandBar")
            && matches!(name, "Title" | "ToolTip")
        {
            anyhow::ensure!(stored == r#"{1,1,{"en","Example"}}"#, "{path:?}: {stored}");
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

fn round_trip(tag: &str, name: &str, value: &str, spec: &form_slots::Property) -> Result<()> {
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
    if matches!(tag, "ContextMenu" | "AutoCommandBar") && spec.non_default(value) {
        let bare = form(tag, name, "");
        let base = compile_native_form_body_through(bare.as_bytes(), None, None, None)?;
        let patched = patch(&base, &source)?;
        check_storage(&patched.layout, tag, name, value, spec)?;
        let actual = projection(&export(&patched)?, tag, name)?;
        anyhow::ensure!(
            actual == expected,
            "patch expected {expected:?}, got {actual:?}"
        );
    }
    Ok(())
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
    // Relative bindings require a typed owner outside the scalar oracle.
    // Keep the oracle counts independent and run these in the same sweep.
    let empty = compile_native_form_body_through(list_form("").as_bytes(), None, None, None)?;
    for (name, member, slot, wire) in LIST_BINDINGS {
        if let Err(error) = list_binding_round_trip(&empty, name, member, slot, wire) {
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

fn patch(body: &str, xml: &str) -> Result<ParsedFormBodyBlob> {
    let properties = adopted_form::parse_template_form(xml.as_bytes())?;
    let packed = pack_form_template(
        body.to_owned(),
        Some(&properties),
        None,
        None,
        None,
        Some(xml.as_bytes()),
    )?;
    parse_form_body_blob(&packed.blob)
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

fn list_binding_round_trip(
    empty: &str,
    name: &str,
    member: &str,
    slot: usize,
    wire: &str,
) -> Result<()> {
    let xml = list_form(&element(name, &format!("Rows.{member}")));
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let expected = projection(&xml, "InputField", name)?;
    let check = |parsed: &ParsedFormBodyBlob| -> Result<()> {
        let field = only_child(&parsed.layout)?;
        anyhow::ensure!(at(field, &[11])? == "{1,{7}}", "wrong owner");
        let stored = at(field, &[39, 62, slot])?;
        anyhow::ensure!(stored == wire, "expected {wire}, got {stored}");
        let actual = projection(&export(parsed)?, "InputField", name)?;
        anyhow::ensure!(actual == expected, "expected {expected:?}, got {actual:?}");
        Ok(())
    };
    check(&parse_form_body_plain(&body)?)?;
    check(&patch(empty, &xml)?).context("patch")
}

#[test]
fn multiple_value_paths_share_one_editor_and_preserve_omitted_bindings() -> Result<()> {
    let empty = compile_native_form_body_through(list_form("").as_bytes(), None, None, None)?;
    let all: String = LIST_BINDINGS
        .iter()
        .map(|&(name, member, _, _)| element(name, &format!("Rows.{member}")))
        .collect();
    let xml = list_form(&all);
    let full = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    // An active tuple keeps both siblings when only the picture is supplied.
    let picture = element("MultipleValuePictureDataPath", "Rows.Picture");
    let partial = xml.replace(&picture, "");
    let active = compile_native_form_body_through(partial.as_bytes(), None, None, None)?;
    for parsed in [
        parse_form_body_plain(&full)?,
        patch(&empty, &xml)?,
        patch(&active, &list_form(&picture))?,
    ] {
        let actual = export(&parsed)?;
        assert_eq!(
            projection(&actual, "InputField", "DataPath")?,
            projection(&xml, "InputField", "DataPath")?
        );
    }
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
    let empty = compile_native_form_body_through(xml("").as_bytes(), None, None, None)?;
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
            assert!(patch(&empty, &source).is_err(), "{bad}");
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
        let base = compile(&default)?;
        let changed = compile(&disabled)?;
        for (parsed, wire, expected) in [
            (parse_form_body_plain(&changed)?, off, &disabled),
            (patch(&base, &disabled)?, off, &disabled),
            (patch(&changed, &enabled)?, on, &default),
        ] {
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

#[test]
fn overlay_refuses_a_foreign_owner_or_service_payload_before_editing() -> Result<()> {
    for (xml, slot, invalid) in [
        (
            list_form(&element("MultipleValuePictureDataPath", "Rows.Picture")),
            11,
            "{1,{8}}",
        ),
        (
            form("ContextMenu", "Autofill", &element("Autofill", "false")),
            20,
            "{0,1,1}",
        ),
    ] {
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        let mut record = only_child(&parsed.layout)?.to_owned();
        replace_braced_field(&mut record, slot, invalid)?;
        let original = record.clone();
        let props = adopted_form::parse_template_form(xml.as_bytes())?;
        assert!(measured_slots::overlay(&mut record, &props, None, None, true).is_err());
        assert_eq!(record, original);
    }
    Ok(())
}

fn patch_plain(body: &str, xml: &str) -> Result<String> {
    let stored = deflate_raw(body.as_bytes())?;
    let packed =
        pack_form_body_blob_from_form_xml_through(&stored, xml.as_bytes(), None, None, None)?;
    Ok(String::from_utf8(inflate_raw(&packed.blob)?)?)
}

/// Wrap the same measured control without recompiling it in a different
/// context. Each group has a real {29} payload and its own retained tooltip.
fn enclose(record: String, xml: String, parent: &str, id: &str) -> Result<(String, String)> {
    use ibcmd_form_native as native;
    let uuid = "11111111-1111-4111-8111-111111111111";
    let wrapper = at(&record, &[0])?.parse::<u8>()?;
    let child_kind = native::child_kind_uuid(if wrapper == 73 { 55 } else { wrapper })
        .context("missing child kind")?;
    let name = format!("Container{id}");
    let record = if parent == "Table" {
        format!(r#"{{73,{{{id},{uuid}}},0,1,0,"{name}",0,0,0,{{1,0}},1,{child_kind},{record}}}"#)
    } else {
        let payload = native::format_usual_group_payload(&native::NativeUsualGroupPayload {
            group: Some("Horizontal"),
            ..native::NativeUsualGroupPayload::plain()
        })
        .context("missing group options")?;
        native::format_group_item(&native::NativeGroupItem {
            id,
            name: &name,
            tooltip_title: r#"{1,1,{"en","Retained"}}"#,
            payload: &payload,
            children: &[(child_kind, record)],
            ..native::NativeGroupItem::default()
        })
        .context("missing group")?
    };
    let group = if parent == "Table" {
        ""
    } else {
        "<Group>Horizontal</Group>"
    };
    let xml = format!(
        r#"<{parent} name="{name}" id="{id}">{group}<ChildItems>{xml}</ChildItems></{parent}>"#
    );
    Ok((record, xml))
}

#[test]
fn every_matrix_control_keeps_its_bytes_and_changes_only_visibility_at_each_depth() -> Result<()> {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../ibcmd-schema/data/form-oracle-slots-8.3.27.2214.json"
    ))?;
    let mut cases = 0;
    for (tag, entries) in data["controls"].as_object().unwrap() {
        if tag == "Form" {
            continue;
        }
        let source = form(tag, "Visible", "<Visible>false</Visible>");
        let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
        let parsed = parse_form_body_plain(&body)?;
        let child = only_child(&parsed.layout)?;
        let mut slot = entries["Visible"]["slot_access"][0][0].as_u64().unwrap() as usize;
        if tag == "Table" {
            slot += scan_braced_fields(child, 0)?.len() - 99;
        }
        assert_eq!(at(child, &[slot])?, "0", "{tag}");
        let mut changed = child.to_owned();
        replace_braced_field(&mut changed, slot, "1")?;
        let (before, rest) = source.split_once("<ChildItems>").unwrap();
        let (item, after) = rest.rsplit_once("</ChildItems>").unwrap();
        for parents in [
            &[][..],
            &["UsualGroup"][..],
            &["UsualGroup", "UsualGroup"][..],
            &["Table", "UsualGroup"][..],
        ] {
            let mut stored = child.to_owned();
            let mut requested = item.to_owned();
            for (index, parent) in parents.iter().enumerate() {
                (stored, requested) =
                    enclose(stored, requested, parent, &(100 + index).to_string())?;
            }
            let original = if parents.is_empty() {
                body.clone()
            } else {
                let mut layout = parsed.layout.clone();
                let fields = scan_braced_fields(&layout, 0)?;
                let span = form_layout_root_child_items_span(&layout, &fields)
                    .context("missing root child")?;
                layout.replace_range(fields[span.first_uuid_index + 1].clone(), &stored);
                layout.replace_range(
                    fields[span.first_uuid_index].clone(),
                    ibcmd_form_native::child_kind_uuid(22).unwrap(),
                );
                body.replacen(&parsed.layout, &layout, 1)
            };
            let xml = format!("{before}<ChildItems>{requested}</ChildItems>{after}");
            let patch = |xml: &str| {
                patch_plain(&original, xml).with_context(|| format!("{tag} in {parents:?}"))
            };
            assert_eq!(patch(&xml)?, original, "identity {tag} {parents:?}");
            let edit = xml.replacen("<Visible>false</Visible>", "<Visible>true</Visible>", 1);
            let expected = original.replacen(child, &changed, 1);
            assert_eq!(patch(&edit)?, expected, "edit {tag} {parents:?}");
            let unknown = xml.replacen(
                "<Visible>false</Visible>",
                "<UnknownMember>1</UnknownMember>",
                1,
            );
            assert!(patch(&unknown).is_err(), "unknown {tag} {parents:?}");
            cases += 1;
        }
    }
    assert_eq!(cases, 36 * 4);
    Ok(())
}

#[test]
fn form_width_changes_only_the_measured_root_member() -> Result<()> {
    let source = form("Form", "Width", "<Width>1</Width>");
    let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
    assert_eq!(patch_plain(&body, &source)?, body);
    let parsed = parse_form_body_plain(&body)?;
    let mut layout = parsed.layout.clone();
    replace_braced_field(&mut layout, 3, "2")?;
    let expected = body.replacen(&parsed.layout, &layout, 1);
    let edit = source.replace("<Width>1</Width>", "<Width>2</Width>");
    assert_eq!(patch_plain(&body, &edit)?, expected);
    Ok(())
}

#[test]
fn a_missing_full_table_column_requires_a_writer_even_without_scalar_properties() -> Result<()> {
    let source = form("Table", "Visible", "<Visible>false</Visible>");
    let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
    let xml = format!(
        r#"{FORM}<ChildItems><Table name="Probe" id="1"><ChildItems>
        <LabelField name="NewColumn" id="100"/></ChildItems></Table></ChildItems></Form>"#
    );
    assert!(patch_plain(&body, &xml).is_err());
    Ok(())
}
