//! All 720 native answers: stored slots, exported document and source projection.

use std::collections::{BTreeMap, BTreeSet};

use ibcmd_1c_text::brace_list::fields;
use ibcmd_form_body::form_body::{
    DetailedFormBodyExtraction, FormParseContext, extract_form_body_xml_from_body_detailed_timed,
};
use ibcmd_form_body::{
    FormAdoption, FormEventBinding, ParsedFormBodyBlob, adoption_without_base_form,
    parse_form_body_plain, parse_form_event_block,
};
use ibcmd_form_schema::FormCommandSchema;
use ibcmd_form_writer::compile_native_form_body_through;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use serde::Deserialize;

const FIXTURE: &str = include_str!("fixtures/handler-slots/native.json");

/// The command every `command` row binds.
const COMMAND: &str = "Run";
/// The form event every `form OnOpen` row binds.
const FORM_EVENT: &str = "OnOpen";
/// The field every `field` row binds its event on, and its attribute.
const FIELD: &str = "ProbeField";
const FIELD_ATTRIBUTE: &str = "ProbeText";

/// The record's own action slot, member 8 (`FormCommandSchema`).
const PRIMARY_ACTION_SLOT: usize = 8;

type Binding = (Option<String>, String);

#[derive(Deserialize)]
struct Stored {
    handler: String,
    code: u8,
    later: Vec<(String, u8)>,
}

#[derive(Deserialize)]
struct Row {
    input: Vec<Binding>,
    stored: Option<Stored>,
    export: Vec<Binding>,
}

#[derive(Deserialize)]
struct Cell {
    form: String,
    holder: String,
    #[serde(rename = "xmlVersions")]
    versions: Vec<String>,
    rows: Vec<Row>,
}

impl Cell {
    fn extension(&self) -> bool {
        self.form == "extension"
    }

    fn event_name(&self) -> Option<&str> {
        match self.holder.as_str() {
            "command" => None,
            "form OnOpen" => Some(FORM_EVENT),
            "field OnChange" => Some("OnChange"),
            "field StartChoice" => Some("StartChoice"),
            other => panic!("unknown holder {other}"),
        }
    }

    fn tag(&self) -> &'static str {
        if self.event_name().is_some() {
            "Event"
        } else {
            "Action"
        }
    }
}

fn cells() -> impl Iterator<Item = Cell> {
    #[derive(Deserialize)]
    struct Fixture {
        tables: Vec<Cell>,
    }
    serde_json::from_str::<Fixture>(FIXTURE)
        .unwrap()
        .tables
        .into_iter()
}

fn elements(tag: &str, attributes: &str, input: &[Binding]) -> String {
    let mut out = String::new();
    for (mode, handler) in input {
        let attr = mode
            .as_ref()
            .map(|m| format!(r#" callType="{m}""#))
            .unwrap_or_default();
        out.push_str(&format!("<{tag}{attributes}{attr}"));
        if handler.is_empty() {
            out.push_str("/>");
        } else {
            out.push_str(&format!(">{handler}</{tag}>"));
        }
    }
    out
}

/// The form one row was measured on: the holder's elements, in a form of the
/// cell's kind and the given dialect.
fn form_xml(version: &str, cell: &Cell, input: &[Binding]) -> String {
    let events = match cell.event_name() {
        None => String::new(),
        Some(name) => {
            let elements = elements("Event", &format!(" name=\"{name}\""), input);
            match cell.holder.as_str() {
                "form OnOpen" => format!("<Events>{elements}</Events>"),
                _ => format!(
                    "<ChildItems><InputField name=\"{FIELD}\" id=\"1\">\
                     <DataPath>{FIELD_ATTRIBUTE}</DataPath>\
                     <ContextMenu name=\"{FIELD}ContextMenu\" id=\"2\"/>\
                     <ExtendedTooltip name=\"{FIELD}ExtendedTooltip\" id=\"3\"/>\
                     <Events>{elements}</Events>\
                     </InputField></ChildItems>\
                     <Attributes><Attribute name=\"{FIELD_ATTRIBUTE}\" id=\"1\">\
                     <Type><v8:Type>xs:string</v8:Type></Type></Attribute></Attributes>"
                ),
            }
        }
    };
    let commands = match cell.event_name() {
        None => format!(
            "<Commands><Command name=\"{COMMAND}\" id=\"1000001\">{}</Command></Commands>",
            elements("Action", "", input)
        ),
        Some(_) => String::new(),
    };
    let base = if cell.extension() {
        format!(
            "<BaseForm version=\"{version}\"><AutoCommandBar name=\"FormCommandBar\" id=\"-1\"/><Attributes/></BaseForm>"
        )
    } else {
        String::new()
    };
    format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="{version}"><AutoCommandBar name="FormCommandBar" id="-1"/>{events}{commands}{base}</Form>"#
    )
}

fn compile(xml: &str, context: &str) -> ParsedFormBodyBlob {
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)
        .unwrap_or_else(|error| panic!("{context} cannot be compiled: {error:#}\n{xml}"));
    parse_form_body_plain(&body)
        .unwrap_or_else(|error| panic!("{context} does not parse: {error:#}"))
}

