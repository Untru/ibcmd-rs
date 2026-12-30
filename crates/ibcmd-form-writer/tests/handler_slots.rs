//! The `handler-slots` table: how the platform stores several handlers of one
//! command or one event, and how it writes them back.
//!
//! `fixtures/handler-slots/native.json` is measured on three builds
//! (`xmlVersion` 2.20, 2.21 and 2.22), for a form of an extension (its source
//! carries a `<BaseForm>`) and for an `ordinary` form, over nine cells: a
//! command, a form's own event and the two events of a field. Each cell holds
//! rows of `input` -- the `<Action>`/`<Event>` list in document order -- what
//! the body stores (`handler`, `code` and `later`, or `null` for an event that
//! fills neither slot) and `export`, what the platform writes back.
//!
//! Every row of every cell is walked three times: the writer's XML -> body
//! record, the reader's body -> XML elements, and the source's handler list
//! projected onto the list the platform writes back (the shape an extension's
//! readback is compared with). The rows are data; the only thing this test
//! knows about them is the shape of the fixture.

use std::collections::{BTreeMap, BTreeSet};

use ibcmd_form_body::form_body::{
    DetailedFormBodyExtraction, FormParseContext, extract_form_body_xml_from_body_detailed_timed,
};
use ibcmd_form_body::{
    FormAdoption, FormEventBinding, ParsedFormBodyBlob, adoption_without_base_form,
    parse_form_body_plain, parse_form_event_block,
};
use ibcmd_form_schema::FormCommandSchema;
use ibcmd_form_writer::compile_native_form_body_through;
use serde_json::Value;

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

fn table() -> Value {
    serde_json::from_str(FIXTURE).expect("the handler-slots fixture is JSON")
}

/// One cell of the table: the form kind it was measured on, the member kind,
/// the builds and the rows.
struct Cell<'a> {
    form: &'a str,
    holder: &'a str,
    versions: Vec<&'a str>,
    rows: &'a [Value],
}

impl Cell<'_> {
    fn extension(&self) -> bool {
        self.form == "extension"
    }

    /// The `<Event>` name the holder binds, `None` for a command.
    fn event_name(&self) -> Option<&'static str> {
        match self.holder {
            "command" => None,
            "form OnOpen" => Some(FORM_EVENT),
            "field OnChange" => Some("OnChange"),
            "field StartChoice" => Some("StartChoice"),
            other => panic!("the fixture has no holder {other:?}"),
        }
    }
}

fn cells(table: &Value) -> Vec<Cell<'_>> {
    table["tables"]
        .as_array()
        .expect("the fixture holds its tables in a list")
        .iter()
        .map(|cell| Cell {
            form: cell["form"].as_str().expect("a form kind"),
            holder: cell["holder"].as_str().expect("a member kind"),
            versions: cell["xmlVersions"]
                .as_array()
                .expect("the builds a cell was measured on")
                .iter()
                .map(|version| version.as_str().expect("a Designer XML version"))
                .collect(),
            rows: cell["rows"].as_array().expect("the rows of a cell"),
        })
        .collect()
}

/// One row's `input` as the XML elements it spells: an element without a
/// `callType` spells none, an element without a handler is empty.
fn elements(tag: &str, attributes: &str, input: &Value) -> String {
    let mut out = String::new();
    for element in input.as_array().expect("input is a list") {
        let pair = element.as_array().expect("an input element is a pair");
        let call_type = match &pair[0] {
            Value::Null => String::new(),
            Value::String(call_type) => format!(" callType=\"{call_type}\""),
            other => panic!("unexpected call type {other}"),
        };
        let handler = pair[1].as_str().expect("a handler name");
        if handler.is_empty() {
            out.push_str(&format!("<{tag}{attributes}{call_type}/>"));
        } else {
            out.push_str(&format!("<{tag}{attributes}{call_type}>{handler}</{tag}>"));
        }
    }
    out
}

