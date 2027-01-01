use super::*;
use ibcmd_metadata_model::metadata_model::index::kind_of_collection;
use ibcmd_schema::metadata_kind::{COMMON_FORM_KIND, FORM_KIND};

// A descriptor with an unrecognized FormType must retain its identity so
// the asset router can refuse it instead of treating the body as managed.
pub(super) struct FormDeclaration<'a> {
    pub(super) kind: Option<DeclaredFormType>,
    pub(super) header: &'a str,
}

pub(super) fn is_form_metadata_text(text: &str, uuid: &str) -> bool {
    matches!(parse_metadata_object_code(text), Some(0 | 1 | 4 | 13))
        && wrapped_form_declaration(text, uuid).is_some()
}

pub(super) fn is_direct_code14_form_metadata_text(text: &str, uuid: &str) -> bool {
    matches!(parse_metadata_object_code(text), Some(12 | 14 | 15))
        && direct_form_declaration(text, uuid).is_some()
}

fn wrapped_form_declaration<'a>(text: &'a str, uuid: &str) -> Option<FormDeclaration<'a>> {
    metadata_header_identities(text).find_map(|(identity, id)| {
        // A reference elsewhere in a bot or picture must not claim its stream.
        if id != uuid {
            return None;
        }
        let header = enclosing_counted_block_start(text, identity.start)?;
        let start = enclosing_counted_block_start(text, header)?;
        let fields = split_1c_braced_fields(text, start)?;
        if fields.first()?.trim() == ibcmd_format_schema::basic_form::LEGACY_FORM_TAG {
            // Only the owned and common wrappers were observed with this
            // older spelling. A regular CommonModule also has revision 12.
            let wrapper = enclosing_counted_block_start(text, start)?;
            let outer = split_1c_braced_fields(text, wrapper)?;
            if !matches!(outer.first()?.trim().parse::<u32>(), Ok(0 | 4)) {
                return None;
            }
        }
        form_declaration(&fields, false)
    })
}

fn direct_form_declaration<'a>(text: &'a str, uuid: &str) -> Option<FormDeclaration<'a>> {
    let fields = metadata_object_fields(text)?;
    // A short 14 is supported only under an owner wrapper. Direct forms
    // compete with CommonModule and FilterCriterion for the same codes.
    if !ibcmd_schema::metadata_storage_facts::direct_form_header_layout(
        fields.first().map(|field| field.trim()),
        fields.len(),
    ) || metadata_header_field_index(&fields, uuid) != Some(1)
    {
        return None;
    }
    form_declaration(&fields, true)
}

/// Route by the schema's slots without materializing another brace tree.
/// The full descriptor decoder remains responsible for XML and diagnostics.
fn form_declaration<'a>(fields: &[&'a str], direct: bool) -> Option<FormDeclaration<'a>> {
    use ibcmd_format_schema::SlotAccounting::{ConstDefault, Field};
    use ibcmd_format_schema::basic_form as form;

    let rev = form::form_descriptor_revision(fields.first()?.trim(), fields.len())?;
    let mut kind = None;
    for (&slot, field) in rev.slots.iter().zip(fields) {
        let value = field.trim();
        match slot {
            Field(form::F_FORM_TYPE) => {
                kind = match form::FORM_TYPE_VALUES.from_brace(value) {
                    Some(form::MANAGED_FORM) => Some(DeclaredFormType::Managed),
                    Some(form::ORDINARY_FORM) => Some(DeclaredFormType::Ordinary),
                    _ if direct => return None,
                    _ => None,
                };
            }
            Field(form::F_INCLUDE_HELP_IN_CONTENTS) if direct => {
                parse_1c_bool_flag(value)?;
            }
            Field(form::F_USE_PURPOSES) if direct || rev.revision_tag == form::LEGACY_FORM_TAG => {
                // Only this counted field needs a tree. The same IR reader
                // validates its class, entry count and codes during export.
                let purposes = ibcmd_restructure::brace::parse_row_strict(value.as_bytes()).ok()?;
                let schema = ibcmd_format_schema::ResolvedSchema::resolve_cached(
                    ibcmd_format_schema::ObjectKind::FormDescriptor,
                    ibcmd_format_schema::ProfileId::V8_3_27,
                );
                ibcmd_ir::brace_codec::decode_record_field(
                    &purposes,
                    schema.field(form::F_USE_PURPOSES)?,
                    &ibcmd_ir::ir::MapResolver::default(),
                )
                .ok()?;
            }
            Field(form::F_USE_IN_INTERFACE_COMPATIBILITY_MODE) if direct => {
                form::INTERFACE_COMPATIBILITY_MODE_VALUES.from_brace(value)?;
            }
            Field(
                ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR,
            ) => {
                ibcmd_format_schema::md_object::ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR_VALUES
                    .from_brace(value)?;
            }
            ConstDefault(expected) if value != expected => return None,
            _ => {}
        }
    }
    let header = *rev.slot(fields, ibcmd_format_schema::SlotAccounting::Header)?;
    Some(FormDeclaration { kind, header })
}