/// The only command record of a compiled form body: the reader skips the two
/// fields its commands section keeps ahead of the records.
fn command_record(body: &ParsedFormBodyBlob) -> &str {
    let section = &body.trailing[2];
    let (fields, _) =
        ibcmd_1c_text::brace_list::fields(section, 0).expect("the commands section is a list");
    let records = &fields[2..];
    assert_eq!(records.len(), 1, "the form declares one command: {section}");
    records[0]
}

/// The fixture has a root command bar and at most one field. Check the
/// actual event slot, including the split between field and input payload.
fn event_member<'a>(body: &'a ParsedFormBodyBlob, name: &str) -> &'a str {
    use ibcmd_form_schema::FormRootPropertyBagSchema as Bag;
    let (root, _) = fields(&body.layout, 0).unwrap();
    let events = Bag::FIRST_ENTRY_SLOT + 2 * root[Bag::COUNT_SLOT].parse::<usize>().unwrap();
    if name == FORM_EVENT {
        return root[events];
    }
    assert_eq!(root[events + 4], "1");
    let (field, _) = fields(root[events + 6], 0).unwrap();
    assert_eq!(field[6], quoted(FIELD));
    let (payload, _) = fields(field[39], 0).unwrap();
    let (member, unused) = match name {
        "OnChange" => (field[40], payload[36]),
        "StartChoice" => (payload[36], field[40]),
        other => panic!("unexpected field event {other}"),
    };
    for empty in [root[events], unused] {
        assert_eq!(fields(empty, 0).unwrap().0, ["0", "1", "0"]);
    }
    member
}

fn export(body: &ParsedFormBodyBlob, adoption: Option<&FormAdoption>, context: &str) -> String {
    use ibcmd_form_body::layout_8_5_1::{down_convert_form_body_8_5_1, is_form_body_8_5_1};
    let converted;
    let body = if is_form_body_8_5_1(body) {
        (converted, _) = down_convert_form_body_8_5_1(body).unwrap();
        &converted
    } else {
        body
    };
    let names = BTreeMap::new();
    let collisions = BTreeSet::new();
    let dcs = Default::default();
    let field_types = Default::default();
    let fields = Default::default();
    let masters = Default::default();
    let context_index = FormParseContext::new(
        &names,
        &collisions,
        &dcs,
        &names,
        &field_types,
        &fields,
        &masters,
        None,
        None,
    );
    let Some(DetailedFormBodyExtraction::Emitted { xml, .. }) =
        extract_form_body_xml_from_body_detailed_timed(body, &context_index, adoption, None)
    else {
        panic!("{context} cannot be read back");
    };
    xml
}

