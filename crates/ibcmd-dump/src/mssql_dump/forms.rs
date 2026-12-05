use super::*;

pub(super) type OwnedResourceRefs<'a> = (
    &'a BTreeMap<String, FormSourceReference>,
    &'a BTreeMap<String, TemplateSourceReference>,
);

pub(super) fn is_form_metadata_text(text: &str, uuid: &str) -> bool {
    matches!(parse_metadata_object_code(text), Some(0 | 1 | 4 | 13))
        && (contains_wrapped_metadata_object_code(text, 13, uuid)
            || contains_wrapped_metadata_object_code(text, 14, uuid))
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
pub(super) fn simple_metadata_form_template_child_objects_xml(
    kind: &str,
    owner_folder: &str,
    owner_name: &str,
    text: &str,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
) -> String {
    if !metadata_kind_uses_simple_form_template_child_objects(kind) {
        return String::new();
    }

    let mut xml = String::new();
    for form in owned_metadata_form_names_in_text_order(text, owner_folder, owner_name, form_refs) {
        xml.push_str(&format!(
            "\t\t\t<Form>{}</Form>\r\n",
            escape_xml_element_text(&form)
        ));
    }
    for template in
        owned_metadata_template_names_in_text_order(text, owner_folder, owner_name, template_refs)
    {
        xml.push_str(&format!(
            "\t\t\t<Template>{}</Template>\r\n",
            escape_xml_element_text(&template)
        ));
    }
    xml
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

/// Bind the schema-declared direct Template collection to canonical owner
/// paths. Unlike a counted-UUID scan, an arbitrary referenced identifier in
/// the owner's properties cannot become a child Template.
pub(super) fn strict_reference_owner_templates(
    kind: &str,
    text: &str,
    owner_name: &str,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
) -> Option<Vec<String>> {
    use ibcmd_metadata_model::metadata_model::export::object_names;
    use ibcmd_restructure::{
        brace::parse_row_strict,
        descriptor::{Coll, owner_collections, validate_complete_member_collections},
    };
    let tree = parse_row_strict(text.as_bytes()).ok()?;
    validate_complete_member_collections(kind, &tree).ok()?;
    let collections = owner_collections(kind, &tree).ok()?;
    let names = object_names(kind, &tree).ok()?;
    if names.full_name != format!("{kind}.{owner_name}") {
        return None;
    }
    let mut reserved = BTreeSet::from([names.uuid.to_ascii_lowercase()]);
    reserved.extend(
        names
            .children
            .into_iter()
            .map(|(_, id)| id.to_ascii_lowercase()),
    );
    reserved.extend(names.types.into_iter().flat_map(|item| {
        [
            item.type_id.to_ascii_lowercase(),
            item.value_id.to_ascii_lowercase(),
        ]
    }));
    for (_, _, values) in collections
        .iter()
        .filter(|(_, collection, _)| matches!(collection, Coll::Forms))
    {
        for value in *values {
            reserved.insert(value.as_atom()?.to_ascii_lowercase());
        }
    }
    let (_, _, values) = collections
        .iter()
        .find(|(_, collection, _)| matches!(collection, Coll::Templates))?;
    let ids = values
        .iter()
        .map(|value| {
            let id =
                parse_information_register_non_zero_uuid(value.as_atom()?)?.to_ascii_lowercase();
            reserved.insert(id.clone()).then_some(id)
        })
        .collect::<Option<Vec<_>>>()?;
    let references = template_refs
        .iter()
        .map(|(uuid, reference)| owner_graph::OwnedTemplateReference {
            uuid,
            kind: reference.kind,
            relative_path: &reference.relative_path,
            canonical_reference: template_source_reference_name(reference),
        })
        .collect::<Vec<_>>();
    owner_graph::resolve_owned_template_names(
        kind,
        metadata_source_folder_for_kind(kind)?,
        owner_name,
        OWNER_GRAPH_TEMPLATE_FOLDER,
        OWNER_GRAPH_TEMPLATE_KIND,
        &ids,
        &references,
    )
}
pub(super) fn owned_metadata_form_names_in_text_order(
    text: &str,
    owner_folder: &str,
    owner_name: &str,
    form_refs: &BTreeMap<String, FormSourceReference>,
) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    let known_form_uuids = form_refs.keys().cloned().collect::<BTreeSet<_>>();
    if let Some(form_uuids) = owned_form_uuid_values_matching_in_text_order(text, &known_form_uuids)
    {
        for uuid in form_uuids {
            let Some(form_ref) = form_refs.get(&uuid) else {
                continue;
            };
            if form_ref.kind != "Form"
                || !is_owned_metadata_child_path(
                    &form_ref.relative_path,
                    owner_folder,
                    owner_name,
                    "Forms",
                )
            {
                continue;
            }
            let Some(name) = source_path_file_stem(&form_ref.relative_path) else {
                continue;
            };
            if seen.insert(name.clone()) {
                names.push(name);
            }
        }
    }

    let mut path_names = form_refs
        .values()
        .filter(|form_ref| {
            form_ref.kind == "Form"
                && is_owned_metadata_child_path(
                    &form_ref.relative_path,
                    owner_folder,
                    owner_name,
                    "Forms",
                )
        })
        .filter_map(|form_ref| {
            source_path_file_stem(&form_ref.relative_path)
                .map(|name| (form_ref.relative_path.clone(), name))
        })
        .collect::<Vec<_>>();
    path_names.sort_by(|(left_path, _), (right_path, _)| left_path.cmp(right_path));
    for (_, name) in path_names {
        if seen.insert(name.clone()) {
            names.push(name);
        }
    }

    names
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
    super::eds_export::owned_member_reference(
        &form_ref.relative_path,
        ibcmd_schema::external_data_source_children::FORM_KIND,
    )
    .map(|(_, reference)| reference)
}
pub(super) fn form_owner_reference_name(form_ref: &FormSourceReference) -> Option<String> {
    let reference = form_source_reference_name(form_ref)?;
    let parts = reference.split('.').collect::<Vec<_>>();
    match parts.as_slice() {
        [owner_kind, owner_name, "Form", _] => Some(format!("{owner_kind}.{owner_name}")),
        _ => super::eds_export::owned_member_reference(
            &form_ref.relative_path,
            ibcmd_schema::external_data_source_children::FORM_KIND,
        )
        .map(|(owner, _)| owner),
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

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct FormMetadataProperties {
    pub(super) interface_mode: &'static str,
    pub(super) include_help_in_contents: bool,
    pub(super) use_purposes: Vec<&'static str>,
    pub(super) use_standard_commands: bool,
    pub(super) extended_presentation_present: bool,
    pub(super) extended_presentation: Vec<(String, String)>,
    pub(super) explanation: Vec<(String, String)>,
}

impl Default for FormMetadataProperties {
    fn default() -> Self {
        Self {
            interface_mode: ibcmd_schema::external_named::FORM_INTERFACE_COMPATIBILITY_DEFAULT,
            include_help_in_contents: false,
            use_purposes: default_form_use_purposes(),
            use_standard_commands: false,
            extended_presentation_present: false,
            extended_presentation: Vec::new(),
            explanation: Vec::new(),
        }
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
    pub(super) const fn xml_name(self) -> &'static str {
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

pub(super) fn parse_form_metadata_properties_from_text(
    text: &str,
    kind: &str,
    uuid: &str,
) -> Option<FormMetadataProperties> {
    let mut properties = FormMetadataProperties::default();
    if let Some((form_fields, form_extended_presentation)) =
        form_metadata_fields_and_extended_presentation_from_text(text, uuid)
    {
        properties.interface_mode =
            ibcmd_schema::metadata_child_storage_facts::FormMetadataRecordLayout::interface_mode(
                &form_fields,
            )?;
        properties.include_help_in_contents =
            parse_1c_bool_field(form_fields.get(2).copied()).unwrap_or(false);
        properties.use_purposes = parse_form_use_purposes(form_fields.get(4).copied())
            .unwrap_or_else(default_form_use_purposes);
        if kind == "Form"
            && let Some(extended_presentation) = form_extended_presentation
        {
            properties.extended_presentation_present = true;
            properties.extended_presentation = parse_1c_synonyms(extended_presentation);
        }
    }

    if kind == "CommonForm"
        && let Some(common_form_fields) = metadata_object_fields(text)
        && common_form_fields.first().map(|field| field.trim()) == Some("4")
    {
        properties.extended_presentation =
            parse_1c_synonyms(common_form_fields.get(2).copied().unwrap_or("{0}"));
        properties.explanation =
            parse_1c_synonyms(common_form_fields.get(3).copied().unwrap_or("{0}"));
        properties.use_standard_commands =
            parse_1c_bool_field(common_form_fields.get(4).copied()).unwrap_or(false);
    }

    Some(properties)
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

fn parse_form_use_purposes(value: Option<&str>) -> Option<Vec<&'static str>> {
    let fields = split_1c_braced_fields(value?, 0)?;
    let mut purposes = Vec::new();
    for field in fields.iter().skip(1) {
        let item_fields = split_1c_braced_fields(field, 0)?;
        let purpose = match parse_1c_u32_field(item_fields.last().copied())? {
            1 => "PlatformApplication",
            2 => "MobilePlatformApplication",
            _ => continue,
        };
        purposes.push(purpose);
    }
    (!purposes.is_empty()).then_some(purposes)
}

fn default_form_use_purposes() -> Vec<&'static str> {
    vec!["PlatformApplication", "MobilePlatformApplication"]
}

pub(super) fn format_form_source_xml(
    kind: &str,
    header: &MetadataHeader,
    properties: &FormMetadataProperties,
    form_type: DeclaredFormType,
    source_version: InfobaseConfigSourceVersion,
) -> String {
    let palette_namespace = if source_version == InfobaseConfigSourceVersion::V2_21 {
        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\""
    } else {
        ""
    };
    let mut xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\"{palette_namespace} xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{version}\">\r\n\
\t<{kind} uuid=\"{uuid}\">\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>{name}</Name>\r\n",
        palette_namespace = palette_namespace,
        version = source_version.as_str(),
        uuid = escape_xml_text(&header.uuid),
        name = escape_xml_text(&header.name),
    );
    if header.synonyms.is_empty() {
        xml.push_str("\t\t\t<Synonym/>\r\n");
    } else {
        xml.push_str("\t\t\t<Synonym>\r\n");
        for (lang, content) in &header.synonyms {
            xml.push_str("\t\t\t\t<v8:item>\r\n");
            xml.push_str(&format!(
                "\t\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
                escape_xml_element_text(lang)
            ));
            xml.push_str(&format!(
                "\t\t\t\t\t<v8:content>{}</v8:content>\r\n",
                escape_xml_element_text(content)
            ));
            xml.push_str("\t\t\t\t</v8:item>\r\n");
        }
        xml.push_str("\t\t\t</Synonym>\r\n");
    }
    if header.comment.is_empty() {
        xml.push_str("\t\t\t<Comment/>\r\n");
    } else {
        xml.push_str(&format!(
            "\t\t\t<Comment>{}</Comment>\r\n",
            escape_xml_element_text(&header.comment)
        ));
    }
    xml.push_str(&format!(
        "\t\t\t<FormType>{}</FormType>\r\n\
\t\t\t<IncludeHelpInContents>{}</IncludeHelpInContents>\r\n\
\t\t\t<UsePurposes>\r\n",
        form_type.xml_name(),
        xml_bool(properties.include_help_in_contents)
    ));
    for purpose in &properties.use_purposes {
        xml.push_str(&format!(
            "\t\t\t\t<v8:Value xsi:type=\"app:ApplicationUsePurpose\">{}</v8:Value>\r\n",
            escape_xml_element_text(purpose)
        ));
    }
    xml.push_str("\t\t\t</UsePurposes>\r\n");
    if source_version == InfobaseConfigSourceVersion::V2_21 {
        xml.push_str(&format!(
            "\t\t\t<UseInInterfaceCompatibilityMode>{}</UseInInterfaceCompatibilityMode>\r\n",
            properties.interface_mode
        ));
    }
    if kind == "CommonForm" {
        xml.push_str(&format!(
            "\t\t\t<UseStandardCommands>{}</UseStandardCommands>\r\n",
            xml_bool(properties.use_standard_commands)
        ));
        push_localized_property(
            &mut xml,
            "\t\t\t",
            "ExtendedPresentation",
            &properties.extended_presentation,
        );
        push_localized_property(&mut xml, "\t\t\t", "Explanation", &properties.explanation);
    } else if kind == "Form"
        && (properties.extended_presentation_present
            || !properties.extended_presentation.is_empty())
    {
        push_localized_property(
            &mut xml,
            "\t\t\t",
            "ExtendedPresentation",
            &properties.extended_presentation,
        );
    }
    xml.push_str(&format!(
        "\t\t</Properties>\r\n\
\t</{kind}>\r\n\
</MetaDataObject>"
    ));
    xml
}