pub(super) fn owned_form_uuid_values_matching(
    text: &str,
    allowed_refs: &BTreeSet<String>,
) -> Option<BTreeSet<String>> {
    owned_form_uuid_values_matching_in_text_order(text, allowed_refs)
        .map(|values| values.into_iter().collect())
}

pub(super) fn owned_form_uuid_values_matching_in_text_order(
    text: &str,
    allowed_refs: &BTreeSet<String>,
) -> Option<Vec<String>> {
    counted_uuid_values_in_text_order(text, allowed_refs)
}

fn counted_uuid_values_in_text_order(
    text: &str,
    allowed_refs: &BTreeSet<String>,
) -> Option<Vec<String>> {
    let mut refs = Vec::new();
    let mut seen = BTreeSet::new();
    collect_counted_uuid_block_refs(text, allowed_refs, &mut refs, &mut seen).then_some(refs)
}

fn collect_counted_uuid_block_refs(
    text: &str,
    allowed_refs: &BTreeSet<String>,
    refs: &mut Vec<String>,
    seen: &mut BTreeSet<String>,
) -> bool {
    let mut offset = 0usize;
    let mut found_block = false;
    while let Some(relative_index) = text[offset..].find('{') {
        let block_start = offset + relative_index;
        offset = block_start + 1;

        let marker_start = block_start + 1;
        let marker_end = marker_start + 36;
        let Some(marker) = text.get(marker_start..marker_end) else {
            continue;
        };
        if !is_uuid_like_ascii(marker.as_bytes()) {
            continue;
        }
        if text.as_bytes().get(marker_end).copied() != Some(b',') {
            continue;
        }

        let Some(block_end) = scan_1c_braced_value(text, block_start) else {
            continue;
        };
        let Some(fields) = split_1c_braced_fields(&text[block_start..block_end], 0) else {
            continue;
        };
        if fields.first().map(|field| field.trim()) != Some(marker) {
            continue;
        }
        let Some(count) = fields
            .get(1)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        let mut block_ref_count = 0usize;
        for field in fields.iter().skip(2).take(count) {
            let value = field.trim().trim_matches('"').to_ascii_lowercase();
            if is_uuid_like_ascii(value.as_bytes()) && allowed_refs.contains(&value) {
                block_ref_count += 1;
                if seen.insert(value.clone()) {
                    refs.push(value);
                }
            }
        }
        found_block |= block_ref_count > 0;
    }

    found_block
}
pub(super) fn metadata_kind_uses_simple_form_template_child_objects(kind: &str) -> bool {
    matches!(
        kind,
        "AccumulationRegister"
            | "AccountingRegister"
            | "BusinessProcess"
            | "CalculationRegister"
            | "DocumentJournal"
            | "ExchangePlan"
            | "InformationRegister"
            | "SettingsStorage"
            | "Task"
    )
}
pub(super) fn form_source_reference_name(form_ref: &FormSourceReference) -> Option<String> {
    let path = &form_ref.relative_path;
    let name = path.file_stem()?.to_str()?;
    if kind_of_collection(path.parent()?.to_str()?) == Some(COMMON_FORM_KIND) {
        return Some(format!("{COMMON_FORM_KIND}.{name}"));
    }
    let owner = form_owner_reference_name(form_ref)?;
    Some(format!("{owner}.Form.{name}"))
}

pub(super) fn form_owner_reference_name(form_ref: &FormSourceReference) -> Option<String> {
    let forms = form_ref.relative_path.parent()?;
    if kind_of_collection(forms.file_name()?.to_str()?) != Some(FORM_KIND) {
        return None;
    }
    source_owner_reference_name(forms.parent()?)
}

