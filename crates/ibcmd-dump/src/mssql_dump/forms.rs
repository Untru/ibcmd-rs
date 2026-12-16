use super::*;

pub(super) fn is_form_metadata_text(text: &str, uuid: &str) -> bool {
    matches!(parse_metadata_object_code(text), Some(0 | 1 | 4 | 13))
        && (contains_wrapped_metadata_object_code(text, 13, uuid)
            || contains_wrapped_metadata_object_code(text, 14, uuid)
            || contains_wrapped_metadata_object_code(text, 15, uuid))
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
    let parts = form_ref
        .relative_path
        .iter()
        .filter_map(|part| part.to_str())
        .collect::<Vec<_>>();
    if parts.len() == 2 && parts.first() == Some(&"CommonForms") {
        let form_name = Path::new(parts[1]).file_stem()?.to_str()?;
        return Some(format!("CommonForm.{form_name}"));
    }
    if parts.len() == 4 && parts.get(2) == Some(&"Forms") {
        let owner_kind = metadata_kind_for_source_folder(parts[0])?;
        let owner_name = parts[1];
        let form_name = Path::new(parts[3]).file_stem()?.to_str()?;
        return Some(format!("{owner_kind}.{owner_name}.Form.{form_name}"));
    }
    None
}
pub(super) fn form_owner_reference_name(form_ref: &FormSourceReference) -> Option<String> {
    let reference = form_source_reference_name(form_ref)?;
    let parts = reference.split('.').collect::<Vec<_>>();
    match parts.as_slice() {
        [owner_kind, owner_name, "Form", _] => Some(format!("{owner_kind}.{owner_name}")),
        _ => None,
    }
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

/// Reads slot 3 of the form's own metadata block. `None` means the record
/// declared no form type this reader can name, which the callers turn into a
/// typed refusal rather than into an assumed `Managed`.
pub(super) fn parse_declared_form_type(text: &str, uuid: &str) -> Option<DeclaredFormType> {
    let (form_fields, _) = form_metadata_fields_and_extended_presentation_from_text(text, uuid)?;
    match form_fields.get(3).map(|field| field.trim()) {
        Some("0") => Some(DeclaredFormType::Ordinary),
        Some("1") => Some(DeclaredFormType::Managed),
        _ => None,
    }
}

/// Identifies the form storage declared by a descriptor with a body.
/// Unfamiliar form declarations cannot participate in a type-update proof.
pub fn declared_form_type_for_dependency_scan(
    text: &str,
    uuid: &str,
) -> Result<Option<DeclaredFormType>> {
    match parse_declared_form_type(text, uuid) {
        Some(kind) => Ok(Some(kind)),
        None if is_form_metadata_text(text, uuid)
            || is_direct_code14_form_metadata_text(text, uuid) =>
        {
            bail!("form body has no recognized declaration")
        }
        None => Ok(None),
    }
}

fn form_metadata_fields_and_extended_presentation_from_text<'a>(
    text: &'a str,
    uuid: &str,
) -> Option<(Vec<&'a str>, Option<&'a str>)> {
    form_metadata_fields_and_extended_presentation_in_block(
        text.trim_start_matches('\u{feff}'),
        uuid,
    )
}

fn form_metadata_fields_and_extended_presentation_in_block<'a>(
    block: &'a str,
    uuid: &str,
) -> Option<(Vec<&'a str>, Option<&'a str>)> {
    let fields = split_1c_braced_fields(block, 0)?;
    if ibcmd_schema::metadata_child_storage_facts::FormMetadataRecordLayout::from_fields(&fields)
        .is_some_and(|layout| match layout.application_purposes_slot {
            Some(slot) => direct_form_application_purposes_are_valid(fields[slot]),
            None => true,
        })
        && metadata_header_field_index(&fields, uuid).is_some()
    {
        return Some((fields, None));
    }

    for (index, field) in fields.iter().enumerate() {
        let Some(child_fields) = split_1c_braced_fields(field.trim(), 0) else {
            continue;
        };
        if ibcmd_schema::metadata_child_storage_facts::FormMetadataRecordLayout::from_fields(
            &child_fields,
        )
        .is_some_and(|layout| match layout.application_purposes_slot {
            Some(slot) => direct_form_application_purposes_are_valid(child_fields[slot]),
            None => true,
        }) && metadata_header_field_index(&child_fields, uuid).is_some()
        {
            let extended_presentation = fields
                .get(index + 1)
                .copied()
                .filter(|field| split_1c_braced_fields(field.trim(), 0).is_some());
            return Some((child_fields, extended_presentation));
        }
    }

    for field in fields {
        if !field.trim_start().starts_with('{') {
            continue;
        }
        if let Some(found) =
            form_metadata_fields_and_extended_presentation_in_block(field.trim(), uuid)
        {
            return Some(found);
        }
    }
    None
}
