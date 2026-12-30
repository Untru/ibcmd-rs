//! The `handler-slots` table: how the platform stores several handlers of one
//! command or one event, and how it writes them back.
//!
//! `fixtures/handler-slots/native.json` is measured on three builds
//! (`xmlVersion` 2.20, 2.21 and 2.22), for a form of an extension (its source
//! carries a `<BaseForm>`) and for an `ordinary` form, over 25 element lists
//! each: `input` is the `<Action>`/`<Event>` list in document order, then what
//! the body stores (`handler`, `code`, `count`, `after`, and `stored` for an
//! event), and `export` is what the platform writes back.
//!
//! Every row is walked twice: the writer's XML -> body record, and the
//! reader's body -> XML elements. The rows are data; the only thing this test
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

/// The command and the event every row binds.
const COMMAND: &str = "Run";
/// The command record's own action slot, member 8 (`FormCommandSchema`).
const PRIMARY_ACTION_SLOT: usize = 8;
const EVENT: &str = "OnOpen";

fn table() -> Value {
    serde_json::from_str(FIXTURE).expect("the handler-slots fixture is JSON")
}

/// The rows of one cell of the table: a build's form kind and member kind.
fn cell_rows<'a>(table: &'a Value, form: &str, member: &str) -> &'a [Value] {
    table[form][member]
        .as_array()
        .unwrap_or_else(|| panic!("{form}/{member} rows are missing"))
        .as_slice()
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

fn form_xml(version: &str, extension: bool, commands: &str, events: &str) -> String {
    let events = if events.is_empty() {
        String::new()
    } else {
        format!("<Events>{events}</Events>")
    };
    let commands = if commands.is_empty() {
        String::new()
    } else {
        format!(
            "<Commands><Command name=\"{COMMAND}\" id=\"1000001\">{commands}</Command></Commands>"
        )
    };
    // An extension's form is the one that carries a `<BaseForm>`; its dialect
    // is the form's own.
    let base = if extension {
        format!(
            "<BaseForm version=\"{version}\"><AutoCommandBar name=\"FormCommandBar\" id=\"-1\"/><Attributes/></BaseForm>"
        )
    } else {
        String::new()
    };
    format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}"><AutoCommandBar name="FormCommandBar" id="-1"/>{events}<Attributes/>{commands}{base}</Form>"#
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

/// The event block of the form's own layout, if it stores one: any member of
/// it, at any depth, that reads as a stored event.
fn event_member(body: &ParsedFormBodyBlob) -> Option<&str> {
    for (start, _) in body.layout.match_indices('{') {
        let Some((_, end)) = ibcmd_1c_text::brace_list::fields(&body.layout, start) else {
            continue;
        };
        let block = &body.layout[start..end];
        if parse_form_event_block(block).is_some() {
            return Some(block);
        }
    }
    None
}