/// Every `<element>` of the exported XML, in document order, with the
/// `callType` it spells (if any) and its handler.
fn exported(xml: &str, element: &str, context: &str) -> Vec<Binding> {
    fn walk(node: &XmlElement, element: &str, out: &mut Vec<Binding>) {
        for child in node.children() {
            let XmlNode::Element(child) = child else {
                continue;
            };
            if child.name().local() != element {
                walk(child, element, out);
                continue;
            }
            let call_type =
                child
                    .attributes()
                    .iter()
                    .find_map(|attribute| match attribute.kind() {
                        AttributeKind::Ordinary(key) if key.raw() == "callType" => {
                            Some(attribute.value().to_owned())
                        }
                        _ => None,
                    });
            let handler = child
                .children()
                .iter()
                .filter_map(|child| match child {
                    XmlNode::Text(text) => Some(text.value()),
                    XmlNode::CData(text) => Some(text.value()),
                    _ => None,
                })
                .collect::<String>();
            out.push((call_type, handler));
        }
    }
    let document = XmlReader::from_slice(xml.as_bytes())
        .unwrap_or_else(|error| panic!("{context} exported XML does not parse: {error:#}"));
    let mut out = Vec::new();
    walk(document.root(), element, &mut out);
    out
}

/// A stored handler name as the record quotes it.
fn quoted(handler: &str) -> String {
    format!("\"{}\"", handler.replace('"', "\"\""))
}

fn each_row(mut check: impl FnMut(&Cell, &str, &Row, &str)) {
    let mut walked = 0;
    for cell in cells() {
        for version in &cell.versions {
            for row in &cell.rows {
                let context = format!("{version} {}/{} {:?}", cell.form, cell.holder, row.input);
                check(&cell, version, row, &context);
                walked += 1;
            }
        }
    }
    assert_eq!(walked, 720);
}

#[test]
fn every_command_row_is_stored_as_measured() {
    let mut walked = 0;
    each_row(|cell, version, row, context| {
        if cell.event_name().is_some() {
            return;
        }
        let body = compile(&form_xml(version, cell, &row.input), context);
        let (members, _) = fields(command_record(&body), 0).unwrap();
        let stored = row.stored.as_ref().expect("a command record always exists");
        let code = FormCommandSchema::PRIMARY_ACTION_CALL_TYPE_SLOT;
        let count = FormCommandSchema::ACTION_BINDING_COUNT_SLOT;
        assert_eq!(
            members[PRIMARY_ACTION_SLOT].trim(),
            quoted(&stored.handler),
            "{context}"
        );
        assert_eq!(members[code].trim(), stored.code.to_string(), "{context}");
        assert_eq!(
            members[count].trim(),
            (1 + stored.later.len()).to_string(),
            "{context}"
        );
        for (index, (handler, mode)) in stored.later.iter().enumerate() {
            let at = code + 1 + 2 * index;
            assert_eq!(members[at].trim(), quoted(handler), "{context}");
            assert_eq!(members[at + 1].trim(), mode.to_string(), "{context}");
        }
        walked += 1;
    });
    assert_eq!(walked, 240);
}

#[test]
fn every_event_row_is_stored_as_measured() {
    let mut walked = 0;
    each_row(|cell, version, row, context| {
        let Some(name) = cell.event_name() else {
            return;
        };
        walked += 1;
        let body = compile(&form_xml(version, cell, &row.input), context);
        let member = event_member(&body, name);
        let blocks = body
            .layout
            .match_indices('{')
            .filter_map(|(at, _)| {
                let (_, end) = fields(&body.layout, at)?;
                parse_form_event_block(&body.layout[at..end])
            })
            .count();
        assert_eq!(blocks, usize::from(row.stored.is_some()), "{context}");
        let bindings = parse_form_event_block(member);
        let members = fields(member, 0).unwrap().0;
        let Some(stored) = &row.stored else {
            assert_eq!(members, ["0", "1", "0"], "{context}");
            assert!(bindings.is_none(), "{context}");
            return;
        };
        let owner = if name == FORM_EVENT {
            "Form"
        } else {
            "InputField"
        };
        let id = ibcmd_format_schema::form_events::form_event_uuid(owner, "", name).unwrap();
        let mut block = vec![
            "1".into(),
            id.into(),
            quoted(&stored.handler),
            "1".into(),
            "0".into(),
            id.into(),
            stored.code.to_string(),
            (1 + stored.later.len()).to_string(),
        ];
        for (handler, code) in &stored.later {
            block.extend([quoted(handler), code.to_string()]);
        }
        assert_eq!(members, block, "{context}: complete stored event block");
        let primary = (!stored.handler.is_empty()).then_some((stored.handler.clone(), stored.code));
        let expected = primary
            .into_iter()
            .chain(stored.later.iter().cloned())
            .map(|(handler, code)| FormEventBinding {
                event: id.to_owned(),
                handler,
                code,
            })
            .collect::<Vec<_>>();
        assert_eq!(bindings.unwrap(), expected, "{context}");
    });
    assert_eq!(walked, 480);
}