/// The form one row was measured on: the holder's elements, in a form of the
/// cell's kind and the given dialect.
fn form_xml(version: &str, cell: &Cell<'_>, input: &Value) -> String {
    let events = match cell.event_name() {
        None => String::new(),
        Some(name) => {
            let elements = elements("Event", &format!(" name=\"{name}\""), input);
            match cell.holder {
                "form OnOpen" => format!("<Events>{elements}</Events>"),
                // A field names its own events; its record holds `OnChange`
                // and its payload the rest, so both slots of both are measured
                // here.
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
    // An extension's form is the one that carries a `<BaseForm>`; its dialect
    // is the form's own.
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
    use ibcmd_1c_text::brace_list::fields;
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
    let object_refs = BTreeMap::new();
    let field_types = Default::default();
    let fields = Default::default();
    let masters = Default::default();
    let context_index = FormParseContext::new(
        &names,
        &collisions,
        &dcs,
        &object_refs,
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
fn exported(xml: &str, element: &str, context: &str) -> Vec<(Option<String>, String)> {
    fn walk(node: &ibcmd_xml::XmlElement, element: &str, out: &mut Vec<(Option<String>, String)>) {
        for child in node.children() {
            let ibcmd_xml::XmlNode::Element(child) = child else {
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
                        ibcmd_xml::AttributeKind::Ordinary(key) if key.raw() == "callType" => {
                            Some(attribute.value().to_owned())
                        }
                        _ => None,
                    });
            let handler = child
                .children()
                .iter()
                .filter_map(|child| match child {
                    ibcmd_xml::XmlNode::Text(text) => Some(text.value()),
                    ibcmd_xml::XmlNode::CData(text) => Some(text.value()),
                    _ => None,
                })
                .collect::<String>();
            out.push((call_type, handler));
        }
    }
    let document = ibcmd_xml::XmlReader::from_slice(xml.as_bytes())
        .unwrap_or_else(|error| panic!("{context} exported XML does not parse: {error:#}"));
    let mut out = Vec::new();
    walk(document.root(), element, &mut out);
    out
}

/// A row's `export` as `(call type, handler)` pairs.
fn expected_export(row: &Value) -> Vec<(Option<String>, String)> {
    row["export"]
        .as_array()
        .expect("export is a list")
        .iter()
        .map(|element| {
            let pair = element.as_array().expect("an export element is a pair");
            let call_type = match &pair[0] {
                Value::Null => None,
                Value::String(call_type) => Some(call_type.clone()),
                other => panic!("unexpected exported call type {other}"),
            };
            (
                call_type,
                pair[1]
                    .as_str()
                    .expect("an exported handler name")
                    .to_owned(),
            )
        })
        .collect()
}

/// A stored handler name as the record quotes it.
fn quoted(handler: &str) -> String {
    format!("\"{}\"", handler.replace('"', "\"\""))
}

/// The adoption the reader needs to spell an extension's call types: its
/// event blocks store them, its commands are `Before`, and there is no
/// `<BaseForm>` to write.
fn extension_adoption(body: &ParsedFormBodyBlob, context: &str) -> FormAdoption {
    adoption_without_base_form(&body.layout)
        .unwrap_or_else(|error| panic!("{context} has no readable adoption: {error:#}"))
}

#[test]
fn every_command_row_is_stored_as_measured() {
    let table = table();
    let mut walked = 0_usize;
    for cell in cells(&table) {
        if cell.event_name().is_some() {
            continue;
        }
        for version in &cell.versions {
            for row in cell.rows {
                let context = format!(
                    "{} {}/{} command {}",
                    version, cell.form, cell.holder, row["input"]
                );
                let xml = form_xml(version, &cell, &row["input"]);
                let body = compile(&xml, &context);
                let record = command_record(&body);
                let (fields, _) = ibcmd_1c_text::brace_list::fields(record, 0)
                    .expect("the command record is a list");
                let stored = &row["stored"];
                assert!(
                    !stored.is_null(),
                    "{context}: a command record always exists"
                );
                assert_eq!(
                    fields[PRIMARY_ACTION_SLOT].trim(),
                    quoted(stored["handler"].as_str().expect("a stored handler")),
                    "{context}: the stored primary handler\n{record}"
                );
                assert_eq!(
                    fields[FormCommandSchema::PRIMARY_ACTION_CALL_TYPE_SLOT].trim(),
                    stored["code"].as_u64().expect("a primary code").to_string(),
                    "{context}: the stored primary call type code\n{record}"
                );
                let later = stored["later"].as_array().expect("later is a list");
                assert_eq!(
                    fields[FormCommandSchema::ACTION_BINDING_COUNT_SLOT].trim(),
                    (1 + later.len()).to_string(),
                    "{context}: the stored binding count\n{record}"
                );
                for (index, pair) in later.iter().enumerate() {
                    let pair = pair.as_array().expect("a later binding is a pair");
                    let at = FormCommandSchema::PRIMARY_ACTION_CALL_TYPE_SLOT + 1 + 2 * index;
                    assert_eq!(
                        fields[at].trim(),
                        quoted(pair[0].as_str().expect("a later handler")),
                        "{context}: the stored later handler\n{record}"
                    );
                    assert_eq!(
                        fields[at + 1].trim(),
                        pair[1].as_u64().expect("a later code").to_string(),
                        "{context}: the stored later code\n{record}"
                    );
                }
                walked += 1;
            }
        }
    }
    assert_eq!(
        walked,
        3 * 40 + 2 * 40 + 40,
        "the command rows of the table"
    );
}

#[test]
fn every_event_row_is_stored_as_measured() {
    let table = table();
    let mut walked = 0_usize;
    for cell in cells(&table) {
        let Some(name) = cell.event_name() else {
            continue;
        };
        for version in &cell.versions {
            for row in cell.rows {
                let context = format!(
                    "{} {}/{} event {}",
                    version, cell.form, cell.holder, row["input"]
                );
                let xml = form_xml(version, &cell, &row["input"]);
                let body = compile(&xml, &context);
                let member = event_member(&body, name);
                let blocks = body
                    .layout
                    .match_indices('{')
                    .filter(|(at, _)| {
                        ibcmd_1c_text::brace_list::fields(&body.layout, *at).is_some_and(
                            |(_, end)| parse_form_event_block(&body.layout[*at..end]).is_some(),
                        )
                    })
                    .count();
                assert_eq!(blocks, usize::from(!row["stored"].is_null()), "{context}");
                let bindings = parse_form_event_block(member);
                let fields = ibcmd_1c_text::brace_list::fields(member, 0).unwrap().0;
                let stored = &row["stored"];
                if stored.is_null() {
                    assert!(
                        fields == ["0", "1", "0"] && bindings.is_none(),
                        "{context}: an event that fills neither slot is not stored\n{}",
                        body.layout
                    );
                    walked += 1;
                    continue;
                }
                let bindings = bindings.expect("a stored event block");
                let owner = if name == FORM_EVENT {
                    "Form"
                } else {
                    "InputField"
                };
                let id =
                    ibcmd_format_schema::form_events::form_event_uuid(owner, "", name).unwrap();
                let handler = stored["handler"].as_str().expect("a stored handler");
                let code = u8::try_from(stored["code"].as_u64().expect("a primary code"))
                    .expect("a code in range");
                let later = stored["later"].as_array().expect("later is a list");
                let mut block = vec![
                    "1".to_owned(),
                    id.to_owned(),
                    quoted(handler),
                    "1".to_owned(),
                    "0".to_owned(),
                    id.to_owned(),
                    code.to_string(),
                    (1 + later.len()).to_string(),
                ];
                let mut expected = Vec::new();
                if !handler.is_empty() {
                    expected.push((handler.to_owned(), code));
                }
                for pair in later {
                    let pair = pair.as_array().expect("a later binding is a pair");
                    block.push(quoted(pair[0].as_str().unwrap()));
                    block.push(pair[1].to_string());
                    expected.push((
                        pair[0].as_str().expect("a later handler").to_owned(),
                        u8::try_from(pair[1].as_u64().expect("a later code"))
                            .expect("a code in range"),
                    ));
                }
                let actual = bindings
                    .iter()
                    .map(|binding: &FormEventBinding| (binding.handler.clone(), binding.code))
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected, "{context}: the stored event handlers");
                assert!(
                    bindings.iter().all(|binding| binding.event == id),
                    "{context}: every binding names {name}"
                );
                assert_eq!(fields, block, "{context}: complete stored event block");
                walked += 1;
            }
        }
    }
    assert_eq!(
        walked,
        3 * 40 + 3 * 20 + 3 * 20 + 3 * 40 + 3 * 20 + 3 * 20,
        "the event rows of the table"
    );
}

#[test]
fn shared_handler_keeps_each_fields_call_type() {
    let table = table();
    let cell = cells(&table)
        .into_iter()
        .find(|c| c.extension() && c.event_name() == Some("OnChange"))
        .unwrap();
    let source = form_xml("2.20", &cell, &serde_json::json!([["Before", "Shared"]]));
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
    let mut adoption = extension_adoption(&body, "two fields");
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
    let table = table();
    let mut walked = 0_usize;
    for cell in cells(&table) {
        let element = if cell.event_name().is_some() {
            "Event"
        } else {
            "Action"
        };
        for version in &cell.versions {
            // Obtain the writer's unrelated defaults once. Insert each
            // fixture answer at the owner's position in that empty document.
            let readback = |input: &Value, context: &str| {
                let body = compile(&form_xml(version, &cell, input), context);
                let adoption = cell.extension().then(|| extension_adoption(&body, context));
                export(&body, adoption.as_ref(), context)
            };
            let blank = readback(&serde_json::json!([]), "empty holder");
            assert!(!blank.contains("<Events"), "{blank}");
            for row in cell.rows {
                let context = format!(
                    "{} {}/{} export {}",
                    version, cell.form, cell.holder, row["input"]
                );
                let xml = readback(&row["input"], &context);
                let mut document = blank.clone();
                if !row["export"].as_array().unwrap().is_empty() {
                    if let Some(name) = cell.event_name() {
                        let events =
                            elements("Event", &format!(" name=\"{name}\""), &row["export"]);
                        let at = if name == FORM_EVENT {
                            let bar = document.find("<AutoCommandBar ").unwrap();
                            bar + document[bar..].find("/>").unwrap() + 2
                        } else {
                            document.find("</InputField>").unwrap()
                        };
                        document.insert_str(at, &format!("<Events>{events}</Events>"));
                    } else {
                        let actions = elements("Action", "", &row["export"]);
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
                    ibcmd_xml::equal_ignoring_source_formatting(
                        document.as_bytes(),
                        xml.as_bytes()
                    ),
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
                    exported(&xml, element, &context),
                    expected_export(row),
                    "{context}: the exported elements\n{xml}"
                );
                walked += 1;
            }
        }
    }
    assert_eq!(walked, 720, "the rows of the table, on every build");
}

#[test]
fn every_source_handler_list_is_projected_onto_the_exported_one() {
    let table = table();
    let mut walked = 0_usize;
    let mut projected_rows = 0_usize;
    for cell in cells(&table) {
        let element = if cell.event_name().is_some() {
            "Event"
        } else {
            "Action"
        };
        for version in &cell.versions {
            for row in cell.rows {
                let context = format!(
                    "{} {}/{} projection {}",
                    version, cell.form, cell.holder, row["input"]
                );
                let source = form_xml(version, &cell, &row["input"]);
                let expected = expected_export(row);
                let projected = ibcmd_form_writer::project_form_handler_slots(source.as_bytes());
                projected_rows += usize::from(projected.is_some());
                let projected = projected.as_deref().unwrap_or(source.as_bytes());
                let projected = std::str::from_utf8(projected).unwrap();
                assert_eq!(
                    exported(projected, element, &context),
                    expected,
                    "{context}: {projected}"
                );
                let document =
                    form_xml(version, &cell, &row["export"]).replace("<Events></Events>", "");
                assert!(
                    ibcmd_xml::equal_ignoring_source_formatting(
                        projected.as_bytes(),
                        document.as_bytes()
                    ),
                    "{context}: complete expected export {document}\n{projected}"
                );
                walked += 1;
            }
        }
    }
    assert_eq!(walked, 720, "the rows of the table, on every build");
    assert!(
        projected_rows > 0,
        "the table has sources whose list is not the exported one"
    );
}

/// The projection accepts one shape only: the list the platform writes back.
/// A real change -- another handler, another slot, a lost or an added one, or
/// a property beside the list -- keeps the documents different, which is what
/// the extension's readback gate compares.
#[test]
fn the_projection_accepts_only_the_exported_shape_of_a_handler_list() {
    let table = table();
    let cell = cells(&table)
        .into_iter()
        .find(|cell| {
            cell.extension() && cell.event_name().is_none() && cell.versions.contains(&"2.20")
        })
        .expect("the extension's command cell");
    // The platform writes the primary slot first, so a source that spells its
    // `After` element first is not the exported one.
    let input = serde_json::json!([["After", "First"], ["Before", "Second"]]);
    let row = cell
        .rows
        .iter()
        .find(|row| row["input"] == input)
        .expect("the row whose slots the platform reorders");
    let source = form_xml("2.20", &cell, &input);
    let accepted = ibcmd_form_writer::project_form_handler_slots(source.as_bytes())
        .expect("the source's list is not the exported one");
    let accepted = String::from_utf8(accepted).expect("the projection is UTF-8");
    assert_eq!(
        exported(&accepted, "Action", "the projected source"),
        expected_export(row)
    );
    let after = "<Action callType=\"After\">First</Action>";
    let tampered = [
        ("another handler", accepted.replace(">Second<", ">Other<")),
        (
            "another slot",
            accepted.replace("callType=\"After\"", "callType=\"Override\""),
        ),
        ("a lost After", accepted.replace(after, "")),
        (
            "an added handler",
            accepted.replace(
                after,
                &format!("{after}<Action callType=\"Before\">Extra</Action>"),
            ),
        ),
        (
            "a changed property",
            accepted.replace("name=\"Run\"", "name=\"Other\""),
        ),
    ];
    for (what, changed) in tampered {
        assert_ne!(changed, accepted, "{what}: the change did not apply");
        assert!(
            !ibcmd_xml::equal_ignoring_source_formatting(accepted.as_bytes(), changed.as_bytes()),
            "{what}: the projected source accepts it\n{changed}"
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