fn export(body: &ParsedFormBodyBlob, adoption: Option<&FormAdoption>, context: &str) -> String {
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

/// The adoption the reader needs to spell an extension's call types: its
/// event blocks store them, its commands are `Before`, and there is no
/// `<BaseForm>` to write.
fn extension_adoption(body: &ParsedFormBodyBlob, context: &str) -> FormAdoption {
    adoption_without_base_form(&body.layout)
        .unwrap_or_else(|error| panic!("{context} has no readable adoption: {error:#}"))
}

#[test]
fn every_command_row_is_stored_and_exported_as_measured() {
    let table = table();
    for (build, forms) in table["builds"].as_object().expect("builds are an object") {
        let version = forms["xmlVersion"].as_str().expect("a build's XML version");
        for form in ["extension", "ordinary"] {
            let extension = form == "extension";
            let rows = cell_rows(forms, form, "command");
            assert_eq!(rows.len(), 25, "{build} {form} command rows");
            for row in rows {
                let context = format!("{build} {form} command {}", row["input"]);
                let xml = form_xml(
                    version,
                    extension,
                    &elements("Action", "", &row["input"]),
                    "",
                );
                let body = compile(&xml, &context);

                let record = command_record(&body);
                let (fields, _) = ibcmd_1c_text::brace_list::fields(record, 0)
                    .expect("the command record is a list");
                assert_eq!(
                    fields[PRIMARY_ACTION_SLOT].trim(),
                    format!("\"{}\"", row["handler"].as_str().expect("a stored handler")),
                    "{context}: the stored primary handler"
                );
                assert_eq!(
                    fields[FormCommandSchema::ACTION_BINDING_COUNT_SLOT].trim(),
                    row["count"].as_u64().expect("a binding count").to_string(),
                    "{context}: the stored binding count"
                );
                assert_eq!(
                    fields[FormCommandSchema::PRIMARY_ACTION_CALL_TYPE_SLOT].trim(),
                    row["code"].as_u64().expect("a primary code").to_string(),
                    "{context}: the stored primary call type code"
                );
                for (index, handler) in row["after"]
                    .as_array()
                    .expect("after is a list")
                    .iter()
                    .enumerate()
                {
                    let at = FormCommandSchema::PRIMARY_ACTION_CALL_TYPE_SLOT + 1 + 2 * index;
                    assert_eq!(
                        fields[at].trim(),
                        format!("\"{}\"", handler.as_str().expect("an After handler")),
                        "{context}: the stored After handler"
                    );
                    assert_eq!(fields[at + 1].trim(), "1", "{context}: its code");
                }

                let adoption = extension.then(|| extension_adoption(&body, &context));
                let xml = export(&body, adoption.as_ref(), &context);
                assert_eq!(
                    exported(&xml, "Action", &context),
                    expected_export(row),
                    "{context}: the exported actions\n{xml}"
                );
            }
        }
    }
}

#[test]
fn every_event_row_is_stored_and_exported_as_measured() {
    let table = table();
    for (build, forms) in table["builds"].as_object().expect("builds are an object") {
        let version = forms["xmlVersion"].as_str().expect("a build's XML version");
        for form in ["extension", "ordinary"] {
            let extension = form == "extension";
            let rows = cell_rows(forms, form, "event");
            assert_eq!(rows.len(), 25, "{build} {form} event rows");
            for row in rows {
                let context = format!("{build} {form} event {}", row["input"]);
                let xml = form_xml(
                    version,
                    extension,
                    "",
                    &elements("Event", &format!(" name=\"{EVENT}\""), &row["input"]),
                );
                let body = compile(&xml, &context);

                let stored = row["stored"]
                    .as_bool()
                    .expect("whether the event is stored");
                let member = event_member(&body);
                let bindings = member.map_or_else(Vec::new, |member| {
                    parse_form_event_block(member).expect("a parsed event block")
                });
                if !stored {
                    assert!(
                        member.is_none() && bindings.is_empty(),
                        "{context}: an event that fills neither slot is not stored\n{}",
                        body.layout
                    );
                } else {
                    let handler = row["handler"].as_str().expect("a stored handler");
                    let code = u8::try_from(row["code"].as_u64().expect("a primary code"))
                        .expect("a code in range");
                    let mut expected = Vec::new();
                    if !handler.is_empty() {
                        expected.push((handler.to_owned(), code));
                    }
                    for handler in row["after"].as_array().expect("after is a list") {
                        expected
                            .push((handler.as_str().expect("an After handler").to_owned(), 1u8));
                    }
                    let actual = bindings
                        .iter()
                        .map(|binding: &FormEventBinding| (binding.handler.clone(), binding.code))
                        .collect::<Vec<_>>();
                    assert_eq!(actual, expected, "{context}: the stored event handlers");
                    assert!(
                        bindings.iter().all(|binding| binding.event == EVENT),
                        "{context}: every binding names {EVENT}"
                    );
                    assert!(
                        member.expect("a stored event block").contains(&format!(
                            "{EVENT},{code},{}",
                            row["count"].as_u64().expect("a binding count")
                        )),
                        "{context}: the stored primary code and binding count"
                    );
                }

                let adoption = extension.then(|| extension_adoption(&body, &context));
                let xml = export(&body, adoption.as_ref(), &context);
                assert_eq!(
                    exported(&xml, "Event", &context),
                    expected_export(row),
                    "{context}: the exported events\n{xml}"
                );
            }
        }
    }
}