/// Forms and templates share the same owner directory, including the
/// complete chain through an external source, cube and dimension table.
pub(super) fn source_owner_reference_name(directory: &Path) -> Option<String> {
    let mut parts = directory.iter();
    let folder = parts.next()?.to_str()?;
    let name = parts.next()?.to_str()?;
    if folder != ibcmd_schema::external_data_source::COLLECTION {
        let kind = metadata_kind_for_source_folder(folder)?;
        return parts.next().is_none().then(|| format!("{kind}.{name}"));
    }

    use ibcmd_schema::external_data_source::KIND;
    use ibcmd_schema::external_data_source_children::{
        CUBE_KIND, DIMENSION_TABLE_KIND, TABLE_KIND,
    };

    let mut parent = KIND;
    let mut owner = format!("{parent}.{name}");
    while let Some(child) = parts.next() {
        let kind = kind_of_collection(child.to_str()?)?;
        if !matches!(
            (parent, kind),
            (KIND, CUBE_KIND | TABLE_KIND) | (CUBE_KIND, DIMENSION_TABLE_KIND)
        ) {
            return None;
        }
        parent = kind;
        let child_name = parts.next()?.to_str()?;
        owner.push_str(&format!(".{kind}.{child_name}"));
    }
    Some(owner)
}

pub(super) fn metadata_kind_for_source_folder(folder: &str) -> Option<&'static str> {
    match folder {
        "Catalogs" => Some("Catalog"),
        "Documents" => Some("Document"),
        "DocumentJournals" => Some("DocumentJournal"),
        "Enums" => Some("Enum"),
        "Reports" => Some("Report"),
        "DataProcessors" => Some("DataProcessor"),
        "InformationRegisters" => Some("InformationRegister"),
        "AccumulationRegisters" => Some("AccumulationRegister"),
        "AccountingRegisters" => Some("AccountingRegister"),
        "CalculationRegisters" => Some("CalculationRegister"),
        "ChartsOfAccounts" => Some("ChartOfAccounts"),
        "ChartsOfCharacteristicTypes" => Some("ChartOfCharacteristicTypes"),
        "ChartsOfCalculationTypes" => Some("ChartOfCalculationTypes"),
        "BusinessProcesses" => Some("BusinessProcess"),
        "Tasks" => Some("Task"),
        "ExchangePlans" => Some("ExchangePlan"),
        "SettingsStorages" => Some("SettingsStorage"),
        // Same 18-family list metadata_kind_can_own_forms carries (see its
        // doc comment) -- folder name here, not the "FilterCriterion" kind
        // token that owns forms. Missing this entry turned the ERP УХ
        // FilterCriteria/<owner>/Forms/ФормаСписка.xml fix into a fatal
        // `cf export` abort ("form <uuid> has no canonical metadata
        // reference", write_config_dump_info in config_dump_info.rs) instead
        // of a routed form, because form_source_reference_name synthesizes
        // the ConfigDumpInfo.xml canonical reference from this map.
        "FilterCriteria" => Some("FilterCriterion"),
        _ => None,
    }
}

/// The form's own declared form-type discriminator.
///
/// Slot 3 of a form's `{13,<header>,<includeHelp>,<formType>,<usePurposes>}`
/// metadata block carries it: `1` for a managed form, `0` for an ordinary
/// one. Measured over every form of all eight stand corpora (22,646 forms:
/// `ws` 0, `wms` 5, `mdm` 12, `sslbase` 909, `ssl` 1,163, `do` 2,350,
/// `ut` 5,201, `uh` 13,006) the slot is always present and never holds any
/// other value, and its `0` occurs on exactly the nine forms whose native
/// declaration says `<FormType>Ordinary</FormType>` -- all nine in ERP УХ
/// 3.2.12.6. See `docs/evidence/uh-ordinary-form-body-20260826.md`.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum DeclaredFormType {
    Managed,
    Ordinary,
}

impl DeclaredFormType {
    pub fn xml_name(self) -> &'static str {
        match self {
            Self::Managed => "Managed",
            Self::Ordinary => "Ordinary",
        }
    }
}

pub(super) fn row_form_declaration<'a>(text: &'a str, uuid: &str) -> Option<FormDeclaration<'a>> {
    let text = text.trim_start_matches('\u{feff}');
    match parse_metadata_object_code(text)? {
        0 | 1 | 4 | 13 => wrapped_form_declaration(text, uuid),
        12 | 14 | 15 => direct_form_declaration(text, uuid),
        _ => None,
    }
}

pub(super) fn parse_declared_form_type(text: &str, uuid: &str) -> Option<DeclaredFormType> {
    row_form_declaration(text, uuid)?.kind
}

/// Unfamiliar form declarations cannot participate in a type-update proof.
pub fn declared_form_type_for_dependency_scan(
    text: &str,
    uuid: &str,
) -> Result<Option<DeclaredFormType>> {
    match row_form_declaration(text, uuid) {
        Some(FormDeclaration { kind: None, .. }) => {
            bail!("form body has no recognized declaration")
        }
        Some(declaration) => Ok(declaration.kind),
        None => Ok(None),
    }
}
