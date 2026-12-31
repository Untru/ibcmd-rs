use super::*;

/// Interface has no permissive legacy decoder. Validate its records before
/// the full source writer starts, including class-identified future layouts.
#[cfg(test)]
pub(super) fn validate_interface_descriptors(rows: &[MetadataTextRow]) -> Result<()> {
    validate_interfaces_with_inputs(rows, &mut model_export::DescriptorInputs::default(), "2.20")
}

pub(super) fn descriptor_tree(
    text: &str,
    input: Option<&model_export::DescriptorInput>,
) -> Result<std::sync::Arc<ibcmd_restructure::brace::Brace>> {
    use ibcmd_restructure::brace::parse_row;

    input
        .and_then(|input| input.normalized_tree(text))
        .unwrap_or_else(|| {
            // With a retained input, only a rewritten audit copy reaches this parser.
            #[cfg(test)]
            if let Some(input) = input {
                input.count_normalized_parse();
            }
            parse_row(text.as_bytes()).map(std::sync::Arc::new)
        })
}

pub(super) fn validate_interfaces_with_inputs(
    rows: &[MetadataTextRow],
    inputs: &mut model_export::DescriptorInputs,
    version: &str,
) -> Result<()> {
    use ibcmd_metadata_model::metadata_model::{
        export::configuration_objects_for_export, interface::Interface,
    };
    use ibcmd_schema::interface::InterfaceLayout as Layout;
    let parsed = |row: &MetadataTextRow, inputs: &model_export::DescriptorInputs| {
        descriptor_tree(&row.text, inputs.get(&row.file_name))
    };
    let mut declared = BTreeSet::new();
    for row in rows.iter().filter(|row| {
        parse_configuration_reference_text_for_row(&row.text, &row.file_name).is_some()
    }) {
        if let Ok(tree) = parsed(row, inputs)
            && let Ok(objects) = configuration_objects_for_export(&tree)
        {
            declared.extend(objects.into_iter().filter_map(|(kind, id)| {
                (kind == Layout::KIND).then_some(id.to_ascii_lowercase())
            }));
        }
    }
    for id in &declared {
        if !rows
            .iter()
            .any(|row| row.file_name.eq_ignore_ascii_case(id))
        {
            bail!("missing Interface descriptor {id}");
        }
    }
    for row in rows {
        let declared_interface = declared.contains(&row.file_name.to_ascii_lowercase());
        if !declared_interface
            && (row.file_name.contains('.') || row.object_code != Some(Layout::RECORD_CODE))
        {
            continue;
        }
        let parsed = parsed(row, inputs);
        if !declared_interface
            && !parsed
                .as_ref()
                .is_ok_and(|tree| Interface::matches_descriptor_layout(tree))
        {
            continue;
        }
        let tree = parsed.context("Interface descriptor syntax")?;
        let interface = Interface::from_brace(&tree)
            .with_context(|| format!("unsupported Interface descriptor {}", row.file_name))?;
        if let Some(input) = inputs.get_mut(&row.file_name)
            && input.selected
            && input.normalized_tree(&row.text).is_some()
            && let Ok(ready) = interface.names_and_xml(version)
        {
            input.validated_xml = Some(Box::new(ready));
        }
    }
    Ok(())
}

/// Why a Config row could not be promoted to a metadata XML candidate.
///
/// This is deliberately an audit classification rather than an extraction
/// error: legacy callers may still ignore rows they cannot decode, while a
/// full-export gate can report every omission deterministically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetadataExtractionMissReason {
    Inflate,
    Utf8,
    ObjectCode,
    Fields,
    Header,
    Family,
    Formatter,
}

