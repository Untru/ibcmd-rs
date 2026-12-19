//! Export for the remaining journal, sequence and numerator layouts,
//! plus register projection checks shared with the staged importer.

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow, bail};

use super::{
    DATA_LOCK_CONTROL_MODE, INDEXING, INFORMATION_REGISTER_PERIODICITY, IR_ATTRIBUTES,
    IR_DIMENSIONS, IR_RESOURCES, JOURNAL_COLUMNS, JOURNAL_COMMANDS, JOURNAL_FORMS,
    MOVE_BOUNDARY_ON_POSTING, NUMBER_ALLOWED_LENGTH, NUMBER_PERIODICITY, NUMBER_TYPE,
    SEQUENCE_DIMENSIONS, TEMPLATES, WRITE_MODE,
};
use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{
    Header, Owner, attribute_header, bool_text, code_text, header, header_elements,
    localized_element, reference_name, standard_attribute_codes, standard_attribute_elements,
    type_element,
};
use crate::metadata_model::export::{
    Build, ExportContext, GeneratedTypeName, ObjectNames, atom, el, item, leaf, list, number, short,
};
use crate::metadata_model::xml::Element;
use ibcmd_schema::information_register_policy as ir_policy;

// ---------------------------------------------------------------------------
// Row access.

/// A descriptor row: `{1,<owner record>,<n>,<collection>...}`.
struct Row<'a> {
    owner: &'a [Brace],
    collections: HashMap<&'a str, &'a [Brace]>,
}

impl<'a> Row<'a> {
    fn new(row: &'a Brace) -> Result<Self> {
        let root = list(row)?;
        if atom(item(root, 0)?)? != "1" {
            bail!("not a descriptor row: {}", short(row));
        }
        let owner = list(item(root, 1)?)?;
        let mut collections = HashMap::new();
        if let Some(count) = root.get(2) {
            let count = number(count)? as usize;
            for collection in root.iter().skip(3).take(count) {
                let fields = list(collection)?;
                collections.insert(atom(item(fields, 0)?)?, fields);
            }
        }
        Ok(Self { owner, collections })
    }

    fn slot(&self, index: usize) -> Result<&'a Brace> {
        item(self.owner, index)
    }

    /// The items of a collection, in stored order.
    fn items(&self, class: &str) -> Result<&'a [Brace]> {
        let fields = self
            .collections
            .get(class)
            .ok_or_else(|| anyhow!("row has no collection {class}"))?;
        let count = number(item(fields, 1)?)? as usize;
        fields
            .get(2..2 + count)
            .ok_or_else(|| anyhow!("collection {class} is shorter than {count}"))
    }

    /// The record of a collection item `{<record>,0}`.
    fn records(&self, class: &str) -> Result<Vec<&'a [Brace]>> {
        self.items(class)?
            .iter()
            .map(|stored| list(item(list(stored)?, 0)?))
            .collect()
    }
}

/// The owner record's md header, wrapped `{0,<md base>}`.
fn wrapped_header(node: &Brace) -> Result<Header> {
    header(item(list(node)?, 1)?)
}

// ---------------------------------------------------------------------------
// Shared element builders.

fn flag(qname: &str, node: &Brace) -> Result<Element> {
    Ok(leaf(qname, bool_text(node)?))
}