#[test]
fn shared_handler_keeps_each_fields_call_type() {
    let cell = cells()
        .find(|c| c.extension() && c.event_name() == Some("OnChange"))
        .unwrap();
    let source = form_xml("2.20", &cell, &[(Some("Before".into()), "Shared".into())]);
    let field =
        &source[source.find("<InputField ").unwrap()..source.find("</ChildItems>").unwrap()];
    let second = field
        .replace(FIELD, "SecondField")
        .replace("Before", "After")
        .replace(r#"id="1""#, r#"id="4""#)
        .replace(r#"id="2""#, r#"id="5""#)
        .replace(r#"id="3""#, r#"id="6""#);
    let source = source.replace(field, &format!("{field}{second}"));
    let body = compile(&source, "two fields");
    let mut adoption = adoption_without_base_form(&body.layout).unwrap();
    adoption.base_form = Some(ibcmd_form_body::FormBaseForm {
        version: "2.20",
        children: String::new(),
    });
    let xml = export(&body, Some(&adoption), "two fields");
    for (field, mode) in [(FIELD, "Before"), ("SecondField", "After")] {
        let start = xml.find(&format!(r#"<InputField name="{field}""#)).unwrap();
        let owner = xml[start..].split("</InputField>").next().unwrap();
        assert!(
            owner.contains(&format!(
                r#"<Event name="OnChange" callType="{mode}">Shared</Event>"#
            )),
            "{owner}"
        );
    }
}

#[test]
fn every_row_is_exported_as_measured() {
    let mut blanks = BTreeMap::new();
    each_row(|cell, version, row, context| {
        let readback = |input: &[Binding]| {
            let body = compile(&form_xml(version, cell, input), context);
            let adoption = cell
                .extension()
                .then(|| adoption_without_base_form(&body.layout).unwrap());
            export(&body, adoption.as_ref(), context)
        };
        let key = (cell.form.clone(), cell.holder.clone(), version.to_owned());
        let mut document = blanks.entry(key).or_insert_with(|| readback(&[])).clone();
        assert!(!document.contains("<Events"), "{document}");
        let xml = readback(&row.input);
        if !row.export.is_empty() {
            if let Some(name) = cell.event_name() {
                let events = elements("Event", &format!(" name=\"{name}\""), &row.export);
                let at = if name == FORM_EVENT {
                    let bar = document.find("<AutoCommandBar ").unwrap();
                    bar + document[bar..].find("/>").unwrap() + 2
                } else {
                    document.find("</InputField>").unwrap()
                };
                document.insert_str(at, &format!("<Events>{events}</Events>"));
            } else {
                let actions = elements("Action", "", &row.export);
                let start = document.find("<Command ").unwrap();
                let end = start + document[start..].find('>').unwrap();
                if document[..end].ends_with('/') {
                    document.replace_range(end - 1..=end, &format!(">{actions}</Command>"));
                } else {
                    document.insert_str(document.find("</Command>").unwrap(), &actions);
                }
            }
        }
        assert!(
            ibcmd_xml::equal_ignoring_source_formatting(document.as_bytes(), xml.as_bytes()),
            "{context}: expected {document}\n{xml}"
        );
        if cell.event_name().is_none() {
            assert_eq!(
                xml.matches(&format!(r#"<Command name="{COMMAND}" "#))
                    .count(),
                1,
                "{context}: {xml}"
            );
        }
        assert_eq!(
            exported(&xml, cell.tag(), context),
            row.export,
            "{context}: the exported elements\n{xml}"
        );
    });
}

#[test]
fn every_source_handler_list_is_projected_onto_the_exported_one() {
    let mut projected_rows = 0;
    each_row(|cell, version, row, context| {
        let source = form_xml(version, cell, &row.input);
        let projected = ibcmd_form_writer::project_form_handler_slots(source.as_bytes());
        projected_rows += usize::from(projected.is_some());
        let projected = projected.as_deref().unwrap_or(source.as_bytes());
        assert_eq!(
            exported(std::str::from_utf8(projected).unwrap(), cell.tag(), context),
            row.export,
            "{context}"
        );
        let document = form_xml(version, cell, &row.export).replace("<Events></Events>", "");
        assert!(
            ibcmd_xml::equal_ignoring_source_formatting(projected, document.as_bytes()),
            "{context}: expected {document}, got {}",
            String::from_utf8_lossy(projected)
        );
    });
    assert!(projected_rows > 0);
}

#[test]
fn the_projection_accepts_only_the_exported_shape_of_a_handler_list() {
    let cell = cells()
        .find(|cell| {
            cell.extension()
                && cell.event_name().is_none()
                && cell.versions.iter().any(|version| version == "2.20")
        })
        .expect("the extension's command cell");
    let input: [Binding; 2] = [
        (Some("After".into()), "First".into()),
        (Some("Before".into()), "Second".into()),
    ];
    let row = cell
        .rows
        .iter()
        .find(|row| row.input == input)
        .expect("the row whose slots the platform reorders");
    let source = form_xml("2.20", &cell, &input);
    let accepted = ibcmd_form_writer::project_form_handler_slots(source.as_bytes())
        .expect("the source's list is not the exported one");
    let accepted = String::from_utf8(accepted).expect("the projection is UTF-8");
    assert_eq!(
        exported(&accepted, "Action", "the projected source"),
        row.export
    );
    let after = "<Action callType=\"After\">First</Action>";
    let extra = format!(r#"{after}<Action callType="Before">Extra</Action>"#);
    for (from, to) in [
        (">Second<", ">Other<"),
        (r#"callType="After""#, r#"callType="Override""#),
        (after, ""),
        (after, extra.as_str()),
        (r#"name="Run""#, r#"name="Other""#),
    ] {
        let changed = accepted.replace(from, to);
        assert_ne!(changed, accepted);
        assert!(
            !ibcmd_xml::equal_ignoring_source_formatting(accepted.as_bytes(), changed.as_bytes()),
            "{changed}"
        );
    }
}

#[test]
fn projection_keeps_unknown_nodes_and_groups_events_at_first_appearance() {
    let form = |body: &str| {
        format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
    };
    let project = |body: &str| {
        let source = form(body);
        let projected = ibcmd_form_writer::project_form_handler_slots(source.as_bytes()).unwrap();
        String::from_utf8(projected).unwrap()
    };
    let source = r#"<Events><Event name="OnOpen" callType="After">A</Event><Other/><Event name="BeforeClose" callType="Before">B</Event><Event name="OnOpen" callType="Override">C</Event></Events>"#;
    let output = project(source);
    assert!(output.contains(r#"<Event name="OnOpen">C</Event><Event name="OnOpen">A</Event><Other/><Event name="BeforeClose">B</Event>"#), "{output}");
    let output = project("<Commands><Command>\n <Action/>\n</Command></Commands>");
    assert!(ibcmd_xml::equal_ignoring_source_formatting(
        output.as_bytes(),
        form("<Commands><Command/></Commands>").as_bytes()
    ));
    for unknown in [
        r#"<Events custom="1"><Event name="OnOpen"/></Events>"#,
        r#"<Events><Event name="OnOpen"/><Unknown/></Events>"#,
    ] {
        let output = project(unknown);
        assert!(output.contains(if unknown.contains("custom") {
            "custom="
        } else {
            "<Unknown"
        }));
    }
}