impl MetadataExtractionMissReason {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Inflate => "inflate",
            Self::Utf8 => "utf8",
            Self::ObjectCode => "object_code",
            Self::Fields => "fields",
            Self::Header => "header",
            Self::Family => "family",
            Self::Formatter => "formatter",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetadataExtractionMiss {
    pub file_name: String,
    pub reason: MetadataExtractionMissReason,
}

/// Result of classifying one raw metadata row without silently discarding the
/// reason for a failed candidate.
#[allow(dead_code)]
#[derive(Debug)]
pub(super) enum MetadataTextRowAudit {
    Extracted(MetadataTextRow),
    ExtractedWithWarning(MetadataTextRow, MetadataExtractionMiss),
    Miss(MetadataExtractionMiss),
}

#[derive(Debug, Clone)]
pub(super) struct MetadataTextRow {
    pub(super) file_name: String,
    pub(super) text: String,
    pub(super) object_code: Option<u32>,
    pub(super) header: Option<MetadataHeader>,
    pub(super) kind: Option<String>,
    pub(super) folder: Option<&'static str>,
}

pub(super) fn metadata_text_row_from_blob(file_name: &str, blob: &[u8]) -> Option<MetadataTextRow> {
    match metadata_text_row_audit_from_blob(file_name, blob) {
        MetadataTextRowAudit::Extracted(row) => Some(row),
        MetadataTextRowAudit::ExtractedWithWarning(row, _) => Some(row),
        MetadataTextRowAudit::Miss(_) => None,
    }
}

pub(super) fn metadata_text_row_audit_from_blob(
    file_name: &str,
    blob: &[u8],
) -> MetadataTextRowAudit {
    audit_with_original(file_name, Cow::Borrowed(blob), false, false).0
}

/// Audit text can have rewritten headers and primitives. The model decoder
/// needs the original bytes, including adoption data and the stored revision.
pub(super) fn audit_with_original(
    file_name: &str,
    blob: Cow<'_, [u8]>,
    prepare_xml: bool,
    selected: bool,
) -> (
    MetadataTextRowAudit,
    Option<Box<model_export::DescriptorInput>>,
) {
    let inflated = match inflate_raw_deflate(&blob) {
        Ok(value) => value,
        Err(_) => {
            return (
                metadata_text_row_miss(file_name, MetadataExtractionMissReason::Inflate),
                None,
            );
        }
    };
    let text = match String::from_utf8(inflated) {
        Ok(value) => value,
        Err(_) => {
            return (
                metadata_text_row_miss(file_name, MetadataExtractionMissReason::Utf8),
                None,
            );
        }
    };
    let normalized = text.trim_start_matches('\u{feff}').to_string();
    let input = prepare_xml.then(|| {
        Box::new(model_export::DescriptorInput::new(
            blob.into_owned(),
            text,
            selected,
        ))
    });
    let audit = audit_metadata_text(file_name, normalized, input.as_deref());
    (audit, input)
}

pub(super) fn metadata_text_row_from_text(
    file_name: &str,
    text: String,
) -> Option<MetadataTextRow> {
    match metadata_text_row_audit_from_text(file_name, text) {
        MetadataTextRowAudit::Extracted(row) => Some(row),
        MetadataTextRowAudit::ExtractedWithWarning(row, _) => Some(row),
        MetadataTextRowAudit::Miss(_) => None,
    }
}

fn common_module_record_code() -> Option<u32> {
    ibcmd_format_schema::common_module::RECORD_REVISION_TAG
        .parse::<u32>()
        .ok()
}

fn common_module_header_index() -> Option<usize> {
    ibcmd_format_schema::ResolvedSchema::resolve_cached(
        ibcmd_format_schema::ObjectKind::CommonModule,
        ibcmd_format_schema::ProfileId::V8_3_27,
    )
    .revision
    .slots
    .iter()
    .position(|slot| matches!(slot, ibcmd_format_schema::SlotAccounting::Header))
}

fn command_group_record_code() -> Option<u32> {
    ibcmd_format_schema::command_group::RECORD_REVISION_TAG
        .parse::<u32>()
        .ok()
}

fn command_group_header_index() -> Option<usize> {
    ibcmd_format_schema::ResolvedSchema::resolve_cached(
        ibcmd_format_schema::ObjectKind::CommandGroup,
        ibcmd_format_schema::ProfileId::V8_3_27,
    )
    .revision
    .slots
    .iter()
    .position(|slot| matches!(slot, ibcmd_format_schema::SlotAccounting::Header))
}

// Family discovery also sees partial descriptors. Match the stored revision
// and header position here; the IR reader checks the complete tuple arity.
fn subsystem_header_matches(code: u32, header_index: Option<usize>) -> bool {
    use ibcmd_format_schema::{SlotAccounting, subsystem};

    header_index.is_some_and(|index| {
        subsystem::RECORD_REVISIONS.iter().any(|revision| {
            matches!(revision.slots.get(index), Some(SlotAccounting::Header))
                && revision.revision_tag.parse::<u32>() == Ok(code)
        })
    })
}

pub(super) fn metadata_text_row_audit_from_text(
    file_name: &str,
    text: String,
) -> MetadataTextRowAudit {
    audit_metadata_text(file_name, text, None)
}

pub(super) fn normalized_metadata_text(file_name: &str, text: String) -> String {
    // An 8.5 metadata text spells its colour and font tuples one revision
    // later; every reader below knows the 8.3.27 spelling.
    let text = match super::form::layout_8_5_1::rewrite_primitives_8_5_1_in_place(&text) {
        std::borrow::Cow::Borrowed(_) => text,
        std::borrow::Cow::Owned(rewritten) => rewritten,
    };
    let text = match without_adoption_headers(&text) {
        std::borrow::Cow::Borrowed(_) => text,
        std::borrow::Cow::Owned(rewritten) => rewritten,
    };
    // Header blocks in an older platform's spelling read in the current one
    // (decoded by the shared `MdObjectHeader` codec; older revisions stay stored).
    super::upgrade::upgrade_record_by_shape(&text, file_name).unwrap_or(text)
}

fn audit_metadata_text(
    file_name: &str,
    text: String,
    input: Option<&model_export::DescriptorInput>,
) -> MetadataTextRowAudit {
    // Keep the legacy row builder deliberately permissive. Index consumers
    // have historically received textual rows even when their structure was
    // only partially understood; the audit path records that loss of
    // confidence without changing those successful callers.
    let text = normalized_metadata_text(file_name, text);
    let object_code = parse_metadata_object_code(&text);
    let fields = metadata_object_fields(&text);
    let fields_missing = fields.is_none();
    let header = parse_metadata_header_from_text(&text, file_name);
    let common_module_code = common_module_record_code();
    let (kind, folder) = match object_code {
        // A processor's wrapped form shares a bot's code. Leave its owner
        // to the form index so the generic asset path never claims its help.
        Some(1) if is_form_metadata_text(&text, file_name) => (Some("Form".to_string()), None),
        Some(code)
            if Some(code) == common_module_code
                && is_direct_code14_form_metadata_text(&text, file_name) =>
        {
            (Some("Form".to_string()), None)
        }
        Some(code) if Some(code) == common_module_code => (
            Some(ibcmd_format_schema::common_module::KIND.to_string()),
            Some(ibcmd_format_schema::common_module::SOURCE_FOLDER),
        ),
        Some(code) => {
            let family = fields
                .as_deref()
                .and_then(|fields| classify_object_fields(code, &text, file_name, fields, input));
            match family {
                // An orphan form shares the service's code and header slot but
                // has no identifiers behind the header and owns no BSL module.
                Some(("IntegrationService", _))
                    if !metadata_text_names_identifiers_behind_header(&text, file_name) =>
                {
                    (Some("Form".to_string()), None)
                }
                Some((kind, folder)) => (Some(kind.to_string()), Some(folder)),
                None => (None, None),
            }
        }
        None => (None, None),
    };
    let row = MetadataTextRow {
        file_name: file_name.to_string(),
        text,
        object_code,
        header,
        kind,
        folder,
    };
    let reason = if object_code.is_none() {
        Some(MetadataExtractionMissReason::ObjectCode)
    } else if fields_missing {
        Some(MetadataExtractionMissReason::Fields)
    } else if row.header.is_none() {
        Some(MetadataExtractionMissReason::Header)
    } else if row.folder.is_none() && row.kind.as_deref() != Some("Form") {
        Some(MetadataExtractionMissReason::Family)
    } else {
        None
    };
    if let Some(reason) = reason {
        MetadataTextRowAudit::ExtractedWithWarning(
            row,
            MetadataExtractionMiss {
                file_name: file_name.to_string(),
                reason,
            },
        )
    } else {
        MetadataTextRowAudit::Extracted(row)
    }
}

/// `text` with every object header's adoption part cleared: an extension
/// stores an adopted object -- and each adopted attribute, tabular section,
/// … inside it -- as `{3,{1,0,<uuid>},<name>,<synonym>,<comment>,1,N,
/// (<property>,<state>)×N,<extended object>,0}`, which every reader here
/// refuses (a real extension: 65 catalogs and documents). Read as the object of the
/// extension it also is (`…,0,0,<nil>,0`), it takes the path an own object
/// takes; the extension writer (`crate::extension`) reads the adoption from
/// the stored row and rewrites the XML (fixture `adopted/document_children`).
pub(super) fn without_adoption_headers(text: &str) -> std::borrow::Cow<'_, str> {
    const NIL: &str = "00000000-0000-0000-0000-000000000000";
    // The configuration root keeps its own: its readers take the adopted
    // header, and it holds no children's headers.
    if text.trim_start().starts_with("{2,")
        && text.contains("{9cd510cd-abfc-11d4-9434-004095e12fc7,")
    {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut edits = Vec::new();
    let mut search = 0;
    while let Some(relative) = text[search..].find("{1,0,") {
        let marker = search + relative;
        search = marker + 1;
        // The header list opens right before the marker: `{3,` or `{2,`.
        let before = text[..marker].trim_end();
        let Some(before) = before.strip_suffix(',') else {
            continue;
        };
        let before = before.trim_end();
        let version = if before.ends_with("{3") {
            "3"
        } else if before.ends_with("{2") {
            "2"
        } else {
            continue;
        };
        let start = before.len() - 2;
        let Some(fields) = split_1c_braced_fields(text, start) else {
            continue;
        };
        // Counts come from the file: one beyond the fields is no header.
        let Some(pairs) = fields
            .get(6)
            .and_then(|field| field.trim().parse::<usize>().ok())
            .filter(|pairs| *pairs <= fields.len())
        else {
            continue;
        };
        let belonging = fields.get(5).map(|field| field.trim());
        if !(belonging == Some("1") || (belonging == Some("0") && pairs > 0)) {
            continue;
        }
        // `{3,…}` ends with the widened properties: a count, then
        // `(property, state, extend value)` each (a real extension: 15 widened types).
        let tail = if version == "3" {
            let Some(widened) = fields
                .get(8 + 2 * pairs)
                .and_then(|field| field.trim().parse::<usize>().ok())
                .filter(|widened| *widened <= fields.len())
            else {
                continue;
            };
            2 + 3 * widened
        } else {
            1
        };
        if fields.len() != 7 + 2 * pairs + tail {
            continue;
        }
        // An adopted object names the object it extends; one that names none
        // is no header this reads.
        if belonging == Some("1") && fields[7 + 2 * pairs].trim() == NIL {
            continue;
        }
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        let mut plain = format!(
            "{{{version},{},{},{},{},0,0,{NIL}",
            fields[1].trim(),
            fields[2].trim(),
            fields[3].trim(),
            fields[4].trim()
        );
        if version == "3" {
            plain.push_str(",0");
        }
        plain.push('}');
        edits.push((start, end, plain));
        search = end;
        // A widened type: the field after the header holds the type the
        // extension checks the adopted one against, the header the types the
        // extension adds. The readers take the added ones as the object's
        // type; the extension writer prints both (`ExtendedProperty`).
        if version == "3" {
            let widened_at = 9 + 2 * pairs;
            let widened_type = (0..(tail - 2) / 3).find_map(|index| {
                let at = widened_at + 3 * index;
                (fields.get(at)?.trim() == WIDENED_TYPE)
                    .then(|| widened_type_pattern(fields.get(at + 2)?))
                    .flatten()
            });
            if let Some(pattern) = widened_type {
                let after = text[end..].trim_start();
                let type_start = text.len() - after.len();
                if let Some(value) = after.strip_prefix(',') {
                    let value_start = type_start + 1 + (value.len() - value.trim_start().len());
                    if text[value_start..].starts_with("{\"Pattern\"")
                        && let Some(value_end) = scan_1c_braced_value(text, value_start)
                    {
                        edits.push((value_start, value_end, pattern.to_owned()));
                        search = value_end;
                    }
                }
            }
        }
    }
    if edits.is_empty() {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end, plain) in edits {
        out.push_str(&text[at..start]);
        out.push_str(&plain);
        at = end;
    }
    out.push_str(&text[at..]);
    std::borrow::Cow::Owned(out)
}

/// The type property (`Type` of a defined type, an attribute, a dimension,
/// a filter criterion, …) in an adoption header.
const WIDENED_TYPE: &str = "b1053250-abe6-11d4-9434-004095e12fc7";

/// The `{"Pattern",…}` inside a widened value `{"#",<TypeDescription>,…}`.
fn widened_type_pattern(value: &str) -> Option<&str> {
    let fields = split_1c_braced_fields(value.trim(), 0)?;
    (fields.len() == 3
        && fields[0].trim() == r##""#""##
        && fields[1].trim() == "f5c65050-3bbb-11d5-b988-0050bae0a95d"
        && fields[2].trim().starts_with("{\"Pattern\""))
    .then(|| fields[2].trim())
}

fn metadata_text_row_miss(
    file_name: &str,
    reason: MetadataExtractionMissReason,
) -> MetadataTextRowAudit {
    MetadataTextRowAudit::Miss(MetadataExtractionMiss {
        file_name: file_name.to_string(),
        reason,
    })
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct MetadataHeader {
    pub(super) uuid: String,
    pub(super) name: String,
    pub(super) synonyms: Vec<(String, String)>,
    pub(super) comment: String,
}

pub(super) fn parse_metadata_object_code(text: &str) -> Option<u32> {
    let after_root = text.trim_start().strip_prefix("{1,")?;
    let after_root = after_root.trim_start();
    let after_open = after_root.strip_prefix('{')?;
    let digits = after_open
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect::<String>();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

pub(super) fn metadata_source_for_text(
    code: u32,
    text: &str,
    uuid: &str,
) -> Option<(&'static str, &'static str)> {
    let fields = metadata_object_fields(text)?;
    metadata_source_for_object_fields(code, text, uuid, &fields)
}

/// Whether the object record carries an identifier right behind its header
/// (`{0,<header>,<uuid>,…}`), as an integration service does and a form
/// descriptor (`{0,{13,<header>,0,1,…}}`) does not.
pub(super) fn metadata_text_names_identifiers_behind_header(text: &str, uuid: &str) -> bool {
    metadata_object_fields(text).is_some_and(|fields| {
        metadata_header_field_index(&fields, uuid) == Some(1)
            && fields
                .get(2)
                .is_some_and(|field| is_uuid_text(field.trim()))
    })
}

pub(super) fn metadata_source_for_object_text(
    code: u32,
    object_text: &str,
    uuid: &str,
) -> Option<(&'static str, &'static str)> {
    let wrapped_text = format!("{{1,{object_text}}}");
    let fields = split_1c_braced_fields(object_text, 0)?;
    metadata_source_for_object_fields(code, &wrapped_text, uuid, &fields)
}

/// Fixed evidenced ValueId every `Command`-family `GeneratedType` pair
/// carries (`docs/evidence/utility-objects-8.3.27.md`); independently
/// redefined per module elsewhere in this crate (`compiler/families/
/// commands.rs`, `business_object.rs`, `utility.rs`) rather than shared,
/// matching the existing convention.
const COMMAND_VALUE_UUID: &str = "078a6af8-d22c-4248-9c33-7e90075a3d2c";

fn contains_common_command_value_marker(text: &str, uuid: &str) -> bool {
    text.contains(&format!("{{2,{uuid},{COMMAND_VALUE_UUID}}}"))
}

pub(super) fn metadata_source_for_object_fields(
    code: u32,
    text: &str,
    uuid: &str,
    fields: &[&str],
) -> Option<(&'static str, &'static str)> {
    classify_object_fields(code, text, uuid, fields, None)
}

fn classify_object_fields(
    code: u32,
    text: &str,
    uuid: &str,
    fields: &[&str],
    input: Option<&model_export::DescriptorInput>,
) -> Option<(&'static str, &'static str)> {
    use ibcmd_metadata_model::metadata_model::external_data_source_children as eds;

    let header_index = metadata_header_field_index(fields, uuid);

    // A palette has one color tuple after the header. Its audit text may
    // use an older spelling. Check EDS exclusion on the retained tree so
    // the style codec can consume the original tuple without a second parse.
    let palette = code == 0
        && header_index == Some(1)
        && fields.len() == 3
        && (field_starts_with(fields.get(2), "{3,")
            || super::form::layout_8_5_1::palette_color_8_5_1(fields[2].trim()).is_some());
    // ExternalDataSource children share code 0 with IntegrationService and a
    // form descriptor, and code 11 is otherwise unused. Their measured body
    // layouts decide before the IntegrationService fallback; a measured shape
    // that fails to parse is refused instead of being rewritten as a service.
    if matches!(code, 0 | 11)
        && let Ok(tree) = (match input {
            Some(retained) if palette => retained.tree(),
            _ => descriptor_tree(text, input),
        })
    {
        if let Some(family) = eds::family_from_row(&tree, uuid) {
            return Some(family);
        }
        if eds::looks_like_eds_child_row(&tree) {
            return None;
        }
    }

    // EDS and SettingsStorage both wrap their own header in {0,...}. A body
    // candidate is never allowed to fall through to another code2 family:
    // promotion requires the complete schema-owned row and exact own UUID.
    if code == 2
        && fields.len() == ibcmd_schema::external_data_source::BODY_ARITY
        && field_starts_with(fields.get(1), "{0,")
    {
        let tree = descriptor_tree(text, input).ok()?;
        return ibcmd_metadata_model::metadata_model::external_data_source::source_family_from_row(
            &tree, uuid,
        );
    }

    if let Some(family) =
        ibcmd_format_schema::basic_register::owner_kind_and_folder(code, fields.len(), header_index)
    {
        return Some(family);
    }
    match code {
        ibcmd_schema::interface::InterfaceLayout::RECORD_CODE
            if header_index == Some(ibcmd_schema::interface::InterfaceLayout::HEADER) =>
        {
            Some(ibcmd_schema::interface::InterfaceLayout::identity())
        }
        0 if header_index == Some(1)
            && ibcmd_schema::websocket_client::WebSocketClientLayout::recognizes_fields(fields) =>
        {
            Some(ibcmd_schema::websocket_client::WebSocketClientLayout::identity())
        }
        0 if header_index == Some(1) && field_starts_with(fields.get(2), "{0,") => {
            Some(("FunctionalOptionsParameter", "FunctionalOptionsParameters"))
        }
        0 if header_index == Some(1) && field_is_quoted_string(fields.get(2)) => {
            Some(("Language", "Languages"))
        }
        0 if palette => Some(("PaletteColor", "PaletteColors")),
        0 if header_index == Some(5) && fields.len() == 9 => Some(("Queue", "Queues")),
        0 if header_index == Some(1) => Some(("IntegrationService", "IntegrationServices")),
        1 if header_index == Some(1) && field_starts_with(fields.get(2), r#"{"Pattern""#) => {
            Some(("EventSubscription", "EventSubscriptions"))
        }
        1 if header_index == Some(1) && field_starts_with(fields.get(1), "{2,") => {
            Some(("SessionParameter", "SessionParameters"))
        }
        1 if header_index == Some(1) && field_is_quoted_string(fields.get(2)) => {
            Some(("XDTOPackage", "XDTOPackages"))
        }
        1 if header_index == Some(1) => Some(("Bot", "Bots")),
        // The command wrapper's own leading count (`{8,` or `{9,`, one
        // trailing `OnMainServerUnavailableBehavior` slot apart -- see
        // `parse_common_command_properties_from_text`) is not a stable
        // discriminator: a literal `{9,` substring check missed every
        // record that happened to omit that slot. The `{2,<uuid>,<value
        // id>}` GeneratedType pair right after the code is stable instead
        // -- `COMMAND_VALUE_UUID` is the fixed, evidenced ValueId every
        // Command-family object carries there regardless of the wrapper's
        // own declared count (see docs/evidence/utility-objects-8.3.27.md).
        2 if contains_common_command_value_marker(text, uuid) => {
            Some(("CommonCommand", "CommonCommands"))
        }
        2 if header_index == Some(2) && field_is_quoted_string(fields.get(1)) => {
            Some(("HTTPService", "HTTPServices"))
        }
        2 if header_index == Some(2) && field_starts_with(fields.get(1), "{") => {
            Some(("WSReference", "WSReferences"))
        }
        4 if header_index == Some(2) && field_is_quoted_string(fields.get(1)) => {
            Some(("WebService", "WebServices"))
        }
        2 if header_index == Some(1)
            && fields.get(2).copied().and_then(parse_uuid_field).is_some()
            && field_starts_with(fields.get(3), "{0,") =>
        {
            Some(("FunctionalOption", "FunctionalOptions"))
        }
        2 if header_index == Some(1) && field_starts_with(fields.get(1), "{0,") => {
            Some(("SettingsStorage", "SettingsStorages"))
        }
        code if header_index == command_group_header_index()
            && Some(code) == command_group_record_code() =>
        {
            Some((
                ibcmd_format_schema::command_group::KIND,
                ibcmd_format_schema::command_group::SOURCE_FOLDER,
            ))
        }
        3 if header_index == Some(3) => Some(("StyleItem", "StyleItems")),
        // Code 3 with a lone header field is shared between `Style` and a
        // `CommonPicture` written in the older of the two layouts the platform
        // has used. They part on the header block's own leading member, the
        // one that states how many members the block carries:
        //
        // * `{3,{3,{1,0,<uuid>},<Name>,<Synonym>,<Comment>,0,0,<nil uuid>,0}}`
        //   -- eight-member block -- is a `Style`. ERP УХ 3.2.12.6 carries
        //   exactly two, `Основной` among them.
        // * `{3,{2,{1,0,<uuid>},<Name>,<Synonym>,<Comment>,0,0,<nil uuid>}}`
        //   -- seven members, no trailing `0` -- is a `CommonPicture`.
        //
        // The same picture re-imported through the platform comes back as
        // code 4 with the eight-member block, so only a distribution written
        // before that change carries the code-3 spelling; УТ 11.5.27.75 and
        // БСП демо 3.1.12.297 have none. ERP УХ has 673, and all 673 were
        // routed to `Styles/` while the very same 673 `CommonPictures/` went
        // unwritten -- the two sets coincide exactly.
        3 if header_index == Some(1)
            && fields.len() == 2
            && field_starts_with(fields.get(1), "{2,") =>
        {
            Some(("CommonPicture", "CommonPictures"))
        }
        3 if header_index == Some(1) && fields.len() == 2 => Some(("Style", "Styles")),
        3 if header_index == Some(1) => Some(("DocumentNumerator", "DocumentNumerators")),
        2 if header_index == Some(1)
            && field_is_quoted_string(fields.get(2))
            && field_is_quoted_string(fields.get(3)) =>
        {
            Some(("ScheduledJob", "ScheduledJobs"))
        }
        4 if is_form_metadata_text(text, uuid) => Some(("CommonForm", "CommonForms")),
        _ if template_fields(fields, uuid).is_some_and(|template| template.common) => {
            use ibcmd_format_schema::common_template;
            Some((common_template::KIND, common_template::SOURCE_FOLDER))
        }
        4 if header_index == Some(1) => Some(("CommonPicture", "CommonPictures")),
        5 => Some(("CommonAttribute", "CommonAttributes")),
        6 if header_index == Some(1) => Some(("Role", "Roles")),
        6 => Some(("Sequence", "Sequences")),
        9 => Some(("CommonCommand", "CommonCommands")),
        code if header_index == common_module_header_index()
            && Some(code) == common_module_record_code() =>
        {
            Some((
                ibcmd_format_schema::common_module::KIND,
                ibcmd_format_schema::common_module::SOURCE_FOLDER,
            ))
        }
        14 => Some(("FilterCriterion", "FilterCriteria")),
        DataProcessorRevision16Layout::OBJECT_CODE
            if DataProcessorRevision16Layout::recognizes(code, header_index, fields.len()) =>
        {
            Some(("DataProcessor", "DataProcessors"))
        }
        16 => Some(("Constant", "Constants")),
        17 => Some(("DataProcessor", "DataProcessors")),
        // Older owners share numeric codes with other families. Only the
        // complete schema shape and matching object header select a reader.
        18 | 19 | 25 | 29 | 31..=33 | 35
            if header_index.is_some()
                && ibcmd_format_schema::basic_db_object::owner_kind_and_folder_with_header(
                    code,
                    fields.len(),
                    header_index,
                )
                .is_some() =>
        {
            ibcmd_format_schema::basic_db_object::owner_kind_and_folder_with_header(
                code,
                fields.len(),
                header_index,
            )
        }
        19 => Some(("Report", "Reports")),
        20 if header_index == Some(5) => Some(("Enum", "Enums")),
        20 if header_index == Some(3) => Some(("Report", "Reports")),
        // Unlike Enum, Report and the registers sharing codes 20–22,
        // Subsystem has no type UUIDs before its header (ERP UH 3.2.12.6).
        code if subsystem_header_matches(code, header_index) => Some((
            ibcmd_format_schema::subsystem::KIND,
            ibcmd_format_schema::subsystem::SOURCE_FOLDER,
        )),
        21 if is_code21_accounting_register_fields(fields, uuid) => {
            Some(("AccountingRegister", "AccountingRegisters"))
        }
        21 => Some(("CalculationRegister", "CalculationRegisters")),
        22 if field_is_unsigned_integer(fields.get(1)) => {
            Some(("AccountingRegister", "AccountingRegisters"))
        }
        26 => Some(("DocumentJournal", "DocumentJournals")),
        28 => Some(("AccumulationRegister", "AccumulationRegisters")),
        30 => Some(("BusinessProcess", "BusinessProcesses")),
        32 => Some(("ChartOfAccounts", "ChartsOfAccounts")),
        33 if header_index == Some(1) => Some(("Task", "Tasks")),
        33 => Some(("InformationRegister", "InformationRegisters")),
        34 | 37
            if ibcmd_format_schema::basic_db_object::owner_kind_and_folder_with_header(
                code,
                fields.len(),
                header_index,
            )
            .is_some() =>
        {
            ibcmd_format_schema::basic_db_object::owner_kind_and_folder_with_header(
                code,
                fields.len(),
                header_index,
            )
        }
        34 => Some(("ChartOfCharacteristicTypes", "ChartsOfCharacteristicTypes")),
        35 => Some(("ChartOfCalculationTypes", "ChartsOfCalculationTypes")),
        36 | 37 => Some(("ExchangePlan", "ExchangePlans")),
        38 | 40 => Some(("Document", "Documents")),
        46 | 47 | 52..=57 => Some(("Catalog", "Catalogs")),
        _ => None,
    }
}

pub(super) fn is_code21_accounting_register_fields(fields: &[&str], uuid: &str) -> bool {
    if fields.first().map(|field| field.trim()) != Some("21") {
        return false;
    }
    let Some(header_index) = metadata_header_field_index(fields, uuid) else {
        return false;
    };

    field_is_unsigned_integer(fields.get(header_index + 1))
        && field_is_unsigned_integer(fields.get(header_index + 2))
        && fields
            .get(header_index + 3)
            .copied()
            .and_then(parse_uuid_field)
            .is_some()
        && fields
            .get(header_index + 4)
            .copied()
            .and_then(parse_uuid_field)
            .is_some()
        && field_is_unsigned_integer(fields.get(header_index + 5))
        && field_is_unsigned_integer(fields.get(header_index + 6))
        && field_is_unsigned_integer(fields.get(header_index + 7))
        && field_is_unsigned_integer(fields.get(header_index + 8))
        && field_starts_with(fields.get(header_index + 9), "{")
}

/// Tags 3 and 4 also occur on enclosing records. Only the header
/// carries the current identity tuple directly in its own slot.
pub(super) fn has_direct_index_identity(fields: &[&str], uuid: &str) -> bool {
    use ibcmd_schema::common_attribute::HEADER_IDENTITY_SLOT;

    fields.get(HEADER_IDENTITY_SLOT).is_some_and(|identity| {
        identity
            .trim()
            .strip_prefix(ibcmd_1c_text::CURRENT_HEADER_PREFIX)
            .and_then(|id| id.strip_suffix('}'))
            == Some(uuid)
    })
}

/// Check the exact slice, since a second record may repeat even the
/// descriptor's own UUID. For a child, follow the attribute body's
/// TypedHeader slot and then the typed record's Header slot.
fn index_header_position(row: &MetadataTextRow, start: usize, uuid: &str) -> Option<()> {
    use ibcmd_format_schema::{
        ObjectKind, ProfileId, ResolvedSchema, SlotAccounting, basic_feature,
    };

    let text = &row.text;
    let at_start = |field: &str| field.trim_start().as_ptr() == text[start..].as_ptr();
    if uuid == row.file_name {
        if let Some(form) = super::forms::row_form_declaration(text, uuid) {
            return at_start(form.header).then_some(());
        }
        let fields = metadata_object_fields(text)?;
        let kind = row.kind.as_deref()?;
        let object = ObjectKind::ALL
            .iter()
            .find(|object| object.xml_name() == kind)?;
        return ProfileId::ALL
            .iter()
            .any(|&profile| {
                let layout = &ResolvedSchema::resolve_cached(*object, profile).revision;
                fields
                    .first()
                    .is_some_and(|tag| tag.trim() == layout.revision_tag)
                    && layout
                        .slot(&fields, SlotAccounting::Header)
                        .is_some_and(|field| at_start(field))
            })
            .then_some(());
    }
    let parent = enclosing_counted_block_start(text, start)?;
    let fields = split_1c_braced_fields(text, parent)?;
    let (header, pattern) = typed_header_and_pattern(&fields)?;
    if !at_start(header) {
        return None;
    }
    let body = enclosing_counted_block_start(text, parent)?;
    let members = split_1c_braced_fields(text, body)?;
    // A partial attribute lacks the arity check. Require its type
    // pattern as independent evidence before rejecting the descriptor.
    let tag = members.first()?.trim();
    let layout = basic_feature::BODY_REVISIONS
        .iter()
        .find(|rev| rev.revision_tag == tag)?;
    if members.len() != layout.arity {
        parse_metadata_type_pattern(pattern, &BTreeMap::new())?;
    }
    let typed = layout.slot(&members, SlotAccounting::TypedHeader(basic_feature::F_TYPE))?;
    (typed.trim_start().as_ptr() == text[parent..].as_ptr()).then_some(())
}

/// Reject a future header before the optional name and type lookups can
/// mistake it for its enclosing record. A UUID tuple alone may also be an
/// ordinary reference, so require the header's name, synonym and comment.
pub(super) fn validate_index_header_revisions(rows: &[MetadataTextRow]) -> Result<()> {
    use ibcmd_format_schema::md_object::MdHeaderRevision;

    for row in rows {
        let text = &row.text;
        for (identity, uuid) in metadata_identity_candidates(text) {
            let Some(start) = enclosing_counted_block_start(text, identity.start) else {
                continue;
            };
            let Some((tag, _)) = text[start..identity.start]
                .strip_prefix('{')
                .and_then(|s| s.split_once(','))
            else {
                continue;
            };
            if MdHeaderRevision::from_tag(tag).is_none()
                && parse_metadata_header_after_identity(text, uuid, identity.end).is_some()
                && index_header_position(row, start, uuid).is_some()
            {
                bail!(
                    "{}: unsupported metadata header revision {tag} for {uuid}",
                    row.file_name
                );
            }
        }
    }
    Ok(())
}

pub(super) fn is_metadata_header_text(text: &str) -> bool {
    ibcmd_restructure::brace::parse_row(text.as_bytes())
        .ok()
        .is_some_and(|node| ibcmd_ir::md_header::MdObjectHeader::decode(&node).is_ok())
}

/// The identity range includes the comma before the name. Keep the match
/// position: a bare UUID reference earlier in this record is not the header.
pub(super) fn metadata_header_identities(
    text: &str,
) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    metadata_identity_candidates(text).filter(move |(identity, _)| {
        // Ordinary references also use {0,0,uuid}. Only the header codec
        // can admit this identity for the surrounding record revision.
        if !text[identity.start..].starts_with(ibcmd_1c_text::LEGACY_HEADER_PREFIX) {
            return true;
        }
        enclosing_counted_block_start(text, identity.start).is_some_and(|header| {
            scan_1c_braced_value(text, header)
                .is_some_and(|end| is_metadata_header_text(&text[header..end]))
        })
    })
}

// The unknown-revision check needs both spellings before the header
// codec filters unrecognized legacy identities out of the index.
fn metadata_identity_candidates(
    text: &str,
) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    use ibcmd_1c_text::{CURRENT_HEADER_PREFIX, LEGACY_HEADER_PREFIX};
    text.match_indices('{').filter_map(move |(start, _)| {
        let rest = &text[start..];
        let legacy = rest.starts_with(LEGACY_HEADER_PREFIX);
        if !legacy && !rest.starts_with(CURRENT_HEADER_PREFIX) {
            return None;
        }
        let uuid_start = start + CURRENT_HEADER_PREFIX.len();
        let uuid_end = uuid_start + 36;
        let uuid = text.get(uuid_start..uuid_end)?;
        if !is_metadata_header_marker(text, uuid_end) || !is_uuid_text(uuid) {
            return None;
        }
        Some((start..uuid_end + "},".len(), uuid))
    })
}

pub(super) fn parse_metadata_header_from_text(text: &str, uuid: &str) -> Option<MetadataHeader> {
    // `Name`, `Synonym` and `Comment` follow the object's own header tuple in
    // both header-block layouts the platform writes; only the tuple's own
    // first member differs. See `metadata_header_field_index` for the two
    // spellings and where each was observed.
    let offset = match super::registered_header_marker(text, uuid) {
        Some(found) => found?,
        None => [format!("{{1,0,{uuid}}},"), format!("{{0,0,{uuid}}},")]
            .into_iter()
            .find_map(|marker| text.find(&marker).map(|start| start + marker.len()))?,
    };
    parse_metadata_header_after_identity(text, uuid, offset)
}

pub(super) fn parse_metadata_header_after_identity(
    text: &str,
    uuid: &str,
    offset: usize,
) -> Option<MetadataHeader> {
    let mut offset = skip_ascii_ws_at(text, offset);
    let (name, consumed) = parse_1c_quoted_string_with_len(&text[offset..])?;
    offset += consumed;
    offset = expect_comma_at(text, offset)?;
    offset = skip_ascii_ws_at(text, offset);
    let synonym_end = scan_1c_braced_value(text, offset)?;
    let synonyms = parse_1c_synonyms(&text[offset..synonym_end]);
    offset = expect_comma_at(text, synonym_end)?;
    offset = skip_ascii_ws_at(text, offset);
    let (comment, _) = parse_1c_quoted_string_with_len(&text[offset..])?;

    Some(MetadataHeader {
        uuid: uuid.to_string(),
        name,
        synonyms,
        comment,
    })
}

#[cfg(test)]
mod overflow_tests {
    use super::*;