fn code(qname: &str, node: &Brace, table: &[(&'static str, i64)]) -> Result<Element> {
    Ok(leaf(qname, code_text(node, table)?))
}

fn reference(qname: &str, node: &Brace, context: &ExportContext) -> Result<Element> {
    Ok(leaf(qname, reference_name(atom(node)?, &context.names)?))
}

/// `{0,<n>,{"#",157fa490-...,{1,<uuid>}}...}` -> `<qname><xr:Item ..>` in
/// stored order.
fn references(qname: &str, node: &Brace, context: &ExportContext) -> Result<Element> {
    let fields = list(node)?;
    let count = number(item(fields, 1)?)? as usize;
    let mut element = el(qname);
    for reference in fields.iter().skip(2).take(count) {
        let payload = list(item(list(reference)?, 2)?)?;
        let uuid = atom(item(payload, 1)?)?;
        element.children.push(
            leaf("xr:Item", reference_name(uuid, &context.names)?).attr("type", "xr:MDObjectRef"),
        );
    }
    Ok(element)
}

/// The XML order of a kind's generated types, with the row position of each
/// (TypeId; ValueId follows it).
fn internal_info(
    type_name: impl Fn(&str) -> String,
    record: &[Brace],
    slots: &[(&str, usize)],
) -> Result<Element> {
    let mut internal = el("InternalInfo");
    for (category, position) in slots {
        internal.children.push(
            el("xr:GeneratedType")
                .attr("name", type_name(category))
                .attr("category", *category)
                .child(leaf("xr:TypeId", atom(item(record, *position)?)?))
                .child(leaf("xr:ValueId", atom(item(record, position + 1)?)?)),
        );
    }
    Ok(internal)
}

/// `<Form>`/`<Template>`/`<Recalculation>` children: the short names of the
/// owned objects a collection lists by uuid.
fn owned(
    row: &Row<'_>,
    class: &str,
    tag: &str,
    owner: Owner<'_>,
    context: &ExportContext,
) -> Result<Vec<Element>> {
    let prefix = format!("{}.{tag}.", owner.full_name);
    row.items(class)?
        .iter()
        .map(|stored| {
            let uuid = atom(stored)?;
            let full = context
                .names
                .name(uuid)
                .ok_or_else(|| anyhow!("no name for {tag} {uuid}"))?;
            let name = full
                .strip_prefix(&prefix)
                .ok_or_else(|| anyhow!("{tag} {full} is not owned by {}", owner.full_name))?;
            Ok(leaf(tag, name))
        })
        .collect()
}

fn standard_attributes(
    node: &Brace,
    owner: Owner<'_>,
    context: &ExportContext,
) -> Result<Option<Element>> {
    let fields = list(node)?;
    let body = match fields {
        [flag] if atom(flag)? == "0" => return Ok(None),
        [flag, body] if atom(flag)? == "1" => body,
        _ => bail!("bad standard attributes {}", short(node)),
    };
    let codes = standard_attribute_codes(owner.kind)
        .ok_or_else(|| anyhow!("no standard attributes for {}", owner.kind))?;
    let items = list(body)?;
    let count = usize::try_from(number(item(items, 1)?)?)
        .map_err(|_| anyhow!("negative register standard attribute count"))?;
    if count.checked_mul(3).and_then(|n| n.checked_add(2)) != Some(items.len()) {
        bail!("register standard attribute count does not match its payload");
    }
    Ok(Some(el("StandardAttributes").children(
        standard_attribute_elements(body, codes, owner, context)?,
    )))
}

// ---------------------------------------------------------------------------
// Attribute-like children.

fn children_of(
    row: &Row<'_>,
    class: &str,
    decode: impl Fn(&[Brace]) -> Result<Element>,
) -> Result<Vec<Element>> {
    row.records(class)?.into_iter().map(decode).collect()
}

// ---------------------------------------------------------------------------
// Commands.

fn builtin_command_group(uuid: &str) -> Option<&'static str> {
    ibcmd_format_schema::form_commands::COMMON_COMMAND_GROUPS
        .iter()
        .find_map(|(id, name)| (*id == uuid).then_some(*name))
}

/// `{4,<present>,<value>,"",<x>,<y>,<load transparent>,0,""}` -> `<Picture>`
/// through the shared picture codec.
fn picture(node: &Brace, context: &ExportContext) -> Result<Element> {
    let picture = crate::metadata_model::projection::picture_from_brace(node, &context.names)?;
    Ok(crate::metadata_model::projection::picture_to_xml(&picture))
}

/// `{0,<key>,<modifiers>}` -> `Ctrl+Alt+Shift+Key`; empty for `{0,0,0}`.
fn shortcut(node: &Brace) -> Result<String> {
    let fields = list(node)?;
    let code = number(item(fields, 1)?)?;
    let mask = number(item(fields, 2)?)?;
    if code == 0 {
        return Ok(String::new());
    }
    let key_code = u16::try_from(code).map_err(|_| anyhow!("unknown shortcut key {code}"))?;
    let mask_bits = u16::try_from(mask).unwrap_or(0);
    ibcmd_format_schema::form::format_shortcut_tuple(
        key_code,
        mask_bits,
        ibcmd_format_schema::form::ShortcutKeySet::BasicNoSpace,
    )
    .ok_or_else(|| anyhow!("unknown shortcut key {code}"))
}

/// `{{0,{1,{2,<uuid>,<command class>},{9,...}}},0}` -> `<Command>`.
fn command(stored: &Brace, context: &ExportContext) -> Result<Element> {
    let names = &context.names;
    let body = item(list(item(list(stored)?, 0)?)?, 1)?;
    let fields = list(body)?;
    let identity = list(item(fields, 1)?)?;
    let uuid = atom(item(identity, 1)?)?;
    let record = list(item(fields, 2)?)?;
    if atom(item(record, 0)?)? != "9" {
        bail!("not a command record: {}", short(item(fields, 2)?));
    }
    let head = header(item(record, 9)?)?;
    let [name, synonym, comment] = header_elements(&head)?;
    let group_uuid = atom(item(list(item(record, 7)?)?, 1)?)?;
    let group = match builtin_command_group(group_uuid) {
        Some(group) => group.to_string(),
        None => reference_name(group_uuid, names)?,
    };
    let properties = el("Properties")
        .child(name)
        .child(synonym)
        .child(comment)
        .child(leaf("Group", group))
        .child(type_element(
            "CommandParameterType",
            item(record, 8)?,
            names,
        )?)
        .child(code(
            "ParameterUseMode",
            item(record, 11)?,
            &[("Single", 0), ("Multiple", 1)],
        )?)
        .child(flag("ModifiesData", item(record, 10)?)?)
        .child(code(
            "Representation",
            item(record, 2)?,
            &[
                ("Text", 0),
                ("Picture", 1),
                ("PictureAndText", 2),
                ("Auto", 3),
            ],
        )?)
        .child(localized_element("ToolTip", item(record, 3)?)?)
        .child(picture(item(record, 1)?, context)?)
        .child(leaf("Shortcut", shortcut(item(record, 5)?)?))
        .child(code(
            "OnMainServerUnavalableBehavior",
            item(record, 12)?,
            crate::metadata_model::common::MAIN_SERVER_UNAVAILABLE_BEHAVIORS,
        )?);
    Ok(el("Command").attr("uuid", uuid).child(properties))
}

fn commands(row: &Row<'_>, class: &str, context: &ExportContext) -> Result<Vec<Element>> {
    row.items(class)?
        .iter()
        .map(|stored| command(stored, context))
        .collect()
}

// ---------------------------------------------------------------------------
// Kinds.

pub(crate) fn decode(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    match kind {
        ibcmd_schema::metadata_kind::RECALCULATION_KIND => super::super::ir_codec::export_element(
            super::super::ir_codec::IrCodec::Db(ibcmd_format_schema::ObjectKind::Recalculation),
            row,
            context,
        ),
        _ if ibcmd_ir::register_codec::register_spec(kind).is_some() => {
            super::super::export::decode_object(kind, row, context)
        }
        "DocumentJournal" => document_journal(row, context),
        "Sequence" => sequence(row, context),
        "DocumentNumerator" => document_numerator(row),
        other => bail!("{other} is not a register kind"),
    }
    .with_context(|| format!("{kind} row"))
}

/// `<Kind uuid=..>` with its InternalInfo, Properties and ChildObjects.
fn object(
    kind: &str,
    uuid: &str,
    internal: Element,
    properties: Element,
    children: Vec<Element>,
) -> Element {
    el(kind)
        .attr("uuid", uuid)
        .child(internal)
        .child(properties)
        .child(el("ChildObjects").children(children))
}

fn effective_main_filter_on_period(owner: &[Brace]) -> Result<bool> {
    let stored_filter =
        bool_text(item(owner, ir_policy::MAIN_FILTER_ON_PERIOD_SLOT)?)?.parse::<bool>()?;
    let periodicity = code_text(
        item(owner, ir_policy::PERIODICITY_SLOT)?,
        INFORMATION_REGISTER_PERIODICITY,
    )?;
    let write_mode = code_text(item(owner, ir_policy::WRITE_MODE_SLOT)?, WRITE_MODE)?;
    ir_policy::main_filter_on_period(stored_filter, periodicity, write_mode)
        .ok_or_else(|| anyhow!("unsupported information-register filter policy"))
}

/// Compare the complete rebuilt descriptor against only the measured native
/// dormant projection on a private copy. Callers still promote original
/// ConfigSave bytes. Unknown framing or any unrelated changed field refuses.
pub fn matches_native_information_register_projection(
    stored: &Brace,
    rebuilt: &Brace,
    context: &ExportContext,
) -> Result<bool> {
    if stored == rebuilt {
        return Ok(true);
    }
    let mut projected = stored.clone();
    let root = projected
        .as_list_mut()
        .ok_or_else(|| anyhow!("not a register descriptor"))?;
    let [_, Brace::List(owner), _, collections @ ..] = root.as_mut_slice() else {
        bail!("not a register descriptor");
    };
    let filter = effective_main_filter_on_period(owner)?;
    owner[ir_policy::MAIN_FILTER_ON_PERIOD_SLOT] = Brace::flag(filter);
    for collection in collections {
        let fields = collection
            .as_list_mut()
            .ok_or_else(|| anyhow!("not a register collection"))?;
        let [class, _, members @ ..] = fields.as_mut_slice() else {
            bail!("not a register collection");
        };
        if ![IR_RESOURCES, IR_ATTRIBUTES, IR_DIMENSIONS].contains(&atom(class)?) {
            continue;
        }
        for member in members {
            let wrapper = member
                .as_list_mut()
                .ok_or_else(|| anyhow!("not a register member"))?;
            let [Brace::List(record), _] = wrapper.as_mut_slice() else {
                bail!("not a register member");
            };
            let [_, body, ..] = record.as_mut_slice() else {
                bail!("not a register member record");
            };
            crate::metadata_model::attribute::export::project_native_fill_value(
                body,
                &context.names,
            )?;
        }
    }
    Ok(projected == *rebuilt)
}

fn document_journal(row: &Brace, context: &ExportContext) -> Result<Element> {
    let row = Row::new(row)?;
    let kind = "DocumentJournal";
    let head = wrapped_header(row.slot(3)?)?;
    let full_name = format!("{kind}.{}", head.name);
    let owner = Owner {
        kind,
        full_name: &full_name,
    };
    let internal = internal_info(
        |category| format!("{kind}{category}.{}", head.name),
        row.owner,
        &[("Selection", 10), ("List", 1), ("Manager", 8)],
    )?;
    let [name, synonym, comment] = header_elements(&head)?;
    let mut properties = el("Properties")
        .child(name)
        .child(synonym)
        .child(comment)
        .child(reference("DefaultForm", row.slot(4)?, context)?)
        .child(reference("AuxiliaryForm", row.slot(13)?, context)?)
        .child(flag("UseStandardCommands", row.slot(5)?)?)
        .child(references("RegisteredDocuments", row.slot(6)?, context)?)
        .child(flag("IncludeHelpInContents", row.slot(7)?)?);
    if let Some(block) = standard_attributes(row.slot(12)?, owner, context)? {
        properties.children.push(block);
    }
    let properties = properties
        .child(localized_element("ListPresentation", row.slot(14)?)?)
        .child(localized_element(
            "ExtendedListPresentation",
            row.slot(15)?,
        )?)
        .child(localized_element("Explanation", row.slot(16)?)?);
    let mut children = children_of(&row, JOURNAL_COLUMNS, |record| {
        let head = header(item(record, 1)?)?;
        let [name, synonym, comment] = header_elements(&head)?;
        Ok(el("Column").attr("uuid", head.uuid.clone()).child(
            el("Properties")
                .child(name)
                .child(synonym)
                .child(comment)
                .child(code("Indexing", item(record, 3)?, INDEXING)?)
                .child(references("References", item(record, 2)?, context)?),
        ))
    })?;
    children.extend(owned(&row, JOURNAL_FORMS, "Form", owner, context)?);
    children.extend(owned(&row, TEMPLATES, "Template", owner, context)?);
    children.extend(commands(&row, JOURNAL_COMMANDS, context)?);
    Ok(object(kind, &head.uuid, internal, properties, children))
}

fn sequence(row: &Brace, context: &ExportContext) -> Result<Element> {
    let row = Row::new(row)?;
    let kind = "Sequence";
    let head = wrapped_header(row.slot(7)?)?;
    let internal = internal_info(
        |category| format!("{kind}{category}.{}", head.name),
        row.owner,
        &[("Record", 1), ("Manager", 3), ("RecordSet", 5)],
    )?;
    let [name, synonym, comment] = header_elements(&head)?;
    let properties = el("Properties")
        .child(name)
        .child(synonym)
        .child(comment)
        .child(code(
            "MoveBoundaryOnPosting",
            row.slot(10)?,
            MOVE_BOUNDARY_ON_POSTING,
        )?)
        .child(references("Documents", row.slot(8)?, context)?)
        .child(references("RegisterRecords", row.slot(9)?, context)?)
        .child(code(
            "DataLockControlMode",
            row.slot(11)?,
            DATA_LOCK_CONTROL_MODE,
        )?);
    let children = children_of(&row, SEQUENCE_DIMENSIONS, |record| {
        let typed = list(item(record, 1)?)?;
        let head = header(item(typed, 1)?)?;
        let [name, synonym, comment] = header_elements(&head)?;
        Ok(el("Dimension").attr("uuid", head.uuid.clone()).child(
            el("Properties")
                .child(name)
                .child(synonym)
                .child(comment)
                .child(type_element("Type", item(typed, 2)?, &context.names)?)
                .child(references("DocumentMap", item(record, 2)?, context)?)
                .child(references("RegisterRecordsMap", item(record, 3)?, context)?),
        ))
    })?;
    Ok(object(kind, &head.uuid, internal, properties, children))
}

fn document_numerator(row: &Brace) -> Result<Element> {
    let root = list(row)?;
    let record = list(item(root, 1)?)?;
    let head = header(item(record, 1)?)?;
    let [name, synonym, comment] = header_elements(&head)?;
    let properties = el("Properties")
        .child(name)
        .child(synonym)
        .child(comment)
        .child(code("NumberType", item(record, 2)?, NUMBER_TYPE)?)
        .child(leaf("NumberLength", atom(item(record, 3)?)?))
        .child(code(
            "NumberAllowedLength",
            item(record, 6)?,
            NUMBER_ALLOWED_LENGTH,
        )?)
        .child(code(
            "NumberPeriodicity",
            item(record, 4)?,
            NUMBER_PERIODICITY,
        )?)
        .child(flag("CheckUnique", item(record, 5)?)?);
    Ok(el("DocumentNumerator")
        .attr("uuid", head.uuid)
        .child(properties))
}

// ---------------------------------------------------------------------------
// Names.

/// What a recalculation's row contributes to a name index, under its
/// register's full name `owner` (`CalculationRegister.X`): the recalculation,
/// its dimensions and its generated types
/// (`Recalculation<category>.<register>.<recalculation>`).
pub(crate) fn owned_names(kind: &str, row: &Brace, owner: &str) -> Result<ObjectNames> {
    if kind != "Recalculation" {
        bail!("{kind} is not an owned register kind");
    }
    let register = owner
        .strip_prefix("CalculationRegister.")
        .filter(|name| !name.contains('.'))
        .ok_or_else(|| anyhow!("a recalculation's owner is a calculation register, not {owner}"))?;
    let mut out = super::super::ir_codec::names(
        super::super::ir_codec::IrCodec::Db(ibcmd_format_schema::ObjectKind::Recalculation),
        row,
    )?;
    out.full_name = format!("{owner}.{}", out.full_name);
    for (name, _) in &mut out.children {
        *name = format!("{owner}.{name}");
    }
    for typ in &mut out.types {
        if let Some((prefix, tail)) = typ.name.split_once('.') {
            typ.name = format!("{prefix}.{register}.{tail}");
        }
    }
    Ok(out)
}

/// What a register-family row contributes to a name index: the object, its
/// dimensions, resources, attributes, columns and commands, its generated
/// types. A recalculation's full name and type names start with its
/// register's name, which its own row does not hold: the register's row
/// lists it only by uuid.
pub(crate) fn names(kind: &str, row: &Brace) -> Result<ObjectNames> {
    if kind == "DocumentNumerator" {
        let head = header(item(list(item(list(row)?, 1)?)?, 1)?)?;
        return Ok(ObjectNames {
            type_definition: None,
            full_name: format!("{kind}.{}", head.name),
            uuid: head.uuid,
            children: Vec::new(),
            types: Vec::new(),
            string_types: Vec::new(),
        });
    }
    if kind == "Recalculation" {
        bail!("a recalculation's names start with its register's, which its row does not hold");
    }
    let parsed = Row::new(row)?;
    #[allow(clippy::type_complexity)]
    let (header_slot, generated, children): (usize, &[(&str, usize)], &[(&str, &str)]) = match kind
    {
        "DocumentJournal" => (
            3,
            &[("Selection", 10), ("List", 1), ("Manager", 8)],
            &[(JOURNAL_COLUMNS, "Column"), (JOURNAL_COMMANDS, "Command")],
        ),
        "Sequence" => (
            7,
            &[("Record", 1), ("Manager", 3), ("RecordSet", 5)],
            &[(SEQUENCE_DIMENSIONS, "Dimension")],
        ),
        other => bail!("{other} is not a register kind"),
    };
    let head = wrapped_header(parsed.slot(header_slot)?)?;
    let full_name = format!("{kind}.{}", head.name);
    let mut out = ObjectNames {
        type_definition: None,
        uuid: head.uuid.clone(),
        full_name: full_name.clone(),
        children: Vec::new(),
        types: Vec::new(),
        string_types: Vec::new(),
    };
    for (category, position) in generated {
        let position = *position;
        out.types.push(GeneratedTypeName {
            name: format!("{kind}{category}.{}", head.name),
            category: category.to_string(),
            type_id: atom(parsed.slot(position)?)?.to_string(),
            value_id: atom(parsed.slot(position + 1)?)?.to_string(),
        });
    }
    for (class, tag) in children {
        for stored in parsed.items(class)? {
            let child = match *tag {
                "Command" => {
                    let body = item(list(item(list(stored)?, 0)?)?, 1)?;
                    header(item(list(item(list(body)?, 2)?)?, 9)?)?
                }
                "Column" => header(item(list(item(list(stored)?, 0)?)?, 1)?)?,
                _ if kind == "Sequence" => {
                    let record = list(item(list(stored)?, 0)?)?;
                    header(item(list(item(record, 1)?)?, 1)?)?
                }
                _ => attribute_header(item(list(item(list(stored)?, 0)?)?, 1)?)?,
            };
            out.children
                .push((format!("{full_name}.{tag}.{}", child.name), child.uuid));
        }
    }
    Ok(out)
}