    #[test]
    fn db_review_revision_37_owners_have_distinct_header_positions() {
        let uuid = "40000000-0000-4000-8000-000000000001";
        let header = format!("{{1,0,{uuid}}}");
        for (position, expected) in [
            (9, ("Document", "Documents")),
            (12, ("ExchangePlan", "ExchangePlans")),
        ] {
            let mut fields = ["0"; 50];
            fields[0] = "37";
            fields[position] = &header;
            assert_eq!(
                metadata_source_for_object_fields(37, "", uuid, &fields),
                Some(expected)
            );
        }
    }

    #[test]
    #[expect(
        clippy::no_effect_replace,
        reason = "moved verbatim in #559; cleanup later"
    )]
    fn a_count_beyond_the_fields_leaves_the_text_as_it_is() {
        // Counts come from the file: arithmetic on them must not overflow.
        for text in [
            "{3,{1,0,00000000-0000-0000-0000-000000000015},\"Р\",{0},\"\",1,18446744073709551615,x}",
            "{3,{1,0,00000000-0000-0000-0000-000000000015},\"Р\",{0},\"\",1,0,\
             00000000-0000-0000-0000-000000000001,18446744073709551615}",
        ] {
            let text = text.replace("18446744073709551615", "18446744073709551615");
            assert_eq!(without_adoption_headers(&text), text.as_str());
        }
    }
}
