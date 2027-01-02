use super::eds_export::SourceRows;
use super::model_export::{DescriptorInput, DescriptorInputs};
use super::{
    BTreeMap, BTreeSet, ConfigRow, ConfigurationContainedObject, ConfigurationFamily,
    ConfigurationRootChildObject, ConfigurationRootLayout, ConstantValueType,
    DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_NAME, DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_UUID,
    DefinedTypeIndexFields, FormSourceReference, InfobaseConfigSourceVersion,
    InformationRegisterFieldReference, InformationRegisterFieldReferenceIndex,
    InformationRegisterMasterDimensionIndex, MetadataCommandReference, MetadataHeader,
    MetadataObjectReferenceIndexes, MetadataTextRow, MetadataTypeSetLeafIndex, OwnerFields, Path,
    PathBuf, Result, SourceAsset, SourceAssetKind, StandaloneContentReferences,
    SubsystemSourceReference, TemplateSourceReference, WEB_SERVICE_PARAMETER_COLLECTION_UUID,
    build_metadata_text_rows, builtin_type_reference,
    chart_of_characteristic_types_declared_value_types, enclosing_metadata_header_for_code,
    form_source_reference_name, indexed_owner_fields, inflate_raw_deflate,
    information_register_uuid_is_zero, is_form_metadata_text, is_metadata_header_marker,
    is_offset_inside_attribute_body, is_offset_inside_metadata_object_code, is_uuid_text,
    looks_like_graphical_scheme_blob_text, metadata_header_field_index,
    metadata_kind_can_own_forms, metadata_kind_can_own_templates,
    metadata_object_field_candidates_around_header, metadata_object_fields,
    metadata_reference_collection_len, metadata_source_for_object_text, metadata_source_for_text,
    nested_command_headers_for_owner_from_text, nested_headers_with_offsets_from_text,
    nested_metadata_headers_from_text, nested_web_service_operation_headers_from_text,
    owned_form_uuid_values_matching, parallel, parse_1c_bool_field, parse_1c_quoted_string,
    parse_chart_direct_object_reference, parse_document_journal_registered_documents,
    parse_exchange_plan_u32, parse_generated_metadata_reference_owner, parse_help_blob_pages,
    parse_http_service_url_templates_from_text, parse_information_register_child_value_types,
    parse_information_register_dimension_payload, parse_information_register_non_zero_uuid,
    parse_information_register_owner_fields, parse_information_register_owner_header,
    parse_information_register_uuid, parse_metadata_child_value_types_with_builtin,
    parse_metadata_header_from_text, parse_metadata_object_code, parse_non_zero_uuid,
    parse_uuid_field, preceding_metadata_header_for_code, register_brace_jumps,
    register_child_object_tag, sanitize_source_path_segment, scan_1c_braced_value,
    source_owner_reference_name, split_1c_braced_fields, split_information_register_braced_fields,
    uuid_like_values,
};
use ibcmd_format_schema::configuration_root::{
    ROOT_ENVELOPE_TAG, ROOT_NON_SECTION_FIELDS, ROOT_SECTIONS, root_class_kind,
};
use ibcmd_format_schema::{basic_db_object as db, catalog, constant, enum_object, queue};
use rayon::prelude::{IndexedParallelIterator, IntoParallelRefIterator, ParallelIterator};

#[allow(dead_code)]
pub(super) fn build_metadata_command_reference_index(
    rows: &[ConfigRow],
) -> BTreeMap<String, MetadataCommandReference> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_metadata_command_reference_index_from_texts(&metadata_texts)
}

pub(super) fn build_metadata_command_reference_index_from_texts(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, MetadataCommandReference> {
    build_metadata_command_reference_index_from_sources(&SourceRows::new(rows, None))
}

pub(super) fn build_metadata_command_reference_index_from_sources(
    sources: &SourceRows<'_>,
) -> BTreeMap<String, MetadataCommandReference> {
    let rows = sources.texts;
    // Read in parallel, inserted in row order.
    let per_row = |row: &MetadataTextRow| {
        if !sources.may_own(row) {
            return None;
        }
        let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
            return None;
        };
        let _brace_jumps = register_brace_jumps([row.text.as_str()]);
        let owner = command_owner_fields(kind, &row.text, header);
        let field = |id| owner.as_ref()?.get(id);
        let use_standard_commands =
            metadata_use_standard_commands(kind, &row.text, owner.as_ref()).unwrap_or(true);
        // An unresolved member still counts. Only a proven empty collection
        // suppresses CreateBasedOn or OpenByOwner.
        let based_on_declared = field(db::F_BASED_ON).and_then(metadata_reference_collection_len);
        let owners_declared = field(catalog::F_OWNERS).and_then(metadata_reference_collection_len);
        use ibcmd_format_schema::information_register::{F_WRITE_MODE, WRITE_MODE_VALUES};
        let recorder_subordinate = field(F_WRITE_MODE)
            .and_then(|raw| WRITE_MODE_VALUES.from_brace(raw.trim())?.xml)
            .map(|mode| mode == "RecorderSubordinate");
        Some((
            row.file_name.clone(),
            MetadataCommandReference {
                kind: kind.to_string(),
                name: header.name.clone(),
                use_standard_commands,
                based_on_declared,
                owners_declared,
                recorder_subordinate,
            },
        ))
    };
    let found = parallel::install(|| rows.par_iter().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().map(per_row).collect());
    let mut index = BTreeMap::new();
    for (file_name, reference) in found.into_iter().flatten() {
        index.insert(file_name, reference);
    }
    index
}

/// The command index reads only the properties it needs. Reports and
/// processors may expose them without a complete descriptor. Keep the
/// processor index limited to its current revision.
fn command_owner_fields<'a>(
    kind: &str,
    text: &'a str,
    header: &MetadataHeader,
) -> Option<OwnerFields<'a>> {
    use ibcmd_format_schema::{data_processor, report};
    match kind {
        "InformationRegister" => parse_information_register_owner_fields(text, header),
        "Constant" => constant_owner_fields(text, &header.uuid),
        "Report" | "DataProcessor" => {
            let owner = metadata_object_fields(text)?;
            let tag = owner.first()?.trim();
            let revision = if kind == "Report" {
                report::OWNER_REVISIONS
                    .iter()
                    .find(|r| r.revision_tag == tag)?
            } else {
                let revision = &data_processor::BASE.revision;
                (revision.revision_tag == tag).then_some(revision)?
            };
            Some(OwnerFields { revision, owner })
        }
        _ => indexed_owner_fields(kind, text, header),
    }
}

fn constant_owner_fields<'a>(text: &'a str, uuid: &str) -> Option<OwnerFields<'a>> {
    let revision = &constant::BASE.revision;
    let marker = text.find(&format!("{{1,0,{uuid}}}"))?;
    let start = text[..marker].rfind(&format!("{{{},", revision.revision_tag))?;
    let owner = split_1c_braced_fields(text, start)?;
    Some(OwnerFields { revision, owner })
}

/// `Document` and `Report` were added on a corpus-wide census rather than a
/// single file. Every `code:uuid` sentinel the platform writes in a
/// `Ext/CommandInterface.xml` of ERP УХ 3.2.12.6 belongs to one of four kinds
/// -- `Catalog` (6 targets), `InformationRegister` (12), `Document` (5),
/// `Report` (2) -- and the first two were the only ones this function could
/// answer for, so the last two synthesized a `.StandardCommand.X` name over
/// the platform's sentinel in seven `Subsystems/.../Ext/CommandInterface.xml`
/// files. The converse direction is clean across the whole stand: over ERP УХ,
/// UT, Документооборот and БСП demo, of the 904 documents and reports that
/// declare `<UseStandardCommands>false</UseStandardCommands>` not one is named
/// with a `.StandardCommand.` anywhere in the platform's own trees, so reading
/// the declaration can only remove synthesized names the platform never wrote.
fn metadata_use_standard_commands(
    kind: &str,
    text: &str,
    owner: Option<&OwnerFields<'_>>,
) -> Option<bool> {
    if kind == "CommonForm" {
        let fields = metadata_object_fields(text)?;
        let wrapper =
            ibcmd_format_schema::basic_form::common_form_wrapper(&fields, |raw| Some(raw.trim()))?;
        return parse_1c_bool_field(Some(wrapper.commands));
    }
    let fields = owner?;
    if kind == "Constant" {
        return parse_1c_bool_field(fields.get(constant::F_USE_STANDARD_COMMANDS));
    }
    if kind == "BusinessProcess" {
        // Only BasedOn is evidenced for the business process command index.
        return None;
    }
    let uses = parse_1c_bool_field(fields.get(db::F_USE_STANDARD_COMMANDS))?;
    // A processor has no Open command without a default form.
    Some(
        uses && (kind != "DataProcessor"
            || parse_non_zero_uuid(fields.get(db::F_DEFAULT_FORM)?.trim()).is_some()),
    )
}

#[cfg(test)]
#[test]
fn metadata_command_reference_index_preserves_partial_owner_boundaries() {
    let header = MetadataHeader {
        uuid: "11111111-1111-4111-8111-111111111111".into(),
        name: "Sample".into(),
        synonyms: Vec::new(),
        comment: String::new(),
    };
    let commands = |kind: &str, body: &str| {
        let text = format!("{{1,{{{body}}},0}}");
        let fields = command_owner_fields(kind, &text, &header);
        metadata_use_standard_commands(kind, &text, fields.as_ref())
    };
    for tag in ["19", "20", "21"] {
        assert_eq!(
            commands("Report", &format!("{tag},0,0,0,0,0,0,0")),
            Some(false)
        );
    }
    assert_eq!(commands("Report", "20,0,0,0,0,0,0"), None);
    assert_eq!(commands("Report", "22,0,0,0,0,0,0,1"), None);
    let form = "22222222-2222-4222-8222-222222222222";
    let nil = "00000000-0000-0000-0000-000000000000";
    assert_eq!(
        commands("DataProcessor", &format!("17,0,0,0,{form},1")),
        Some(true)
    );
    assert_eq!(
        commands("DataProcessor", &format!("17,0,0,0,{nil},1")),
        Some(false)
    );
    assert_eq!(
        commands("DataProcessor", &format!("16,0,0,0,{form},0")),
        None
    );
    assert_eq!(commands("CommonForm", "4,{13},{0},{0},0,0"), Some(false));
    assert_eq!(commands("CommonForm", "4,{13},{0},{0},2"), None);
}

#[cfg(test)]
#[test]
fn compact_catalog_indexes_follow_the_owner_graph_shape() {
    use super::{metadata_text_row_from_text, tests::catalog_metadata_text_for_test};
    let id = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    for tag in ["56", "57"] {
        let text = catalog_metadata_text_for_test(tag, id, "Products", &[], &[]);
        let header = parse_metadata_header_from_text(&text, id).unwrap();
        let root = split_1c_braced_fields(&text, 0).unwrap();
        let mut owner = metadata_object_fields(&text).unwrap();
        for arity in 59..=63 {
            owner.resize(arity, "0");
            let body = format!("{{{}}}", owner.join(","));
            let full = text.replacen(root[1], &body, 1);
            assert_eq!(
                command_owner_fields("Catalog", &full, &header).is_some(),
                arity == 61
            );

            let compact = format!("{{1,{body}}}");
            if !(60..=62).contains(&arity) {
                assert!(command_owner_fields("Catalog", &compact, &header).is_none());
                continue;
            }
            let row = metadata_text_row_from_text(id, compact).unwrap();
            let commands = build_metadata_command_reference_index_from_texts(&[row]);
            let command = &commands[id];
            assert!(!command.use_standard_commands, "tag {tag}, arity {arity}");
            assert_eq!(command.owners_declared, Some(0));
            assert_eq!(command.based_on_declared, Some(0));
        }
    }
}

#[cfg(test)]
#[test]
fn catalog_owner_chain_requires_one_resolved_catalog_reference() {
    use super::{metadata_text_row_from_text, tests::catalog_metadata_text_for_test};
    let child = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let owner = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
    let class = ibcmd_format_schema::DESIGN_TIME_REFERENCE_CLASS_ID.to_uppercase();
    let member = format!(r##"{{"#",{class},{{1,{}}}}}"##, owner.to_uppercase());
    let valid = format!("{{0,1,{member}}}");
    let read = |list: &str| {
        let parent = catalog_metadata_text_for_test("57", owner, "Products", &[], &[]);
        let text = catalog_metadata_text_for_test("57", child, "Prices", &[], &[]);
        let mut fields = metadata_object_fields(&text).unwrap();
        fields[12] = list;
        let root = split_1c_braced_fields(&text, 0).unwrap();
        let text = text.replacen(root[1], &format!("{{{}}}", fields.join(",")), 1);
        catalog_single_owner_type_entries(&[
            metadata_text_row_from_text(owner, parent).unwrap(),
            metadata_text_row_from_text(child, text).unwrap(),
        ])
    };
    assert_eq!(
        read(&valid),
        vec![(
            "owner-of:cfg:CatalogRef.Prices".to_owned(),
            "cfg:CatalogRef.Products".to_owned()
        )]
    );
    for invalid in [
        "{0,0}".to_owned(),
        format!("{{0,2,{member},{member}}}"),
        valid.replace(&class, child),
        valid.replace("{1,", "{0,"),
        valid.replace("{0,1,", "{0,2,"),
        valid.replace("{0,1,", "{0,+1,"),
        valid.replace(
            &owner.to_uppercase(),
            "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
        ),
    ] {
        assert!(read(&invalid).is_empty(), "{invalid}");
    }
}

#[cfg(test)]
#[test]
fn catalog_indexes_share_code_length_and_check_owner_identity() {
    use super::{catalog_string_code_length, tests::catalog_metadata_text_for_test};
    let id = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    for tag in ["56", "57"] {
        let text = catalog_metadata_text_for_test(tag, id, "Products", &[], &[]);
        let mut owner = metadata_object_fields(&text).unwrap();
        owner[17] = "5";
        owner[19] = "25";
        for (code_type, limit) in [("1", Some(5)), ("0", None), ("2", None)] {
            owner[18] = code_type;
            let raw = format!("{{1,{{{}}}}}", owner.join(","));
            let mut header = parse_metadata_header_from_text(&raw, id).unwrap();
            let fields = catalog_declared_standard_attributes(&raw, &header).unwrap();
            assert_eq!(fields.code_length, Some(5));
            assert_eq!(fields.description_length, Some(25));
            assert_eq!(fields.owned, Some(false));
            assert_eq!(catalog_string_code_length(&raw, id), limit);
            header.name.push('X');
            assert!(catalog_declared_standard_attributes(&raw, &header).is_none());
            assert!(command_owner_fields("Catalog", &raw, &header).is_none());
        }
    }
}

// What a dynamic list's field universe and a constants set's `<UseAlways>`
// are read against is the `ibcmd-form-body` crate's (`FormParseContext`
// holds it); the builder below fills it. `written_as` reads the root's
// `InfobaseConfigSourceVersion`, so it stays here, as a trait method callers
// reach exactly as before; so do the test-only builders.
pub(super) use ibcmd_form_body::{
    MetadataCommonAttributeContent, MetadataConstantDeclaration, MetadataFieldDeclarationIndex,
    MetadataTableStandardAttributes,
};

pub(super) trait MetadataFieldDeclarationIndexExt {
    /// The index as the writer of `source_version` reads it.
    fn written_as(self, source_version: InfobaseConfigSourceVersion) -> Self;
}

impl MetadataFieldDeclarationIndexExt for MetadataFieldDeclarationIndex {
    fn written_as(mut self, source_version: InfobaseConfigSourceVersion) -> Self {
        // Native 8.5.1.1621 and 8.5.4.2145 include ValueStorage in the
        // ConstantsSet delta. Only 8.3.27.2214 omits it (145 forms per build).
        self.writes_value_storage_constants = matches!(
            source_version,
            InfobaseConfigSourceVersion::V2_21 | InfobaseConfigSourceVersion::V2_22
        );
        self
    }
}

/// Reads the declarations above off the same metadata records the rest of the
/// dump is written from.
pub(super) fn build_metadata_field_declaration_index_from_texts(
    rows: &[MetadataTextRow],
    object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    extension: Option<&super::extension::ExtensionContext>,
) -> MetadataFieldDeclarationIndex {
    let mut index = MetadataFieldDeclarationIndex::default();
    // Only the configuration's own root row is parsed: it carries the class
    // uuid `9cd510cd-…` of the configuration properties.
    index.english_script = rows.iter().any(|row| {
        row.text.contains(ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout::PROPERTIES_CLASS_ID)
            && configuration_root_fields(&row.text)
                .is_some_and(|fields| fields.get(ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout::SCRIPT_VARIANT_SLOT)
                    .and_then(|field| ibcmd_schema::metadata_record_upgrades::ConfigurationScriptVariant::from_record_code(field.trim()))
                    == Some(ibcmd_schema::metadata_record_upgrades::ConfigurationScriptVariant::English))
    });
    index.declared_tables = object_refs
        .values()
        .filter(|reference| reference.split('.').count() == 2)
        .map(|reference| reference.to_lowercase())
        .collect();
    for reference in object_refs.values() {
        let parts = reference.split('.').collect::<Vec<_>>();
        if parts.len() == 2 {
            index.data_fields.entry(reference.clone()).or_default();
        } else if parts.len() == 4 && DECLARED_DATA_FIELD_KINDS.contains(&parts[2]) {
            index
                .data_fields
                .entry(format!("{}.{}", parts[0], parts[1]))
                .or_default()
                .insert(parts[3].to_lowercase());
        }
    }
    // Every row is read on its own, in parallel; the index is filled in row
    // order, so a later row still wins a shared key exactly as the
    // sequential walk had it.
    let per_row =
        |row: &MetadataTextRow| field_declarations_of_row(row, object_refs, type_index, extension);
    let found = parallel::install(|| rows.par_iter().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().map(per_row).collect());
    // The type sides of all rows first, then the declarations: the two
    // walks the sequential builder made, in its order.
    for row in &found {
        for (table, field, owner) in &row.field_types {
            index
                .field_types
                .entry(table.clone())
                .or_default()
                .insert(field.clone(), owner.clone());
        }
    }
    for row in found {
        match row.declared {
            Some(RowFieldDeclaration::Table(table, declared)) => {
                index.tables.insert(table, declared);
            }
            Some(RowFieldDeclaration::CommonAttribute(name, content)) => {
                index.common_attributes.insert(name, content);
            }
            Some(RowFieldDeclaration::Constant(uuid, declared)) => {
                index.constants.insert(uuid, declared);
            }
            Some(RowFieldDeclaration::DocumentJournal(journal, documents)) => {
                index.document_journal_documents.insert(journal, documents);
            }
            None => {}
        }
        for (owner, field) in row.password_fields {
            index
                .password_fields
                .entry(owner)
                .or_default()
                .insert(field);
        }
    }
    index
}

const DECLARED_DATA_FIELD_KINDS: &[&str] = &[
    "Attribute",
    "TabularSection",
    "Dimension",
    "Resource",
    "AddressingAttribute",
    "AccountingFlag",
    "ExtDimensionAccountingFlag",
    "EnumValue",
];

/// What one metadata row declares for [`MetadataFieldDeclarationIndex`].
struct RowFieldDeclarations {
    /// (owning table, folded field name, owner its one reference type names).
    field_types: Vec<(String, String, String)>,
    declared: Option<RowFieldDeclaration>,
    /// (owning table, folded field name) of password-mode fields.
    password_fields: Vec<(String, String)>,
}

enum RowFieldDeclaration {
    Table(String, MetadataTableStandardAttributes),
    CommonAttribute(String, MetadataCommonAttributeContent),
    Constant(String, MetadataConstantDeclaration),
    DocumentJournal(String, BTreeSet<String>),
}

fn field_declarations_of_row(
    row: &MetadataTextRow,
    object_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    extension: Option<&super::extension::ExtensionContext>,
) -> RowFieldDeclarations {
    let mut out = RowFieldDeclarations {
        field_types: Vec::new(),
        declared: None,
        password_fields: Vec::new(),
    };
    // The type side of the same field names: for every top-level data field
    // that declares exactly one reference type, the object that type names.
    // Read from the same header walk the field-type index is built from, and
    // keyed the way the query side asks -- by table and field name rather
    // than by the child's uuid.
    // Each child's type is read from the values enclosing its header, so the
    // record's nesting is read once for all of its children.
    let _brace_jumps = register_brace_jumps([row.text.as_str()]);
    let nested = nested_headers_with_offsets_from_text(&row.text, &row.file_name, |_| true);
    for (header, marker_start) in &nested {
        let marker_start = *marker_start;
        let Some(reference) = object_refs.get(&header.uuid) else {
            continue;
        };
        let parts = reference.split('.').collect::<Vec<_>>();
        if parts.len() != 4 || !DECLARED_DATA_FIELD_KINDS.contains(&parts[2]) {
            continue;
        }
        let value_types = parse_metadata_child_value_types_with_builtin(
            &row.text,
            marker_start,
            &header.uuid,
            type_index,
            builtin_type_reference,
        );
        let [
            ConstantValueType::Reference {
                reference: type_reference,
            },
        ] = value_types.as_slice()
        else {
            continue;
        };
        let Some(owner) = parse_generated_metadata_reference_owner(type_reference)
            .map(|owner| owner.owner_reference())
        else {
            continue;
        };
        out.field_types.push((
            format!("{}.{}", parts[0], parts[1]),
            parts[3].to_lowercase(),
            owner,
        ));
    }
    let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
        return out;
    };
    let adopted = extension.and_then(|extension| extension.adopted(&header.uuid));
    let controls = |property| {
        adopted.is_none_or(|adopted| {
            super::extension::properties::guid_for(kind, property)
                .is_some_and(|id| adopted.controls(id))
        })
    };
    out.declared = match kind {
        "Catalog" => catalog_declared_standard_attributes(&row.text, header).map(|mut declared| {
            // An uncontrolled property belongs to the base configuration. The
            // extension descriptor's placeholder is not a declaration.
            if !controls("CodeLength") {
                declared.code_length = None;
            }
            if !controls("DescriptionLength") {
                declared.description_length = None;
            }
            if !controls("Owners") {
                declared.owned = None;
            }
            if !controls("Hierarchical") {
                declared.hierarchical = None;
            }
            if !controls("HierarchyType") {
                declared.folder_hierarchy = None;
            }
            RowFieldDeclaration::Table(format!("Catalog.{}", header.name), declared)
        }),
        "InformationRegister" => {
            information_register_declared_standard_attributes(&row.text, header).map(
                |mut declared| {
                    // Both the writer's default and a saved CFE's prior value
                    // occupy this member. Only a controlled value is authoritative.
                    if !controls("InformationRegisterPeriodicity") {
                        declared.periodical = None;
                    }
                    RowFieldDeclaration::Table(
                        format!("InformationRegister.{}", header.name),
                        declared,
                    )
                },
            )
        }
        "CommonAttribute" => common_attribute_declared_content(&row.text, object_refs)
            .map(|content| RowFieldDeclaration::CommonAttribute(header.name.clone(), content)),
        "Constant" => constant_declared_use_always(&row.text, &header.uuid)
            .map(|declared| RowFieldDeclaration::Constant(header.uuid.clone(), declared)),
        "DocumentJournal" => {
            document_journal_registered_documents_from_text(&row.text, header, object_refs).map(
                |documents| {
                    RowFieldDeclaration::DocumentJournal(
                        format!("DocumentJournal.{}", header.name),
                        documents.into_iter().collect(),
                    )
                },
            )
        }
        _ => None,
    };
    let owner_reference = format!("{kind}.{}", header.name);
    let child_prefix = format!("{owner_reference}.");
    for (child, marker_start) in &nested {
        let marker_start = *marker_start;
        let Some(reference) = object_refs.get(&child.uuid) else {
            continue;
        };
        let Some(child_reference) = reference.strip_prefix(&child_prefix) else {
            continue;
        };
        let Some((_child_kind, child_name)) = child_reference.split_once('.') else {
            continue;
        };
        if child_name.is_empty() || child_name.contains('.') {
            continue;
        }
        if metadata_child_declares_password_mode(&row.text, marker_start, &child.uuid) == Some(true)
        {
            out.password_fields
                .push((owner_reference.clone(), child_name.to_lowercase()));
        }
    }
    out
}

/// Reads only the registered-document declaration from a document-journal
/// owner record. The structural guards are the same ones used by the full
/// journal decoder; keeping this smaller reader independent lets the form
/// declaration index use the fact before form/template child indexes exist.
fn document_journal_registered_documents_from_text(
    text: &str,
    header: &MetadataHeader,
    object_refs: &BTreeMap<String, String>,
) -> Option<Vec<String>> {
    use ibcmd_format_schema::{SlotAccounting, document_journal};
    let root_fields = split_information_register_braced_fields(text)?;
    let collections = document_journal::COLLECTIONS.len();
    if root_fields.len() != collections + 3
        || root_fields.first()?.trim() != "1"
        || root_fields.get(2)?.trim() != collections.to_string()
    {
        return None;
    }
    let owner_fields = split_information_register_braced_fields(root_fields.get(1)?)?;
    // The declaration index admits the canonical revision only.
    let revision = &document_journal::BASE.revision;
    let identity = revision
        .slots
        .iter()
        .position(|slot| *slot == SlotAccounting::WrappedHeader)?;
    if owner_fields.len() != revision.arity
        || owner_fields.first()?.trim() != revision.revision_tag
        || metadata_header_field_index(&owner_fields, &header.uuid) != Some(identity)
    {
        return None;
    }
    let header_wrapper = split_information_register_braced_fields(owner_fields.get(identity)?)?;
    if header_wrapper.len() != 2 || header_wrapper.first()?.trim() != "0" {
        return None;
    }
    let parsed_header = parse_information_register_owner_header(header_wrapper.get(1)?)?;
    if !parsed_header.uuid.eq_ignore_ascii_case(&header.uuid)
        || parsed_header.name != header.name
        || parsed_header.synonyms != header.synonyms
        || parsed_header.comment != header.comment
    {
        return None;
    }
    let fields = super::OwnerFields {
        revision,
        owner: owner_fields,
    };
    parse_document_journal_registered_documents(
        fields.get(document_journal::F_REGISTERED_DOCUMENTS)?,
        object_refs,
    )
}

#[cfg(test)]
#[test]
fn journal_index_checks_typed_document_references_before_expanding_names() {
    let own = "10000000-0000-4000-8000-000000000001";
    let doc = "20000000-0000-4000-8000-000000000002";
    let class = ibcmd_format_schema::DESIGN_TIME_REFERENCE_CLASS_ID.to_uppercase();
    let reference = format!(r##"{{"#",{class},{{1,{doc}}}}}"##);
    let head =
        format!(r#"{{3,{{1,0,{own}}},"Log",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#);
    let header = parse_information_register_owner_header(&head).unwrap();
    let read = |version: &str, list: &str, name: &str| {
        let entries = BTreeMap::from([(doc.to_owned(), name.to_owned())]);
        let row = format!(
            "{{1,{{{version},0,0,{{0,{head}}},0,0,{list},0,0,0,0,0,0,0,0,0,0}},4,{{0}},{{0}},{{0}},{{0}}}}"
        );
        document_journal_registered_documents_from_text(&row, &header, &entries)
    };
    let valid = format!("{{0,1,{reference}}}");
    assert_eq!(
        read("26", &valid, "Document.Sale"),
        Some(vec!["Document.Sale".to_owned()])
    );
    assert_eq!(read("26", "{0,0}", ""), Some(Vec::new()));
    assert_eq!(read("25", &valid, "Document.Sale"), None);
    assert_eq!(read("26", &valid, "Catalog.Sale"), None);
    for invalid in [
        format!("{{0,2,{reference},{reference}}}"),
        valid.replace(&class, own),
        valid.replace("{1,", "{0,"),
        valid.replace("{0,1,", "{0,2,"),
    ] {
        assert_eq!(read("26", &invalid, "Document.Sale"), None);
    }
}

/// Reads the common metadata-child `PasswordMode` member without interpreting
/// any owner- or field-specific names. The common property record places it
/// immediately after the child header; candidates that do not expose the full
/// common-property tail are refused.
fn metadata_child_declares_password_mode(
    text: &str,
    marker_start: usize,
    child_uuid: &str,
) -> Option<bool> {
    for (_, fields) in
        metadata_object_field_candidates_around_header(text, marker_start, child_uuid)
    {
        let Some(header_index) = metadata_header_field_index(&fields, child_uuid) else {
            continue;
        };
        if fields.len() <= header_index + 13 {
            continue;
        }
        if let Some(value) = parse_1c_bool_field(fields.get(header_index + 1).copied()) {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
#[test]
fn common_attribute_field_index_applies_auto_use_and_content_overrides() {
    use ibcmd_format_schema::{ObjectKind, ProfileId, common_attribute, md_object};
    use ibcmd_ir::ir::CommonAttributeContentItemIr;
    use ibcmd_ir::{IrObject, IrValue, MapResolver};

    let attribute = "10000000-0000-4000-8000-000000000001";
    let catalog = "10000000-0000-4000-8000-000000000002";
    let table = "Catalog.Items";
    let mut resolver = MapResolver::default();
    resolver.insert(table, catalog);
    let names = BTreeMap::from([
        (attribute.to_owned(), "CommonAttribute.Shared".to_owned()),
        (catalog.to_owned(), table.to_owned()),
    ]);

    // The form reader uses covers() to decide whether List.Shared gets a '~'.
    // Keep AuthenticationSeparation at its default while changing AutoUse.
    for (auto_use, usage, expected) in [
        ("Use", None, true),
        ("DontUse", None, false),
        ("Use", Some("Auto"), true),
        ("DontUse", Some("Auto"), false),
        ("Use", Some("DontUse"), false),
        ("DontUse", Some("Use"), true),
    ] {
        let mut object = IrObject::new(ObjectKind::CommonAttribute, attribute);
        object.set(md_object::F_NAME, IrValue::Str("Shared".into()));
        object.set(
            common_attribute::F_AUTO_USE,
            IrValue::Enum(Some(auto_use.into())),
        );
        if let Some(mode) = usage {
            object.set(
                common_attribute::F_CONTENT,
                IrValue::CommonAttributeContent(vec![CommonAttributeContentItemIr {
                    metadata: table.into(),
                    use_mode: mode.into(),
                    conditional_separation: String::new(),
                }]),
            );
        }
        let tree = ibcmd_ir::brace_codec::encode_common_attribute_row(
            &object,
            ProfileId::V8_3_27,
            &resolver,
        )
        .unwrap();
        let text = ibcmd_restructure::brace::serialize(&tree);
        let row = super::metadata_text_row_from_text(attribute, text).unwrap();
        let index = build_metadata_field_declaration_index_from_texts(
            &[row],
            &names,
            &BTreeMap::new(),
            None,
        );
        assert_eq!(
            index.common_attribute("Shared").unwrap().covers(table),
            expected,
            "AutoUse={auto_use}, Content.Use={usage:?}"
        );
    }
}

#[cfg(test)]
#[test]
fn common_attribute_field_index_refuses_unknown_declarations() {
    use ibcmd_format_schema::{ObjectKind, ProfileId, md_object};
    use ibcmd_ir::{IrObject, IrValue, MapResolver};
    use ibcmd_restructure::brace::{Brace, serialize};
    use ibcmd_schema::common_attribute as layout;

    let mut object = IrObject::new(
        ObjectKind::CommonAttribute,
        "10000000-0000-4000-8000-000000000001",
    );
    object.set(md_object::F_NAME, IrValue::Str("Shared".into()));
    let row = ibcmd_ir::brace_codec::encode_common_attribute_row(
        &object,
        ProfileId::V8_3_27,
        &MapResolver::default(),
    )
    .unwrap();
    let read = |row: &Brace| common_attribute_declared_content(&serialize(row), &BTreeMap::new());
    assert!(read(&row).is_some());

    // Legacy content versions are valid even with no declared items.
    for version in [
        layout::LEGACY_CONTENT_VERSION,
        layout::LEGACY_CONTENT_VERSION_2,
    ] {
        let mut legacy = row.clone();
        legacy.as_list_mut().unwrap()[layout::ROW_PAYLOAD_SLOT]
            .as_list_mut()
            .unwrap()[layout::CONTENT_SLOT] = Brace::list(vec![Brace::num(version), Brace::num(0)]);
        assert!(read(&legacy).is_some());
    }

    // Neither the content revision nor another separation switch can stand
    // in for an unknown AutoUse. A short record is not a known revision.
    for (slot, value) in [
        (layout::AutoUse::SLOT, Brace::num(99)),
        (
            layout::CONTENT_SLOT,
            Brace::list(vec![Brace::num(99), Brace::num(0)]),
        ),
    ] {
        let mut invalid = row.clone();
        invalid.as_list_mut().unwrap()[layout::ROW_PAYLOAD_SLOT]
            .as_list_mut()
            .unwrap()[slot] = value;
        assert!(read(&invalid).is_none());
    }
    let mut short = row;
    short.as_list_mut().unwrap()[layout::ROW_PAYLOAD_SLOT]
        .as_list_mut()
        .unwrap()
        .pop();
    assert!(read(&short).is_none());
}

#[cfg(test)]
#[test]
fn adopted_register_period_uses_base_only_when_uncontrolled() {
    use super::extension::{AdoptedHeader, ExtensionContext, ResolvedIndexes, properties};
    use super::tests::{
        exact_information_register_root_for_test, information_register_owner_tail_for_test,
    };
    use std::sync::Arc;

    let own = "10000000-0000-4000-8000-000000000001";
    let base_id = "10000000-0000-4000-8000-000000000002";
    let row = |periodicity: &str| {
        let text = exact_information_register_root_for_test(
            own,
            &information_register_owner_tail_for_test(periodicity),
        );
        MetadataTextRow {
            file_name: own.into(),
            header: Some(super::parse_metadata_header_from_text(&text, own).unwrap()),
            text,
            kind: Some("InformationRegister".into()),
            object_code: None,
            folder: Some("InformationRegisters"),
        }
    };
    let property =
        properties::guid_for("InformationRegister", "InformationRegisterPeriodicity").unwrap();
    let names = BTreeMap::from([(own.to_owned(), "InformationRegister.Prices".to_owned())]);
    let effective = |row: &MetadataTextRow, state: Option<u8>, periodical: Option<bool>| {
        let header = AdoptedHeader {
            uuid: own.into(),
            properties: state
                .into_iter()
                .map(|s| (property.to_owned(), s))
                .collect(),
            extended_object: Some(base_id.into()),
            added_values: Vec::new(),
            ..Default::default()
        };
        let mut context = ExtensionContext::new([header]);
        if let Some(periodical) = periodical {
            let base = ResolvedIndexes {
                object_refs: [(base_id.into(), "InformationRegister.Original".into())].into(),
                main_source_root: Some("base".into()),
                table_fields: [(
                    base_id.into(),
                    MetadataTableStandardAttributes {
                        periodical: Some(periodical),
                        ..Default::default()
                    },
                )]
                .into(),
                ..Default::default()
            };
            context = context.with_base_provider(Some(Arc::new(move || Some(base.clone()))));
        }
        let mut declarations = build_metadata_field_declaration_index_from_texts(
            std::slice::from_ref(row),
            &names,
            &BTreeMap::new(),
            Some(&context),
        );
        context
            .inherit_table_fields(&mut declarations, &names)
            .unwrap();
        declarations.tables["InformationRegister.Prices"].periodical
    };
    // The extension owner stores Nonperiodical even when the base declares Day.
    let placeholder = row("Nonperiodical");
    assert_eq!(effective(&placeholder, None, Some(true)), Some(true));
    assert_eq!(effective(&placeholder, None, None), None);
    assert_eq!(effective(&placeholder, Some(2), Some(true)), Some(false));
    // A reference CFE can carry a previously stored Day value. Whether that
    // value declares a field depends on control, not the physical value alone.
    let day = row("Day");
    assert_eq!(effective(&day, Some(0), Some(false)), Some(false));
    assert_eq!(effective(&day, Some(3), Some(false)), Some(true));
    assert_eq!(effective(&day, None, None), None);
    assert_eq!(
        build_metadata_field_declaration_index_from_texts(&[day], &names, &BTreeMap::new(), None)
            .tables["InformationRegister.Prices"]
            .periodical,
        Some(true)
    );
}

#[cfg(test)]
#[test]
fn adopted_catalogue_without_base_distinguishes_inherited_and_explicit_zero_length() {
    use super::extension::{AdoptedHeader, ExtensionContext, properties};

    let uuid = "04c1ab92-f4fc-40e9-b0d6-a1c57a5a8b47";
    let packed = super::decode_base64_mime(include_str!(concat!(
        "../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "catalog-mdm-use-standard-commands/catalog-false-packed.bin.b64"
    )))
    .unwrap();
    let row = super::metadata_text_row_from_blob(uuid, &packed).unwrap();
    let guid = properties::guid_for("Catalog", "CodeLength").unwrap();
    let declarations = |state: Option<u8>| {
        let context = ExtensionContext::new([AdoptedHeader {
            uuid: uuid.to_owned(),
            properties: state.into_iter().map(|s| (guid.to_owned(), s)).collect(),
            extended_object: None,
            added_values: Vec::new(),
            ..Default::default()
        }]);
        let fields =
            field_declarations_of_row(&row, &BTreeMap::new(), &BTreeMap::new(), Some(&context));
        let Some(RowFieldDeclaration::Table(_, fields)) = fields.declared else {
            panic!("missing catalogue declarations");
        };
        fields
    };
    let inherited = MetadataTableStandardAttributes::default();
    assert_eq!(declarations(None), inherited);
    assert_eq!(declarations(Some(0)), inherited);
    let controlled = MetadataTableStandardAttributes {
        code_length: Some(0),
        ..Default::default()
    };
    assert_eq!(declarations(Some(2)), controlled);
    assert_eq!(declarations(Some(3)), controlled);
}

fn catalog_declared_standard_attributes(
    text: &str,
    header: &MetadataHeader,
) -> Option<MetadataTableStandardAttributes> {
    let fields = indexed_owner_fields("Catalog", text, header)?;
    Some(MetadataTableStandardAttributes {
        code_length: parse_exchange_plan_u32(fields.get(catalog::F_CODE_LENGTH)?),
        description_length: parse_exchange_plan_u32(fields.get(catalog::F_DESCRIPTION_LENGTH)?),
        owned: metadata_reference_collection_len(fields.get(catalog::F_OWNERS)?)
            .map(|count| count > 0),
        hierarchical: parse_1c_bool_field(fields.get(catalog::F_HIERARCHICAL)),
        folder_hierarchy: catalog::HIERARCHY_TYPE_VALUES
            .from_brace(fields.get(catalog::F_HIERARCHY_TYPE)?.trim())
            .and_then(|entry| entry.xml)
            .map(|hierarchy_type| hierarchy_type == "HierarchyFoldersAndItems"),
        periodical: None,
    })
}

/// Nonperiodical registers have no Period field for a dynamic list to resolve.
fn information_register_declared_standard_attributes(
    text: &str,
    header: &MetadataHeader,
) -> Option<MetadataTableStandardAttributes> {
    let fields = parse_information_register_owner_fields(text, header)?;
    use ibcmd_format_schema::information_register::{F_PERIODICITY, PERIODICITY_VALUES};
    let periodicity = PERIODICITY_VALUES
        .from_brace(fields.get(F_PERIODICITY)?.trim())?
        .xml?;
    Some(MetadataTableStandardAttributes {
        periodical: Some(periodicity != "Nonperiodical"),
        ..MetadataTableStandardAttributes::default()
    })
}

/// The platform's own `v8:ValueStorage`, the type id
/// `metadata_builtin_type_reference` names.
const VALUE_STORAGE_TYPE_UUID: &str = "e199ca70-93cf-46ce-a54b-6edc88c3a296";

/// An unknown use-always flag leaves the stored record untouched.
fn constant_declared_use_always(text: &str, uuid: &str) -> Option<MetadataConstantDeclaration> {
    let fields = constant_owner_fields(text, uuid)?;
    let always_used = parse_1c_bool_field(fields.owner.get(constant::UNREPRESENTED_SLOT).copied())?;
    let detail_fields = split_1c_braced_fields(
        fields.slot(ibcmd_format_schema::SlotAccounting::AttributeBody)?,
        0,
    )?;
    let value_storage = constant_declared_pattern_type_uuid(detail_fields.get(1).copied())
        .is_some_and(|type_uuid| type_uuid == VALUE_STORAGE_TYPE_UUID);
    Some(MetadataConstantDeclaration {
        always_used,
        value_storage,
    })
}

/// Whether a constant's stored row flags it always used (slot 11), `None`
/// when the row does not read: what a load onto a database needs to write a
/// constants set's `<UseAlways>` record as the delta the platform keeps.
#[doc(hidden)]
pub fn constant_row_always_used(text: &str, uuid: &str) -> Option<bool> {
    constant_declared_use_always(text, uuid).map(|declaration| declaration.always_used)
}

/// The single platform type id a constant's `{"Pattern",{"#",<uuid>}}` names,
/// when it names exactly one.
fn constant_declared_pattern_type_uuid(detail: Option<&str>) -> Option<String> {
    let fields = split_1c_braced_fields(detail?.trim(), 0)?;
    let pattern = split_1c_braced_fields(fields.get(2)?.trim(), 0)?;
    if pattern.first().map(|value| value.trim()) != Some(r#""Pattern""#) || pattern.len() != 2 {
        return None;
    }
    let entry = split_1c_braced_fields(pattern.get(1)?.trim(), 0)?;
    if entry.first().map(|value| value.trim()) != Some("\"#\"") || entry.len() != 2 {
        return None;
    }
    parse_uuid_field(entry.get(1)?.trim())
}

/// Read just the two fields used by form declarations. An unreadable declaration
/// must not hide the attribute on any table.
fn common_attribute_declared_content(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<MetadataCommonAttributeContent> {
    use ibcmd_format_schema::{SlotAccounting, common_attribute as attribute};
    use ibcmd_metadata_model::metadata_model::simple::export::common_attribute_content_by_id;
    use ibcmd_schema::common_attribute::{AutoUse, ContentUse};

    let fields = metadata_object_fields(text)?;
    let revision = attribute::BASE.revision;
    if fields.len() != revision.arity || fields.first()?.trim() != revision.revision_tag {
        return None;
    }
    let field = |id| {
        let index = revision
            .slots
            .iter()
            .position(|slot| *slot == SlotAccounting::Field(id))?;
        Some(fields.get(index)?.trim())
    };
    let declared = attribute::AUTO_USE_VALUES.from_brace(field(attribute::F_AUTO_USE)?)?;
    let auto_use = AutoUse::from_code(declared.brace.parse().ok()?)? == AutoUse::Use;
    let node =
        ibcmd_restructure::brace::parse_row_strict(field(attribute::F_CONTENT)?.as_bytes()).ok()?;
    let mut content = BTreeMap::new();
    for item in common_attribute_content_by_id(&node).ok()? {
        let Some(table) = object_refs.get(&item.metadata) else {
            continue;
        };
        let mode = attribute::CONTENT_USE_VALUES.from_xml(Some(&item.use_mode))?;
        let used = match ContentUse::from_code(mode.brace.parse().ok()?)? {
            ContentUse::Auto => auto_use,
            ContentUse::Use => true,
            ContentUse::DontUse => false,
        };
        content.insert(table.clone(), used);
    }
    Some(MetadataCommonAttributeContent { auto_use, content })
}

#[allow(dead_code)]
pub(super) fn build_metadata_object_reference_index(
    rows: &[ConfigRow],
) -> BTreeMap<String, String> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_metadata_object_reference_index_from_texts(&metadata_texts)
}

pub(super) fn build_metadata_object_reference_index_from_texts(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, String> {
    build_metadata_object_reference_indexes_from_texts(rows).references
}

/// Where a reference builder puts what it finds: the index itself, or the
/// list of its insertions a row records to apply later in row order.
pub(super) trait ReferenceSink {
    fn insert(&mut self, uuid: String, reference: String);
}

impl ReferenceSink for BTreeMap<String, String> {
    fn insert(&mut self, uuid: String, reference: String) {
        BTreeMap::insert(self, uuid, reference);
    }
}

impl ReferenceSink for MetadataObjectReferenceIndexes {
    fn insert(&mut self, uuid: String, reference: String) {
        MetadataObjectReferenceIndexes::insert(self, uuid, reference);
    }
}

/// One row's insertions into [`MetadataObjectReferenceIndexes`], in order:
/// (`or_insert` rather than `insert`, uuid, reference).
#[derive(Default)]
struct ReferenceOps(Vec<(bool, String, String)>);

impl ReferenceOps {
    fn or_insert(&mut self, uuid: String, reference: String) {
        self.0.push((true, uuid, reference));
    }
}

impl ReferenceSink for ReferenceOps {
    fn insert(&mut self, uuid: String, reference: String) {
        self.0.push((false, uuid, reference));
    }
}

/// Enum commands and values share an owner, but only the collection class
/// identifies which kind of name each child contributes. The name pass
/// checks the complete collection framing before exposing any of them.
fn enum_child_names(
    row: &MetadataTextRow,
    input: Option<&DescriptorInput>,
) -> Vec<(String, String)> {
    use ibcmd_metadata_model::metadata_model::export::object_names;

    match super::metadata::descriptor_tree(&row.text, input)
        .and_then(|tree| object_names(enum_object::KIND, &tree))
    {
        Ok(names) if names.uuid.eq_ignore_ascii_case(&row.file_name) => names.children,
        _ => Vec::new(),
    }
}

/// A row's nested children, each with its marker offset and the reference
/// [`standalone_child_reference`] gives it without form or template
/// references (what the object reference index reads). The standalone
/// content references read the same children with those references laid
/// over: `standalone_child_reference` consults them first and nothing after.
pub(super) type RowChildReferences = Vec<(MetadataHeader, usize, Option<String>)>;

/// [`RowChildReferences`] of every row with a kind and a header, read in
/// parallel; `None` for the others.
pub(super) fn child_references_by_row(rows: &[MetadataTextRow]) -> Vec<Option<RowChildReferences>> {
    let per_row = |row: &MetadataTextRow| {
        let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
            return None;
        };
        if kind == enum_object::KIND {
            // Object references get these children from enum_child_names.
            return Some(Vec::new());
        }
        let empty_form_refs = BTreeMap::new();
        let empty_template_refs = BTreeMap::new();
        let _brace_jumps = register_brace_jumps([row.text.as_str()]);
        Some(
            nested_headers_with_offsets_from_text(&row.text, &row.file_name, |_| true)
                .into_iter()
                .map(|(child, marker_start)| {
                    let base = standalone_child_reference(
                        kind,
                        &header.name,
                        &row.text,
                        marker_start,
                        &child,
                        &empty_form_refs,
                        &empty_template_refs,
                    );
                    (child, marker_start, base)
                })
                .collect(),
        )
    };
    parallel::install(|| rows.par_iter().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().map(per_row).collect())
}

pub(super) fn build_metadata_object_reference_indexes_from_texts(
    rows: &[MetadataTextRow],
) -> MetadataObjectReferenceIndexes {
    build_metadata_object_reference_indexes_with_inputs(rows, &DescriptorInputs::default())
}

pub(super) fn build_metadata_object_reference_indexes_with_inputs(
    rows: &[MetadataTextRow],
    inputs: &DescriptorInputs,
) -> MetadataObjectReferenceIndexes {
    build_metadata_object_reference_indexes_with_children(
        &SourceRows::new(rows, None),
        &child_references_by_row(rows),
        inputs,
        None,
    )
}

/// [`build_metadata_object_reference_indexes_from_texts`] over children
/// already read ([`child_references_by_row`] of the same rows).
pub(super) fn build_metadata_object_reference_indexes_with_children(
    sources: &SourceRows<'_>,
    children: &[Option<RowChildReferences>],
    inputs: &DescriptorInputs,
    eds: Option<&super::eds_export::EdsExport<'_>>,
) -> MetadataObjectReferenceIndexes {
    let rows = sources.texts;
    let mut index = MetadataObjectReferenceIndexes::default();
    let subsystem_refs = build_subsystem_refs_for_rows(sources);
    let recalculation_refs = build_calculation_recalculation_reference_index(sources);
    // EDS children are named by their whole chain, not by `kind.name`.
    // An incomplete graph cannot drive the XML writer. Still retain the
    // owners recoverable from a partial inventory in that case.
    let partial = eds.is_none().then(|| sources.partial_names(inputs));
    // Each row's references are read on their own, in parallel, and applied
    // in row order: the index (and which uuids it saw twice) comes out
    // exactly as the sequential walk made it.
    let per_row = |(row, children): (&MetadataTextRow, &Option<RowChildReferences>)| {
        // Skip the whole contribution, including inline children, before
        // merging UUIDs that a live owner may also declare.
        if !sources.may_own(row) {
            return ReferenceOps::default();
        }
        let owner = match eds {
            Some(eds) => eds.descriptor_name(&row.file_name),
            None => partial
                .and_then(|names| names.get(&row.file_name))
                .map(String::as_str),
        };
        object_references_of_row(row, &subsystem_refs, owner, children.as_ref(), inputs)
    };
    let found = parallel::install(|| {
        rows.par_iter()
            .zip(children.par_iter())
            .map(per_row)
            .collect::<Vec<_>>()
    })
    .unwrap_or_else(|_| rows.iter().zip(children.iter()).map(per_row).collect());
    for ops in found {
        for (or_insert, uuid, reference) in ops.0 {
            if or_insert {
                index.or_insert(uuid, reference);
            } else {
                index.insert(uuid, reference);
            }
        }
    }
    for (uuid, recalculation) in &recalculation_refs {
        index.insert(uuid.clone(), recalculation.object_reference());
    }
    insert_recalculation_dimension_refs(&mut index, rows, &recalculation_refs);
    index
}

fn object_references_of_row(
    row: &MetadataTextRow,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
    eds_name: Option<&str>,
    children: Option<&RowChildReferences>,
    inputs: &DescriptorInputs,
) -> ReferenceOps {
    let mut index = ReferenceOps::default();
    {
        if let Some(name) = parse_configuration_reference_text_for_row(&row.text, &row.file_name) {
            index.insert(row.file_name.clone(), format!("Configuration.{name}"));
            return index;
        }
        let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
            return index;
        };
        let _brace_jumps = register_brace_jumps([row.text.as_str()]);
        let reference = if let Some(full) = eds_name {
            full.to_owned()
        } else if kind == "Subsystem" {
            subsystem_refs
                .get(&header.uuid)
                .and_then(subsystem_source_reference_name)
                .unwrap_or_else(|| format!("{kind}.{}", header.name))
        } else {
            format!("{kind}.{}", header.name)
        };
        index.insert(row.file_name.clone(), reference.clone());
        if kind == enum_object::KIND {
            for (name, uuid) in enum_child_names(row, inputs.get(&row.file_name)) {
                index.insert(uuid, name);
            }
            return index;
        }
        for command in nested_command_headers_for_owner_from_text(kind, &row.text, &row.file_name) {
            index.insert(
                command.uuid,
                format!("{reference}.Command.{}", command.name),
            );
        }
        for (child, _, reference) in children.into_iter().flatten() {
            if let Some(reference) = reference {
                index.or_insert(child.uuid.clone(), reference.clone());
            }
        }
        if kind == "WebService" {
            let operations =
                nested_web_service_operation_headers_from_text(&row.text, &row.file_name);
            for operation in &operations {
                index.insert(
                    operation.uuid.clone(),
                    format!("WebService.{}.Operation.{}", header.name, operation.name),
                );
            }
            insert_web_service_parameter_refs(
                &mut index,
                &row.text,
                &row.file_name,
                &header.name,
                &operations,
            );
        }
        if kind == "HTTPService" {
            insert_http_service_child_role_refs(&mut index, &row.text, &header.uuid, &header.name);
        }
    }
    index
}

pub(super) fn build_configuration_root_object_reference_index_from_texts(
    rows: &[MetadataTextRow],
    object_refs: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut index = object_refs.clone();
    for row in rows {
        if row.object_code != Some(0) || DefinedTypeIndexFields::from_row(row).is_none() {
            continue;
        }
        let Some(header) = row.header.as_ref() else {
            continue;
        };
        index.insert(
            row.file_name.clone(),
            format!("DefinedType.{}", header.name),
        );
    }
    index
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct CalculationRecalculationReference {
    pub(super) owner_name: String,
    pub(super) recalculation_name: String,
}

impl CalculationRecalculationReference {
    pub(super) fn source_directory(&self) -> PathBuf {
        PathBuf::from("CalculationRegisters")
            .join(sanitize_source_path_segment(&self.owner_name))
            .join("Recalculations")
            .join(sanitize_source_path_segment(&self.recalculation_name))
    }

    pub(super) fn object_reference(&self) -> String {
        format!(
            "CalculationRegister.{}.Recalculation.{}",
            self.owner_name, self.recalculation_name
        )
    }
}

pub(super) fn build_calculation_recalculation_reference_index(
    sources: &SourceRows<'_>,
) -> BTreeMap<String, CalculationRecalculationReference> {
    let headers_by_uuid = metadata_headers_by_uuid(sources);
    let mut refs = BTreeMap::new();
    let mut owner_uuids = BTreeMap::<String, String>::new();
    let mut ambiguous = BTreeSet::new();
    for row in sources.texts.iter().filter(|row| sources.may_own(row)) {
        let (Some("CalculationRegister"), Some(owner)) = (row.kind.as_deref(), row.header.as_ref())
        else {
            continue;
        };
        let declared = calculation_register_recalculation_uuids_from_text(&row.text);
        for uuid in declared {
            let Some(recalculation) = headers_by_uuid.get(&uuid) else {
                continue;
            };
            let reference = CalculationRecalculationReference {
                owner_name: owner.name.clone(),
                recalculation_name: recalculation.name.clone(),
            };
            if let Some(previous) = refs.get(&uuid) {
                if previous != &reference
                    || owner_uuids.get(&uuid).map(String::as_str) != Some(owner.uuid.as_str())
                {
                    refs.remove(&uuid);
                    owner_uuids.remove(&uuid);
                    ambiguous.insert(uuid);
                }
            } else if !ambiguous.contains(&uuid) {
                owner_uuids.insert(uuid.clone(), owner.uuid.clone());
                refs.insert(uuid, reference);
            }
        }
    }
    let mut ids_by_path = BTreeMap::<(String, String), String>::new();
    let mut colliding_ids = BTreeSet::new();
    for (uuid, reference) in &refs {
        let path_key = (
            sanitize_source_path_segment(&reference.owner_name),
            sanitize_source_path_segment(&reference.recalculation_name),
        );
        if let Some(previous_uuid) = ids_by_path.insert(path_key, uuid.clone()) {
            colliding_ids.insert(previous_uuid);
            colliding_ids.insert(uuid.clone());
        }
    }
    for uuid in colliding_ids {
        refs.remove(&uuid);
    }
    refs
}

fn insert_web_service_parameter_refs(
    index: &mut impl ReferenceSink,
    text: &str,
    owner_uuid: &str,
    owner_name: &str,
    operations: &[MetadataHeader],
) {
    let parameter_list_marker = format!("{{{WEB_SERVICE_PARAMETER_COLLECTION_UUID},");

    let operation_ids = operations
        .iter()
        .map(|operation| operation.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let nested = nested_headers_with_offsets_from_text(text, owner_uuid, |_| true);
    let operation_offsets = nested
        .iter()
        .filter(|(header, _)| operation_ids.contains(header.uuid.as_str()))
        .cloned()
        .collect::<Vec<_>>();

    let mut offset = 0usize;
    while let Some(relative_start) = text[offset..].find(&parameter_list_marker) {
        let start = offset + relative_start;
        offset = start + parameter_list_marker.len();
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        let Some((operation, _)) = operation_offsets
            .iter()
            .rev()
            .find(|(_, operation_start)| *operation_start < start)
        else {
            continue;
        };
        let operation_ref = format!("WebService.{owner_name}.Operation.{}", operation.name);
        for (parameter, parameter_start) in &nested {
            if *parameter_start <= start
                || *parameter_start >= end
                || operation_ids.contains(parameter.uuid.as_str())
            {
                continue;
            }
            index.insert(
                parameter.uuid.clone(),
                format!("{operation_ref}.Parameter.{}", parameter.name),
            );
        }
    }
}

fn insert_recalculation_dimension_refs(
    index: &mut MetadataObjectReferenceIndexes,
    rows: &[MetadataTextRow],
    recalculation_refs: &BTreeMap<String, CalculationRecalculationReference>,
) {
    for row in rows {
        let Some(recalculation) = recalculation_refs.get(&row.file_name) else {
            continue;
        };
        let owner_ref = recalculation.object_reference();
        for (dimension, _marker_start) in
            nested_headers_with_offsets_from_text(&row.text, &row.file_name, |marker_start| {
                is_offset_inside_recalculation_dimension_list(&row.text, marker_start)
            })
        {
            index.insert(
                dimension.uuid,
                format!("{owner_ref}.Dimension.{}", dimension.name),
            );
        }
    }
}

fn metadata_headers_by_uuid(sources: &SourceRows<'_>) -> BTreeMap<String, MetadataHeader> {
    sources
        .texts
        .iter()
        .filter(|row| sources.may_own(row))
        .filter_map(|row| {
            row.header
                .as_ref()
                .map(|header| (header.uuid.clone(), header.clone()))
        })
        .collect()
}

pub(super) fn build_role_rights_object_reference_index(
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
) -> BTreeMap<String, String> {
    let mut refs = object_refs.clone();
    for (uuid, form_ref) in form_refs {
        if let Some(reference) = form_source_reference_name(form_ref) {
            refs.insert(uuid.clone(), reference);
        }
    }
    refs
}

pub(super) fn build_metadata_order_index_from_texts(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, usize> {
    let mut index = BTreeMap::new();
    for row in rows {
        let Some(header_uuid) = parse_configuration_header_uuid(&row.text) else {
            continue;
        };
        for (order, child) in
            parse_configuration_child_objects(&row.text, &row.file_name, &header_uuid)
                .into_iter()
                .enumerate()
        {
            index.entry(child.header.uuid).or_insert(order);
        }
    }
    index
}

/// Returns the exact top-level metadata UUID inventory embedded in the
/// Configuration root row. Unlike the broad reference indexes, this list does
/// not contain forms, templates, or other dependency rows owned by a selected
/// object.
pub(super) fn configuration_root_metadata_file_names_from_texts(
    rows: &[MetadataTextRow],
) -> Option<BTreeSet<String>> {
    let mut roots = None::<BTreeSet<String>>;
    for row in rows {
        let Some(layout) = parse_configuration_root_layout(&row.text, &row.file_name) else {
            continue;
        };
        if roots.is_some() {
            // A Config table has one Configuration root. Refuse to turn an
            // ambiguous index into evidence for a complete export.
            return None;
        }
        let mut current = BTreeSet::from([row.file_name.clone()]);
        current.extend(
            layout
                .child_families
                .iter()
                .flat_map(|family| family.children.iter().cloned()),
        );
        roots = Some(current);
    }
    roots
}

/// Each top-level metadata object's position inside its own family, as the
/// Configuration root row lists them.
///
/// This is the order `Configuration.xml` writes its `<ChildObjects>` in, and
/// it is the only order a style body can be written in: a style names its
/// items by identifier, and the platform writes them in exactly this order
/// (see [`super::extract_style_body_xml`]). The index is per family, because
/// the families are already partitioned by kind, and a caller that mixes two
/// families is a caller that already knows which kind it is asking about.
pub(super) fn build_configuration_root_child_order_from_texts(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, usize> {
    let mut index = BTreeMap::new();
    for row in rows {
        let Some(layout) = parse_configuration_root_layout(&row.text, &row.file_name) else {
            continue;
        };
        for family in &layout.child_families {
            for (order, uuid) in family.children.iter().enumerate() {
                index.entry(uuid.clone()).or_insert(order);
            }
        }
    }
    index
}

pub(super) fn parse_configuration_header_uuid(text: &str) -> Option<String> {
    if !text.trim_start().starts_with("{2,") {
        return None;
    }
    let marker = "{1,0,";
    let marker_start = text.find(marker)?;
    let header_uuid_start = marker_start + marker.len();
    let header_uuid_end = header_uuid_start + 36;
    let header_uuid = text.get(header_uuid_start..header_uuid_end)?;
    if !is_uuid_text(header_uuid) || !is_metadata_header_marker(text, header_uuid_end) {
        return None;
    }
    Some(header_uuid.to_string())
}

pub(super) fn insert_http_service_child_role_refs(
    index: &mut impl ReferenceSink,
    text: &str,
    owner_uuid: &str,
    owner_name: &str,
) {
    for template in parse_http_service_url_templates_from_text(text, owner_uuid) {
        let template_ref = format!(
            "HTTPService.{owner_name}.URLTemplate.{}",
            template.header.name
        );
        index.insert(template.header.uuid.clone(), template_ref.clone());
        for method in template.methods {
            index.insert(
                method.header.uuid,
                format!("{template_ref}.Method.{}", method.header.name),
            );
        }
    }
}

/// Owner-scoped child reference map for `HTTPService` (`URLTemplate`, `Method`)
/// and `WebService` (`Operation`, `Parameter`). Two services may reuse identical
/// child UUIDs under different parents, so `ConfigDumpInfo` resolves children of
/// the current owner row before consulting the global `object_refs` map.
pub(super) fn owner_service_child_refs(row: &MetadataTextRow) -> Option<BTreeMap<String, String>> {
    let header = row.header.as_ref()?;
    match row.kind.as_deref()? {
        kind if kind == ibcmd_format_schema::http_service::KIND => {
            let mut map = BTreeMap::new();
            insert_http_service_child_role_refs(&mut map, &row.text, &header.uuid, &header.name);
            Some(map)
        }
        kind if kind == ibcmd_format_schema::web_service::KIND => {
            let mut map = BTreeMap::new();
            let operations =
                nested_web_service_operation_headers_from_text(&row.text, &row.file_name);
            for operation in &operations {
                map.insert(
                    operation.uuid.clone(),
                    format!(
                        "{}.{}.{}.{}",
                        ibcmd_format_schema::web_service::KIND,
                        header.name,
                        ibcmd_format_schema::web_service::OPERATION_KIND,
                        operation.name
                    ),
                );
            }
            insert_web_service_parameter_refs(
                &mut map,
                &row.text,
                &row.file_name,
                &header.name,
                &operations,
            );
            Some(map)
        }
        _ => None,
    }
}

pub(super) fn build_standalone_content_references(
    rows: &[MetadataTextRow],
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> StandaloneContentReferences {
    build_standalone_content_references_with_children(
        rows,
        object_refs,
        form_refs,
        template_refs,
        subsystem_refs,
        &child_references_by_row(rows),
    )
}

/// [`build_standalone_content_references`] over children already read
/// ([`child_references_by_row`] of the same rows).
pub(super) fn build_standalone_content_references_with_children(
    rows: &[MetadataTextRow],
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
    row_children: &[Option<RowChildReferences>],
) -> StandaloneContentReferences {
    let mut standalone_object_refs = object_refs.clone();
    for (uuid, form_ref) in form_refs {
        if let Some(reference) = form_source_reference_name(form_ref) {
            standalone_object_refs.insert(uuid.clone(), reference);
        }
    }
    for (uuid, template_ref) in template_refs {
        if let Some(reference) = template_source_reference_name(template_ref) {
            standalone_object_refs.insert(uuid.clone(), reference);
        }
    }
    for (uuid, subsystem_ref) in subsystem_refs {
        if let Some(reference) = subsystem_source_reference_name(subsystem_ref) {
            standalone_object_refs.insert(uuid.clone(), reference);
        }
    }

    // Each row read on its own, in parallel: its children's references, and
    // the form and template references its uuid-like values name. Applied in
    // row order, the second only where nothing named the uuid yet -- exactly
    // the sequential walk.
    let per_row = |(row, row_children): (&MetadataTextRow, &Option<RowChildReferences>)| {
        let row_children = row_children.as_ref()?;
        // `standalone_child_reference` with these form and template
        // references: theirs first, else the reading without them.
        let mut seen = BTreeSet::new();
        let mut children = Vec::new();
        for (child, _, base) in row_children {
            let reference = form_refs
                .get(&child.uuid)
                .and_then(form_source_reference_name)
                .or_else(|| {
                    template_refs
                        .get(&child.uuid)
                        .and_then(template_source_reference_name)
                })
                .or_else(|| base.clone());
            if let Some(reference) = reference
                && seen.insert(child.uuid.clone())
            {
                children.push((child.uuid.clone(), reference));
            }
        }
        let mut named = Vec::new();
        for uuid in uuid_like_values(&row.text) {
            if let Some(reference) = form_refs.get(&uuid).and_then(form_source_reference_name) {
                named.push((uuid, reference));
            } else if let Some(reference) = template_refs
                .get(&uuid)
                .and_then(template_source_reference_name)
            {
                named.push((uuid, reference));
            }
        }
        Some((children, named))
    };
    let found = parallel::install(|| {
        rows.par_iter()
            .zip(row_children.par_iter())
            .map(per_row)
            .collect::<Vec<_>>()
    })
    .unwrap_or_else(|_| rows.iter().zip(row_children.iter()).map(per_row).collect());
    for (children, named) in found.into_iter().flatten() {
        for (uuid, reference) in children {
            standalone_object_refs.insert(uuid, reference);
        }
        for (uuid, reference) in named {
            if standalone_object_refs.contains_key(&uuid) {
                continue;
            }
            standalone_object_refs.insert(uuid, reference);
        }
    }

    StandaloneContentReferences {
        object_refs: standalone_object_refs,
        storage_record_uuids: BTreeSet::new(),
    }
}

pub(super) fn build_standalone_object_reference_index_from_texts(
    rows: &[MetadataTextRow],
    required_refs: &BTreeSet<String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> BTreeMap<String, String> {
    let mut index = BTreeMap::new();
    if required_refs.is_empty() {
        return index;
    }

    for row in rows {
        if required_refs.contains(&row.file_name) {
            if let Some(name) =
                parse_configuration_reference_text_for_row(&row.text, &row.file_name)
            {
                index.insert(row.file_name.clone(), format!("Configuration.{name}"));
                continue;
            }
            let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
                continue;
            };
            let reference = if kind == "Subsystem" {
                subsystem_refs
                    .get(&header.uuid)
                    .and_then(subsystem_source_reference_name)
                    .unwrap_or_else(|| format!("{kind}.{}", header.name))
            } else {
                format!("{kind}.{}", header.name)
            };
            index.insert(row.file_name.clone(), reference);
        }

        let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
            continue;
        };
        if kind == enum_object::KIND {
            for (name, uuid) in enum_child_names(row, None) {
                if required_refs.contains(&uuid) {
                    index.insert(uuid, name);
                }
            }
            continue;
        }
        if kind == "HTTPService" {
            insert_required_http_service_child_role_refs(
                &mut index,
                &row.text,
                &header.uuid,
                &header.name,
                required_refs,
            );
        }
        for (child, marker_start) in
            nested_headers_with_offsets_matching_uuids(&row.text, &row.file_name, required_refs)
        {
            if index.contains_key(&child.uuid) {
                continue;
            }
            if let Some(reference) = standalone_child_reference(
                kind,
                &header.name,
                &row.text,
                marker_start,
                &child,
                form_refs,
                template_refs,
            ) {
                index.insert(child.uuid, reference);
            }
        }
    }

    index
}

pub(super) fn insert_required_http_service_child_role_refs(
    index: &mut BTreeMap<String, String>,
    text: &str,
    owner_uuid: &str,
    owner_name: &str,
    required_refs: &BTreeSet<String>,
) {
    for template in parse_http_service_url_templates_from_text(text, owner_uuid) {
        let template_ref = format!(
            "HTTPService.{owner_name}.URLTemplate.{}",
            template.header.name
        );
        if required_refs.contains(&template.header.uuid) {
            index.insert(template.header.uuid.clone(), template_ref.clone());
        }
        for method in template.methods {
            if required_refs.contains(&method.header.uuid) {
                index.insert(
                    method.header.uuid,
                    format!("{template_ref}.Method.{}", method.header.name),
                );
            }
        }
    }
}

pub(super) fn build_standalone_content_references_for_uuids(
    rows: &[MetadataTextRow],
    required_refs: &BTreeSet<String>,
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> StandaloneContentReferences {
    let mut standalone_object_refs = object_refs.clone();
    for uuid in required_refs {
        if standalone_object_refs.contains_key(uuid) {
            continue;
        }
        if let Some(reference) = form_refs.get(uuid).and_then(form_source_reference_name) {
            standalone_object_refs.insert(uuid.clone(), reference);
        } else if let Some(reference) = template_refs
            .get(uuid)
            .and_then(template_source_reference_name)
        {
            standalone_object_refs.insert(uuid.clone(), reference);
        } else if let Some(reference) = subsystem_refs
            .get(uuid)
            .and_then(subsystem_source_reference_name)
        {
            standalone_object_refs.insert(uuid.clone(), reference);
        }
    }

    for row in rows {
        let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
            continue;
        };
        if kind == enum_object::KIND {
            continue;
        }
        for (child, marker_start) in
            nested_headers_with_offsets_matching_uuids(&row.text, &row.file_name, required_refs)
        {
            if standalone_object_refs.contains_key(&child.uuid) {
                continue;
            }
            if let Some(reference) = standalone_child_reference(
                kind,
                &header.name,
                &row.text,
                marker_start,
                &child,
                form_refs,
                template_refs,
            ) {
                standalone_object_refs.insert(child.uuid, reference);
            }
        }
    }

    StandaloneContentReferences {
        object_refs: standalone_object_refs,
        storage_record_uuids: BTreeSet::new(),
    }
}

/// Qualify the links before rendering. Once written, a resolved UUID and a
/// literal link in the author's HTML can have exactly the same target text.
pub(super) fn externalize_help_references(refs: &mut BTreeMap<String, String>, owner: &str) {
    let child_prefix = format!("{owner}.");
    for reference in refs.values_mut() {
        if reference == owner || reference.starts_with(&child_prefix) {
            *reference = format!("External{reference}");
        }
    }
}

pub(super) fn build_help_reference_index(
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> BTreeMap<String, String> {
    let mut refs = object_refs.clone();
    for (uuid, form_ref) in form_refs {
        if let Some(reference) = form_source_reference_name(form_ref) {
            refs.insert(uuid.clone(), reference);
        }
    }
    for (uuid, template_ref) in template_refs {
        if let Some(reference) = template_source_reference_name(template_ref) {
            refs.insert(uuid.clone(), reference);
        }
    }
    for (uuid, subsystem_ref) in subsystem_refs {
        if let Some(reference) = subsystem_source_reference_name(subsystem_ref) {
            refs.insert(uuid.clone(), reference);
        }
    }
    refs
}

pub(super) fn nested_headers_with_offsets_matching_uuids(
    text: &str,
    owner_uuid: &str,
    uuids: &BTreeSet<String>,
) -> Vec<(MetadataHeader, usize)> {
    super::nested_headers_matching(text, owner_uuid, |uuid, _| uuids.contains(uuid))
}

/// Revision three also names ordinary metadata headers. Only a declared
/// catalog attribute whose typed header owns this identity is a field.
fn catalog_short_attribute(text: &str, marker: usize, child: &MetadataHeader) -> Option<()> {
    use ibcmd_format_schema::{basic_feature, catalog};

    let start = text[..marker].rfind(&format!("{{{},", catalog::CATALOG_ATTRIBUTE_CLASS))?;
    let group = split_1c_braced_fields(text, start)?;
    let [_, count, entries @ ..] = group.as_slice() else {
        return None;
    };
    if count.trim().parse::<usize>().ok()? != entries.len() {
        return None;
    }
    let contains = |field: &str| {
        field
            .as_bytes()
            .as_ptr_range()
            .contains(&text[marker..].as_ptr())
    };
    let entry = entries.iter().find(|entry| contains(entry))?;
    let parts = split_1c_braced_fields(entry.trim(), 0)?;
    let [wrapper, _] = parts.as_slice() else {
        return None;
    };
    let fields = split_1c_braced_fields(wrapper.trim(), 0)?;
    let [tag, body, ..] = fields.as_slice() else {
        return None;
    };
    if !basic_feature::is_short_catalog_attribute(tag.trim(), fields.len()) {
        return None;
    }
    let body = split_1c_braced_fields(body.trim(), 0)?;
    let (header, _) = super::attribute_header_and_pattern(&body)?;
    (contains(header)
        && super::metadata::is_metadata_header_text(header)
        && super::parse_metadata_header_from_text(header, &child.uuid)? == *child)
        .then_some(())
}

pub(super) fn standalone_child_reference(
    owner_kind: &str,
    owner_name: &str,
    text: &str,
    marker_start: usize,
    child: &MetadataHeader,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
) -> Option<String> {
    if owner_kind == queue::KIND {
        // Both inline kinds share the same wrapper. Only the collection
        // identifies the role in native 2.22 ConfigDumpInfo.
        let collection = queue::COLLECTIONS.iter().find(|collection| {
            is_offset_inside_any_list_marker(
                text,
                marker_start,
                &[&format!("{{{},", collection.class_uuid)],
            )
        })?;
        return Some(format!(
            "{owner_kind}.{owner_name}.{}.{}",
            collection.xml_tag, child.name
        ));
    }
    if let Some(reference) = form_refs
        .get(&child.uuid)
        .and_then(form_source_reference_name)
    {
        return Some(reference);
    }
    if let Some(reference) = template_refs
        .get(&child.uuid)
        .and_then(template_source_reference_name)
    {
        return Some(reference);
    }
    if owner_kind == "InformationRegister"
        && let Some(tag) = register_child_object_tag(owner_kind, text, marker_start)
    {
        return Some(format!("{owner_kind}.{owner_name}.{tag}.{}", child.name));
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 9) {
        return Some(format!("{owner_kind}.{owner_name}.Command.{}", child.name));
    }
    if owner_kind == "WebService" && is_offset_inside_metadata_object_code(text, marker_start, 1) {
        return Some(format!("WebService.{owner_name}.Operation.{}", child.name));
    }
    if owner_kind == "IntegrationService"
        && is_offset_inside_metadata_object_code(text, marker_start, 1)
    {
        return Some(format!(
            "IntegrationService.{owner_name}.IntegrationServiceChannel.{}",
            child.name
        ));
    }
    if let Some(tabular_section) = enclosing_metadata_header_for_code(text, marker_start, 11)
        && tabular_section.uuid != child.uuid
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.TabularSection.{}.Attribute.{}",
            tabular_section.name, child.name
        ));
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 11) {
        return Some(format!(
            "{owner_kind}.{owner_name}.TabularSection.{}",
            child.name
        ));
    }
    if is_offset_inside_tabular_section_attribute_list(text, marker_start)
        && let Some(tabular_section) = preceding_metadata_header_for_code(text, marker_start, 11)
        && tabular_section.uuid != child.uuid
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.TabularSection.{}.Attribute.{}",
            tabular_section.name, child.name
        ));
    }
    if owner_kind == "AccountingRegister"
        && is_offset_inside_register_dimension_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 6)
    {
        return Some(format!(
            "AccountingRegister.{owner_name}.Dimension.{}",
            child.name
        ));
    }
    if owner_kind == "AccountingRegister"
        && is_offset_inside_register_resource_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 2)
    {
        return Some(format!(
            "AccountingRegister.{owner_name}.Resource.{}",
            child.name
        ));
    }
    if owner_kind == "AccountingRegister"
        && is_offset_inside_accounting_register_attribute_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 2)
    {
        return Some(format!(
            "AccountingRegister.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if owner_kind == "AccumulationRegister"
        && is_offset_inside_accumulation_register_attribute_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 2)
    {
        // Same shape as the AccountingRegister arm above, and all 74
        // measured attribute headers satisfy the code-2 containment too
        // (see `is_offset_inside_accumulation_register_attribute_list`).
        return Some(format!(
            "AccumulationRegister.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if owner_kind == "CalculationRegister"
        && is_offset_inside_calculation_register_attribute_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 2)
    {
        return Some(format!(
            "CalculationRegister.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if owner_kind == "ChartOfCalculationTypes"
        && is_offset_inside_chart_of_calculation_types_attribute_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 2)
    {
        return Some(format!(
            "ChartOfCalculationTypes.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if owner_kind == "ChartOfAccounts"
        && is_offset_inside_chart_of_accounts_accounting_flag_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 6)
    {
        return Some(format!(
            "ChartOfAccounts.{owner_name}.AccountingFlag.{}",
            child.name
        ));
    }
    if owner_kind == "ChartOfAccounts"
        && is_offset_inside_chart_of_accounts_ext_dimension_accounting_flag_list(text, marker_start)
        && is_offset_inside_metadata_object_code(text, marker_start, 6)
    {
        return Some(format!(
            "ChartOfAccounts.{owner_name}.ExtDimensionAccountingFlag.{}",
            child.name
        ));
    }
    if metadata_kind_uses_register_resources(owner_kind)
        && is_offset_inside_register_resource_list(text, marker_start)
    {
        return Some(format!("{owner_kind}.{owner_name}.Resource.{}", child.name));
    }
    if metadata_kind_uses_register_resources(owner_kind)
        && is_offset_inside_register_dimension_list(text, marker_start)
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.Dimension.{}",
            child.name
        ));
    }
    if owner_kind == "Sequence" && is_offset_inside_sequence_dimension_list(text, marker_start) {
        return Some(format!("Sequence.{owner_name}.Dimension.{}", child.name));
    }
    if owner_kind == "CalculationRegister"
        && is_offset_inside_metadata_object_code(text, marker_start, 4)
        && is_offset_inside_calculation_register_recalculation_list(text, marker_start)
    {
        return Some(format!(
            "CalculationRegister.{owner_name}.Recalculation.{}",
            child.name
        ));
    }
    if owner_kind == ibcmd_format_schema::task::KIND
        && is_offset_inside_attribute_body(text, marker_start)
    {
        // The historical wrapper shares its revision with ordinary task
        // attributes. The parent collection identifies it without rewriting
        // the stored record. Detached current items still have a unique tag.
        use ibcmd_format_schema::{basic_feature, task};
        let collection = task::ADDRESSING_ATTRIBUTES_COLLECTION_CLASS;
        // Start outside the child's own header. V4 has the same tag as
        // the addressing wrapper, including on ordinary task attributes.
        // Without a counted prefix the marker itself remains the old
        // search boundary, including for a detached addressing wrapper.
        let header_start =
            super::enclosing_counted_block_start(text, marker_start).unwrap_or(marker_start);
        let wrapper = basic_feature::ADDRESSING_ATTRIBUTE_BASE
            .revision
            .revision_tag;
        if is_offset_inside_any_list_marker(
            text,
            header_start,
            &[&format!("{{{collection},"), &format!("{{{wrapper},")],
        ) {
            return Some(format!(
                "{owner_kind}.{owner_name}.{}.{}",
                ibcmd_format_schema::ObjectKind::AddressingAttribute.xml_name(),
                child.name
            ));
        }
    }
    if (owner_kind == ibcmd_format_schema::data_processor::KIND
        || metadata_kind_uses_code27_attributes(owner_kind))
        && is_offset_inside_attribute_body(text, marker_start)
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if metadata_kind_uses_code4_attributes(owner_kind)
        && is_offset_inside_metadata_object_code(text, marker_start, 4)
        && is_offset_inside_attribute_body(text, marker_start)
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if owner_kind == "BusinessProcess"
        && is_offset_inside_metadata_object_code(text, marker_start, 3)
        && is_offset_inside_attribute_body(text, marker_start)
        && !is_offset_inside_metadata_object_code(text, marker_start, 8)
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 5)
        || is_offset_inside_metadata_object_code(text, marker_start, 6)
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if owner_kind == ibcmd_format_schema::ObjectKind::Catalog.xml_name()
        && catalog_short_attribute(text, marker_start, child).is_some()
    {
        return Some(format!(
            "{owner_kind}.{owner_name}.Attribute.{}",
            child.name
        ));
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 8) {
        if let Some(tabular_section) = preceding_metadata_header_for_code(text, marker_start, 11) {
            return Some(format!(
                "{owner_kind}.{owner_name}.TabularSection.{}.Attribute.{}",
                tabular_section.name, child.name
            ));
        }
        return Some(format!("{owner_kind}.{owner_name}.Resource.{}", child.name));
    }
    if is_offset_inside_metadata_object_code(text, marker_start, 10) {
        return Some(format!(
            "{owner_kind}.{owner_name}.Dimension.{}",
            child.name
        ));
    }
    None
}

pub(super) fn metadata_kind_uses_register_resources(kind: &str) -> bool {
    ibcmd_format_schema::metadata_kind::metadata_kind_uses_register_resources(kind)
}

pub(super) fn metadata_kind_uses_code27_attributes(kind: &str) -> bool {
    ibcmd_format_schema::metadata_kind::metadata_kind_uses_code27_attributes(kind)
}

pub(super) fn metadata_kind_uses_code4_attributes(kind: &str) -> bool {
    ibcmd_format_schema::metadata_kind::metadata_kind_uses_code4_attributes(kind)
}

pub(super) fn is_offset_inside_register_resource_list(text: &str, offset: usize) -> bool {
    is_offset_inside_any_list_marker(
        text,
        offset,
        &ibcmd_format_schema::configuration_root::REGISTER_RESOURCE_LIST_MARKERS,
    )
}

pub(super) fn is_offset_inside_register_dimension_list(text: &str, offset: usize) -> bool {
    is_offset_inside_any_list_marker(
        text,
        offset,
        &ibcmd_format_schema::configuration_root::REGISTER_DIMENSION_LIST_MARKERS,
    )
}

pub(super) fn is_offset_inside_accounting_register_attribute_list(
    text: &str,
    offset: usize,
) -> bool {
    is_offset_inside_any_list_marker(
        text,
        offset,
        &[ibcmd_format_schema::configuration_root::ACCOUNTING_REGISTER_ATTRIBUTE_LIST_MARKER],
    )
}

use ibcmd_format_schema::configuration_root::COMMAND_COLLECTION_LIST_MARKERS;

/// True inside any owner's command collection.
pub(super) fn is_offset_inside_command_collection(text: &str, offset: usize) -> bool {
    is_offset_inside_any_list_marker(text, offset, &COMMAND_COLLECTION_LIST_MARKERS)
}

/// True inside the command collection declared by this owner family.
pub(super) fn is_offset_inside_owner_command_collection(
    owner_kind: &str,
    text: &str,
    offset: usize,
) -> bool {
    let Some(marker) =
        ibcmd_format_schema::configuration_root::owner_command_collection_marker(owner_kind)
    else {
        return is_offset_inside_command_collection(text, offset);
    };
    is_offset_inside_any_list_marker(text, offset, &[marker])
}

pub(super) fn is_offset_inside_accumulation_register_attribute_list(
    text: &str,
    offset: usize,
) -> bool {
    is_offset_inside_any_list_marker(
        text,
        offset,
        &[ibcmd_format_schema::configuration_root::ACCUMULATION_REGISTER_ATTRIBUTE_LIST_MARKER],
    )
}

/// True inside a calculation register's attribute list.
///
/// Measured on ERP УХ 3.2.12.6 (2026-08-25) over both extracted
/// `CalculationRegisters/*` storage elements: the headers inside this family's
/// spans are exactly the 25 and 9 `Attribute` uuids their native XML declares
/// -- none missing, no `Dimension` or `Resource` among them -- and all of them
/// satisfy the code-2 containment too. The kind's attributes were previously
/// read through `metadata_kind_uses_code4_attributes`, which also demands code
/// 4; none of the 34 carries it, so none was indexed.
pub(super) fn is_offset_inside_calculation_register_attribute_list(
    text: &str,
    offset: usize,
) -> bool {
    is_offset_inside_any_list_marker(text, offset, &["{1b304502-2216-440b-960f-60decd04bb5d,"])
}

/// True inside a chart of calculation types' own attribute list.
///
/// Measured the same way on `ChartsOfCalculationTypes/Начисления` and
/// `.../Удержания`: 95 and 33 headers inside this family's spans, all of them
/// `Attribute` and nothing else, all inside code 2. The remaining 20 and 9
/// attributes those charts declare belong to their tabular sections and sit in
/// a different family, which already resolves.
pub(super) fn is_offset_inside_chart_of_calculation_types_attribute_list(
    text: &str,
    offset: usize,
) -> bool {
    is_offset_inside_any_list_marker(text, offset, &["{0dc22ad2-476a-4794-afae-cfa7ed251752,"])
}

fn is_offset_inside_chart_of_accounts_accounting_flag_list(text: &str, offset: usize) -> bool {
    is_offset_inside_any_list_marker(text, offset, &["{78bd1243-c4df-46c3-8138-e147465cb9a4,"])
}

fn is_offset_inside_chart_of_accounts_ext_dimension_accounting_flag_list(
    text: &str,
    offset: usize,
) -> bool {
    is_offset_inside_any_list_marker(text, offset, &["{c70ca527-5042-4cad-a315-dcb4007e32a3,"])
}

fn is_offset_inside_sequence_dimension_list(text: &str, offset: usize) -> bool {
    is_offset_inside_any_list_marker(text, offset, &["{437488c0-35e2-11d6-a3c7-0050bae0a776,"])
}

/// Which of a chart of accounts' two flag collections to walk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ChartOfAccountsFlagFamily {
    Accounting,
    ExtDimensionAccounting,
}

/// The uuids a chart of accounts declares in one of its flag collections, in
/// the order its own record lists them.
///
/// That order is the order the platform writes the flags in, both in the
/// chart's metadata XML and in every `<AccountingFlags>` block of its
/// `Ext/Predefined.xml`: on all four charts of accounts of the stand the two
/// agree element for element, and the same holds for a seed whose declaration
/// order was permuted and re-imported (`accflag-seed1`/`seedtree2`).
pub(super) fn chart_of_accounts_declared_flag_uuids(
    text: &str,
    owner_uuid: &str,
    family: ChartOfAccountsFlagFamily,
) -> Vec<String> {
    nested_headers_with_offsets_from_text(text, owner_uuid, |marker_start| {
        let inside = match family {
            ChartOfAccountsFlagFamily::Accounting => {
                is_offset_inside_chart_of_accounts_accounting_flag_list(text, marker_start)
            }
            ChartOfAccountsFlagFamily::ExtDimensionAccounting => {
                is_offset_inside_chart_of_accounts_ext_dimension_accounting_flag_list(
                    text,
                    marker_start,
                )
            }
        };
        inside && is_offset_inside_metadata_object_code(text, marker_start, 6)
    })
    .into_iter()
    .map(|(header, _)| header.uuid)
    .collect()
}

/// The chart of characteristic types a chart of accounts declares as its own
/// `<ExtDimensionTypes>`.
///
/// Field 19 is the same carrier `parse_chart_of_accounts_properties` reads for
/// the metadata XML, and all four charts of the stand export that property
/// byte for byte. The predefined-data writer needs it because a predefined
/// item uuid is unique only inside its owner: `uh` stores
/// `23114858-dd43-4912-aa6c-cf52cfa4b660` under both
/// `ВидыСубконтоХозрасчетные` and `ВидыСубконтоМеждународные`, and
/// `Хозрасчетный` names the first of the two -- the one it declares here.
pub(super) fn chart_of_accounts_ext_dimension_types_reference(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    let root = split_information_register_braced_fields(text.trim_start_matches('\u{feff}'))?;
    if root.len() != 10 || root.first()?.trim() != "1" || root.get(2)?.trim() != "7" {
        return None;
    }
    let fields = split_information_register_braced_fields(root.get(1)?)?;
    if fields.len() != 57 || fields.first()?.trim() != "32" {
        return None;
    }
    let raw = fields.get(19)?;
    if parse_information_register_uuid(raw)
        .is_some_and(|uuid| information_register_uuid_is_zero(&uuid))
    {
        return Some(None);
    }
    parse_chart_direct_object_reference(raw, "ChartOfCharacteristicTypes", object_refs).map(Some)
}

pub(super) const RECALCULATION_DIMENSION_LIST_MARKER: &str = "3c456b74-4ea5-4b22-a957-e9fad9133b54";

fn is_offset_inside_recalculation_dimension_list(text: &str, offset: usize) -> bool {
    is_offset_inside_any_list_marker(text, offset, &["{3c456b74-4ea5-4b22-a957-e9fad9133b54,"])
}

pub(super) fn is_offset_inside_any_list_marker(
    text: &str,
    offset: usize,
    markers: &[&str],
) -> bool {
    markers.iter().any(|marker| {
        let Some(start) = text[..offset].rfind(marker) else {
            return false;
        };
        scan_1c_braced_value(text, start)
            .map(|end| offset < end)
            .unwrap_or(false)
    })
}

pub(super) fn is_offset_inside_calculation_register_recalculation_list(
    text: &str,
    offset: usize,
) -> bool {
    const RECALCULATION_LIST_MARKER: &str = "{274bf899-db0e-4df6-8ab5-67bf6371ec0b,";
    let Some(start) = text[..offset].rfind(RECALCULATION_LIST_MARKER) else {
        return false;
    };
    scan_1c_braced_value(text, start)
        .map(|end| offset < end)
        .unwrap_or(false)
}

pub(super) fn calculation_register_recalculation_uuids_from_text(text: &str) -> Vec<String> {
    const RECALCULATION_LIST_MARKER: &str = "{274bf899-db0e-4df6-8ab5-67bf6371ec0b,";
    let mut uuids = Vec::new();
    let mut seen = BTreeSet::new();
    let mut offset = 0usize;
    while let Some(relative_start) = text[offset..].find(RECALCULATION_LIST_MARKER) {
        let start = offset + relative_start;
        offset = start + RECALCULATION_LIST_MARKER.len();
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        let Some(fields) = split_1c_braced_fields(&text[start..end], 0) else {
            continue;
        };
        let count = fields
            .get(1)
            .and_then(|field| field.trim().parse::<usize>().ok())
            .unwrap_or(0);
        for uuid in fields
            .iter()
            .skip(2)
            .take(count)
            .filter_map(|field| parse_non_zero_uuid(field.trim()))
        {
            if seen.insert(uuid.clone()) {
                uuids.push(uuid);
            }
        }
    }
    uuids
}

pub(super) fn is_offset_inside_tabular_section_attribute_list(text: &str, offset: usize) -> bool {
    is_offset_inside_any_list_marker(
        text,
        offset,
        &[
            "{5d24a9d1-098e-11d6-b9b8-0050bae0a95d,",
            "{888744e1-b616-11d4-9436-004095e12fc7,",
            "{c339c860-29e2-11d6-a3c7-0050bae0a776,",
        ],
    )
}

pub(super) fn template_source_reference_name(
    template_ref: &TemplateSourceReference,
) -> Option<String> {
    use ibcmd_metadata_model::metadata_model::index::kind_of_collection;
    use ibcmd_schema::metadata_kind::{COMMON_TEMPLATE_KIND, TEMPLATE_KIND};

    let path = &template_ref.relative_path;
    let template_name = path.file_stem()?.to_str()?;
    let directory = path.parent()?;
    if kind_of_collection(directory.to_str()?) == Some(COMMON_TEMPLATE_KIND) {
        return Some(format!("CommonTemplate.{template_name}"));
    }
    if kind_of_collection(directory.file_name()?.to_str()?) != Some(TEMPLATE_KIND) {
        return None;
    }
    let owner = source_owner_reference_name(directory.parent()?)?;
    Some(format!("{owner}.Template.{template_name}"))
}

pub(super) fn subsystem_source_reference_name(
    subsystem_ref: &SubsystemSourceReference,
) -> Option<String> {
    let mut names = Vec::new();
    for part in subsystem_ref
        .relative_path
        .iter()
        .filter_map(|part| part.to_str())
    {
        if part == "Subsystems" {
            continue;
        }
        let name = Path::new(part).file_stem()?.to_str()?;
        names.push(name.to_string());
    }
    let mut names = names.into_iter();
    let first = names.next()?;
    let mut reference = format!("Subsystem.{first}");
    for name in names {
        reference.push_str(".Subsystem.");
        reference.push_str(&name);
    }
    Some(reference)
}

#[allow(dead_code)]
pub(super) fn build_metadata_field_reference_index(rows: &[ConfigRow]) -> BTreeMap<String, String> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_metadata_field_reference_index_from_texts(&metadata_texts)
}

pub(super) fn build_metadata_field_reference_index_from_texts(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, String> {
    build_metadata_field_reference_index_with_children(rows, None)
}

pub(super) fn build_metadata_field_reference_index_with_children(
    rows: &[MetadataTextRow],
    row_children: Option<&[Option<RowChildReferences>]>,
) -> BTreeMap<String, String> {
    // Keep row order so a later owner still wins a shared UUID.
    let per_row = |(i, row): (usize, &MetadataTextRow)| {
        // Enum children are deliberately absent from child_references_by_row.
        if row.kind.as_deref() != Some(enum_object::KIND)
            && let Some(Some(children)) = row_children.and_then(|all| all.get(i))
        {
            return children
                .iter()
                .map(|(header, _, _)| (header.uuid.clone(), header.name.clone()))
                .collect::<Vec<_>>();
        }
        nested_metadata_headers_from_text(&row.text, &row.file_name)
            .into_iter()
            .map(|header| (header.uuid, header.name))
            .collect::<Vec<_>>()
    };
    let found = parallel::install(|| rows.par_iter().enumerate().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().enumerate().map(per_row).collect());
    let mut index = BTreeMap::new();
    for pairs in found {
        index.extend(pairs);
    }
    index
}

/// The single reference type each nested metadata child is *declared* to hold,
/// keyed by that child's uuid.
///
/// The child names themselves already have an index -- this is its type-side
/// twin, built from the same walk over the same headers. A child that declares
/// no type, several types, or a non-reference type is left out entirely rather
/// than approximated: the only consumer dereferences the declared type to reach
/// its standard attributes, and a value with more than one possible type has no
/// single set of those.
/// The one platform type this index has to name in its own right.
///
/// A data-composition settings composer is not a configuration type, so it is
/// absent from the type index and the child that declares it came out with no
/// declared type at all -- which is what left the settings-composer route with
/// nothing to check a chain segment against.  The row names exactly that one
/// platform type; every other builtin stays out, so no other child changes its
/// answer.
fn settings_composer_builtin_type_reference(type_id: &str) -> Option<&'static str> {
    builtin_type_reference(type_id).or_else(|| {
        type_id
            .eq_ignore_ascii_case(DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_UUID)
            .then_some(DATA_PROCESSOR_SETTINGS_COMPOSER_TYPE_NAME)
    })
}

pub(super) fn build_metadata_field_type_reference_index_from_texts(
    rows: &[MetadataTextRow],
    type_index: &BTreeMap<String, String>,
    reused_references: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<String, String> {
    let per_row = |row: &MetadataTextRow| {
        // Each child's type is read from the values enclosing its header, so
        // the record's nesting is read once for all of its children.
        let _brace_jumps = register_brace_jumps([row.text.as_str()]);
        let mut pairs = Vec::new();
        for (header, marker_start) in
            nested_headers_with_offsets_from_text(&row.text, &row.file_name, |_| true)
        {
            let value_types = parse_metadata_child_value_types_with_builtin(
                &row.text,
                marker_start,
                &header.uuid,
                type_index,
                settings_composer_builtin_type_reference,
            );
            let [ConstantValueType::Reference { reference }] = value_types.as_slice() else {
                continue;
            };
            // The UUID key alone cannot distinguish different reference
            // types declared by two owners of a copied attribute.
            if !reused_references.is_empty()
                && let Some(paths) = reused_references.get(&header.uuid.to_ascii_lowercase())
                && paths.len() > 1
                && let (Some(kind), Some(owner)) = (row.kind.as_deref(), row.header.as_ref())
                && let Some(path) = standalone_child_reference(
                    kind,
                    &owner.name,
                    &row.text,
                    marker_start,
                    &header,
                    &BTreeMap::new(),
                    &BTreeMap::new(),
                )
                && paths.contains(&path)
            {
                pairs.push((path, reference.clone()));
            }
            pairs.push((header.uuid, reference.clone()));
        }
        pairs
    };
    let found = parallel::install(|| rows.par_iter().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().map(per_row).collect());
    let mut index = BTreeMap::new();
    for pairs in found {
        index.extend(pairs);
    }
    index.extend(catalog_single_owner_type_entries(rows));
    index
}

fn single_catalog_owner_uuid(value: &str) -> Option<String> {
    let list = ibcmd_restructure::brace::parse_row_strict(value.trim().as_bytes()).ok()?;
    let mut ids =
        ibcmd_ir::db_object_codec::checked_reference_ids(&list, catalog::F_OWNERS).ok()?;
    let owner = ids.next()?.ok()?;
    if ids.next().is_some() {
        return None;
    }
    parse_information_register_non_zero_uuid(owner)
}

/// `owner-of:cfg:CatalogRef.<catalogue>` -> `cfg:CatalogRef.<owner>` for every
/// catalogue whose `<Owners>` names exactly one catalogue: the type a chain
/// reaches through the catalogue's `Owner`, so that a further member of the
/// owner can be named. 1С:Конвертация данных `Catalogs/Свойства` binds
/// `Объект.СвойствоВышестоящегоРелиза.Owner.Owner`.
fn catalog_single_owner_type_entries(rows: &[MetadataTextRow]) -> Vec<(String, String)> {
    let catalogs = rows
        .iter()
        .filter(|row| row.kind.as_deref() == Some("Catalog"))
        .filter_map(|row| Some((row.header.as_ref()?.uuid.to_ascii_lowercase(), row)))
        .collect::<BTreeMap<_, _>>();
    let mut entries = Vec::new();
    for row in catalogs.values() {
        let Some(header) = row.header.as_ref() else {
            continue;
        };
        let Some(owner_uuid) = indexed_owner_fields("Catalog", &row.text, header)
            .and_then(|fields| fields.get(catalog::F_OWNERS))
            .and_then(single_catalog_owner_uuid)
        else {
            continue;
        };
        let Some(owner) = catalogs
            .get(&owner_uuid.to_ascii_lowercase())
            .and_then(|owner| owner.header.as_ref())
        else {
            continue;
        };
        entries.push((
            format!("owner-of:cfg:CatalogRef.{}", header.name),
            format!("cfg:CatalogRef.{}", owner.name),
        ));
    }
    entries
}

/// The *ordered* names of every information-register dimension that declares
/// itself master, keyed by the register's uuid.
///
/// The alphabetic field index beside it cannot serve this: it sorts its keys, it
/// mixes resources and attributes in with the dimensions, and it carries no
/// master flag. The one consumer needs the declaration order because it selects
/// a dimension positionally.
///
/// The header walk preserves declaration order. The attribute IR decoder
/// validates each complete dimension and supplies its Master flag.
pub(super) fn build_information_register_master_dimension_index_from_texts(
    rows: &[MetadataTextRow],
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    preserve_raw_data_paths: bool,
) -> InformationRegisterMasterDimensionIndex {
    // The dimensions every register declares, counted in one pass over the
    // owner graph: filtering all of it once per register was quadratic, and
    // ERP УХ spent most of its field-index time there.
    let mut declared_dimensions = std::collections::HashMap::<&str, usize>::new();
    for reference in object_refs.values() {
        if let Some((register, name)) = reference
            .strip_prefix("InformationRegister.")
            .and_then(|rest| rest.split_once(".Dimension."))
            && !name.is_empty()
            && !name.contains('.')
        {
            *declared_dimensions.entry(register).or_default() += 1;
        }
    }
    let entries = |row: &MetadataTextRow| {
        information_register_master_dimension_entry(
            row,
            &declared_dimensions,
            type_index,
            object_refs,
            form_refs,
            preserve_raw_data_paths,
        )
    };
    let found = parallel::install(|| rows.par_iter().filter_map(entries).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().filter_map(entries).collect());
    let mut index = InformationRegisterMasterDimensionIndex::new();
    for (register_uuid, masters) in found {
        index.insert(register_uuid, masters);
    }
    index
}

fn information_register_master_dimension_entry(
    row: &MetadataTextRow,
    declared_dimensions: &std::collections::HashMap<&str, usize>,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    preserve_raw_data_paths: bool,
) -> Option<(String, Vec<String>)> {
    {
        let (Some("InformationRegister"), Some(register)) =
            (row.kind.as_deref(), row.header.as_ref())
        else {
            return None;
        };
        // Each dimension is read from the values enclosing its header.
        let _brace_jumps = register_brace_jumps([row.text.as_str()]);
        let dimension_prefix = format!("InformationRegister.{}.Dimension.", register.name);
        let expected_dimensions = declared_dimensions
            .get(register.name.as_str())
            .copied()
            .unwrap_or(0);
        let mut decoded_dimensions = 0usize;
        let mut dimension_scan = Vec::new();
        for (field, marker_start) in
            nested_headers_with_offsets_from_text(&row.text, &row.file_name, |_| true)
        {
            let declared_dimension = object_refs.get(&field.uuid).is_some_and(|reference| {
                reference
                    .strip_prefix(&dimension_prefix)
                    .is_some_and(|name| !name.is_empty() && !name.contains('.'))
            });
            if !declared_dimension {
                continue;
            }
            let Some(master) = parse_information_register_dimension_payload(
                &row.text,
                marker_start,
                &field,
                &register.name,
                type_index,
                object_refs,
                form_refs,
                preserve_raw_data_paths,
            ) else {
                dimension_scan.push(None);
                continue;
            };
            decoded_dimensions += 1;
            dimension_scan.push(Some((field.name, master)));
        }
        // An empty vector is a decoded declaration too: it proves the register
        // has no master dimensions. It is inserted only when every dimension
        // the owner graph declares was decoded, so parser silence can never be
        // mistaken for an empty declaration.
        information_register_known_master_dimension_prefix(
            &dimension_scan,
            expected_dimensions,
            decoded_dimensions,
        )
        .map(|masters| (register.uuid.clone(), masters))
    }
}

/// The master-dimension positions proven by a left-to-right declaration scan.
///
/// A complete scan proves the whole vector, including an empty one. An
/// incomplete scan proves only master dimensions before its first refused
/// declaration: a later refusal cannot change their positions, while anything
/// after it may have been shifted by an unknown master and is discarded.
pub(super) fn information_register_known_master_dimension_prefix(
    scan: &[Option<(String, bool)>],
    expected_dimensions: usize,
    decoded_dimensions: usize,
) -> Option<Vec<String>> {
    if scan.len() != expected_dimensions {
        return None;
    }
    let complete = decoded_dimensions == expected_dimensions && scan.iter().all(Option::is_some);
    let prefix = scan
        .iter()
        .map_while(|entry| entry.as_ref())
        .filter(|(_, master)| *master)
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    (complete || !prefix.is_empty()).then_some(prefix)
}

pub(super) fn build_information_register_field_reference_index_from_texts(
    rows: &[MetadataTextRow],
    type_index: &BTreeMap<String, String>,
    type_set_leaves: &MetadataTypeSetLeafIndex,
) -> InformationRegisterFieldReferenceIndex {
    let row_fields = parallel::install(|| {
        rows.par_iter()
            .filter_map(|row| {
                information_register_field_reference_entries(row, type_index, type_set_leaves)
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_else(|_| {
        rows.iter()
            .filter_map(|row| {
                information_register_field_reference_entries(row, type_index, type_set_leaves)
            })
            .collect()
    });
    let mut fields_by_register = BTreeMap::<String, BTreeMap<String, BTreeSet<String>>>::new();
    for (register_uuid, fields) in row_fields {
        for (field_reference, value_owner_references) in fields {
            fields_by_register
                .entry(register_uuid.clone())
                .or_default()
                .entry(field_reference)
                .or_default()
                .extend(value_owner_references);
        }
    }
    fields_by_register
        .into_iter()
        .map(|(register_uuid, fields)| {
            (
                register_uuid,
                fields
                    .into_iter()
                    .map(|(field_reference, value_owner_references)| {
                        InformationRegisterFieldReference {
                            field_reference,
                            value_owner_references,
                        }
                    })
                    .collect(),
            )
        })
        .collect()
}

#[expect(
    clippy::type_complexity,
    reason = "moved verbatim in #559; cleanup later"
)]
fn information_register_field_reference_entries(
    row: &MetadataTextRow,
    type_index: &BTreeMap<String, String>,
    type_set_leaves: &MetadataTypeSetLeafIndex,
) -> Option<(String, Vec<(String, BTreeSet<String>)>)> {
    let (Some("InformationRegister"), Some(register)) = (row.kind.as_deref(), row.header.as_ref())
    else {
        return None;
    };
    // Each field is read from the values enclosing its header.
    let _brace_jumps = register_brace_jumps([row.text.as_str()]);
    let mut entries = Vec::new();
    for (field, marker_start) in
        nested_headers_with_offsets_from_text(&row.text, &row.file_name, |_| true)
    {
        let Some(tag) = register_child_object_tag("InformationRegister", &row.text, marker_start)
        else {
            continue;
        };
        let Some(value_types) = parse_information_register_child_value_types(
            &row.text,
            marker_start,
            &field,
            tag,
            type_index,
        ) else {
            continue;
        };
        let value_owner_references =
            information_register_value_owner_references(&value_types, type_set_leaves);
        if value_owner_references.is_empty() {
            continue;
        }
        entries.push((
            format!("InformationRegister.{}.{tag}.{}", register.name, field.name),
            value_owner_references,
        ));
    }
    (!entries.is_empty()).then(|| (register.uuid.clone(), entries))
}

/// The leaves every *named type set* of the configuration declares.
///
/// A `cfg:DefinedType.X` or a `cfg:Characteristic.X` is a name, not a type: the
/// leaves it stands for are declared by another metadata object, and nothing in
/// the bytes of a field that carries the name says what they are. Two readers
/// need exactly that declaration -- the information-register value-owner route,
/// which used to keep the owners of the reference leaves and throw the leaves
/// away, and the `<FillValue>` writer, which has to know whether a string is
/// among them. Keeping the leaves keeps one table: the owners are derived from
/// them where they are needed, so the two readers cannot drift apart.
pub(super) fn build_metadata_type_set_leaf_index_from_texts(
    rows: &[MetadataTextRow],
    type_index: &BTreeMap<String, String>,
) -> MetadataTypeSetLeafIndex {
    let per_row = |row: &MetadataTextRow| type_set_leaf_entry(row, type_index);
    parallel::install(|| rows.par_iter().filter_map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().filter_map(per_row).collect())
        .into_iter()
        .collect()
}

fn type_set_leaf_entry(
    row: &MetadataTextRow,
    type_index: &BTreeMap<String, String>,
) -> Option<(String, Vec<ConstantValueType>)> {
    std::iter::once(row)
        .filter_map(|row| {
            let header = row.header.as_ref()?;
            // A defined type is recognised the way its own writer recognises
            // it -- object code `0` plus the header/pattern shape -- and not
            // through `row.kind`, which never spells `DefinedType`: object code
            // `0` with the header in field 1 is a functional-option parameter,
            // a language or an integration service, and a defined type carries
            // its header in field 3 instead. The predecessor index keyed off
            // `row.kind` and was therefore empty on every configuration of the
            // stand.
            if row.object_code == Some(0)
                && let Some(fields) = DefinedTypeIndexFields::from_row(row)
            {
                let leaves = fields.value_types(&header.uuid, type_index)?;
                return (!leaves.is_empty())
                    .then(|| (format!("cfg:DefinedType.{}", header.name), leaves));
            }
            // The characteristic type set of a chart of characteristic types is
            // the chart's own declared `<Type>`, read from the very same slot
            // and with the very same pattern parser the chart's own writer
            // reads it with.
            if row.kind.as_deref() == Some("ChartOfCharacteristicTypes") {
                let value_types = chart_of_characteristic_types_declared_value_types(
                    &row.text, header, type_index,
                )?;
                return Some((format!("cfg:Characteristic.{}", header.name), value_types));
            }
            None
        })
        .next()
}

pub(super) fn information_register_value_owner_references(
    value_types: &[ConstantValueType],
    type_set_leaves: &MetadataTypeSetLeafIndex,
) -> BTreeSet<String> {
    value_types
        .iter()
        .flat_map(|value_type| match value_type {
            ConstantValueType::Reference { reference } => {
                parse_generated_metadata_reference_owner(reference)
                    .map(|owner| owner.owner_reference())
                    .into_iter()
                    .collect::<BTreeSet<_>>()
            }
            // The owners of a named set are the owners of the leaves it
            // declares -- derived here rather than stored beside them, so the
            // leaves and their owners are one fact read one way.
            ConstantValueType::ReferenceTypeSet { reference } => type_set_leaves
                .get(reference)
                .map(|leaves| {
                    leaves
                        .iter()
                        .filter_map(|value_type| match value_type {
                            ConstantValueType::Reference { reference } => {
                                parse_generated_metadata_reference_owner(reference)
                                    .map(|owner| owner.owner_reference())
                            }
                            _ => None,
                        })
                        .collect::<BTreeSet<_>>()
                })
                .unwrap_or_default(),
            _ => BTreeSet::new(),
        })
        .collect()
}

#[allow(dead_code)]
pub(super) fn build_form_source_reference_index(
    rows: &[ConfigRow],
) -> BTreeMap<String, FormSourceReference> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_complete_form_source_reference_index(&metadata_texts)
}

pub(super) fn build_complete_form_source_reference_index(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, FormSourceReference> {
    build_form_refs_for_rows(&SourceRows::new(rows, None))
}

pub(super) fn build_form_refs_for_rows(
    sources: &SourceRows<'_>,
) -> BTreeMap<String, FormSourceReference> {
    let rows = sources.texts;
    // Both direct and wrapped forms use the same owner index.
    let is_form = |row: &MetadataTextRow| {
        is_form_metadata_text(&row.text, &row.file_name)
            || super::is_direct_code14_form_metadata_text(&row.text, &row.file_name)
    };
    let form_flags = parallel::install(|| rows.par_iter().map(is_form).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().map(is_form).collect());
    let forms = rows
        .iter()
        .zip(&form_flags)
        .filter(|(_, is_form)| **is_form)
        .filter_map(|(row, _)| Some((row, row.header.as_ref()?)))
        .collect::<Vec<_>>();
    if forms.is_empty() {
        return BTreeMap::new();
    }
    let form_uuids = forms
        .iter()
        .map(|(_, form)| form.uuid.clone())
        .collect::<BTreeSet<_>>();

    // Each owner's form uuids, in parallel; each form's owners form a set, so
    // the order they are added in does not matter.
    // The owner directory of an EDS child carries its own chain, which the
    // row's folder alone does not name.
    let eds_dirs = sources.owner_dirs();
    let owned = |(row, is_form): (&MetadataTextRow, &bool)| {
        if *is_form || !sources.may_own(row) {
            return None;
        }
        let (Some(kind), Some(folder), Some(header)) =
            (row.kind.as_deref(), row.folder, row.header.as_ref())
        else {
            return None;
        };
        if !metadata_kind_can_own_forms(kind) {
            return None;
        }
        let owner_path = eds_dirs.get(&header.uuid).cloned().unwrap_or_else(|| {
            PathBuf::from(folder).join(sanitize_source_path_segment(&header.name))
        });
        let references = owned_form_uuid_values_matching(&row.text, &form_uuids)?;
        Some((owner_path, references))
    };
    let found = parallel::install(|| {
        rows.par_iter()
            .zip(form_flags.par_iter())
            .map(owned)
            .collect::<Vec<_>>()
    })
    .unwrap_or_else(|_| rows.iter().zip(form_flags.iter()).map(owned).collect());
    let mut owner_paths_by_ref = BTreeMap::<String, BTreeSet<PathBuf>>::new();
    for (owner_path, references) in found.into_iter().flatten() {
        for reference in references {
            owner_paths_by_ref
                .entry(reference)
                .or_default()
                .insert(owner_path.clone());
        }
    }

    let mut index = BTreeMap::new();
    for (row, form) in forms {
        let owner = owner_paths_by_ref
            .get(&form.uuid)
            .filter(|paths| paths.len() == 1)
            .and_then(BTreeSet::first);
        let (directory, kind) = match owner {
            Some(path) => (path.join("Forms"), "Form"),
            // Direct records are owned forms. Never invent a common form for
            // an absent or ambiguous owner.
            None if super::is_direct_code14_form_metadata_text(&row.text, &row.file_name) => {
                continue;
            }
            None => (PathBuf::from("CommonForms"), "CommonForm"),
        };
        let relative_path = directory
            .join(sanitize_source_path_segment(&form.name))
            .with_extension("xml");
        index.insert(
            form.uuid.clone(),
            FormSourceReference {
                relative_path,
                kind,
            },
        );
    }

    index
}

#[cfg(test)]
pub(super) fn build_form_owner_resolution_diagnostics_from_texts(
    rows: &[MetadataTextRow],
    declared_common_forms: Option<&BTreeSet<String>>,
) -> BTreeMap<String, String> {
    form_owner_diagnostics(&SourceRows::new(rows, None), declared_common_forms)
}

/// A bodyless, adopted CommonForm is its own root child. Its Form state
/// alone cannot distinguish it from a form whose subordinate owner is lost.
pub(super) fn extension_common_forms(
    rows: &[MetadataTextRow],
    files: &BTreeSet<String>,
    extension: &super::extension::ExtensionContext,
) -> BTreeSet<String> {
    use ibcmd_format_schema::extension_properties::guid_for;
    use ibcmd_schema::configuration_root::COMMON_FORM_KIND;

    let mut roots = rows.iter().filter(|row| {
        parse_configuration_header_uuid(&row.text).is_some_and(|id| extension.is_root_header(&id))
    });
    let Some(root) = roots.next() else {
        return BTreeSet::new();
    };
    let Some(layout) = parse_configuration_root_layout(&root.text, &root.file_name) else {
        return BTreeSet::new();
    };
    let Some(guid) = guid_for(COMMON_FORM_KIND, "Form") else {
        return BTreeSet::new();
    };
    let mut seen = BTreeSet::new();
    let mut forms = BTreeSet::new();
    for family in layout.child_families {
        for id in family.children {
            if !seen.insert(id.clone()) {
                return BTreeSet::new();
            }
            if family.kind == Some(COMMON_FORM_KIND)
                && files.contains(&id)
                && !files.contains(&format!("{id}.0"))
                && let Some(header) = extension.adopted(&id)
                && header.extended_object.is_some()
                && header.properties.iter().any(|(key, state)| {
                    key.eq_ignore_ascii_case(guid)
                        && header.common_form_block(key, *state).is_some()
                })
            {
                forms.insert(id);
            }
        }
    }
    if roots.next().is_some() {
        return BTreeSet::new();
    }
    forms
}

pub(super) fn form_owner_diagnostics(
    sources: &SourceRows<'_>,
    declared_common_forms: Option<&BTreeSet<String>>,
) -> BTreeMap<String, String> {
    let rows = sources.texts;
    let mut forms = Vec::<MetadataHeader>::new();
    let mut owner_paths_by_ref = BTreeMap::<String, BTreeSet<PathBuf>>::new();

    for row in rows {
        if is_form_metadata_text(&row.text, &row.file_name)
            && let Some(header) = row.header.as_ref()
        {
            forms.push(header.clone());
        }
    }
    let form_uuids = forms
        .iter()
        .map(|form| form.uuid.clone())
        .collect::<BTreeSet<_>>();

    for row in rows {
        if !sources.may_own(row) || is_form_metadata_text(&row.text, &row.file_name) {
            continue;
        }
        let (Some(kind), Some(folder), Some(header)) =
            (row.kind.as_deref(), row.folder, row.header.as_ref())
        else {
            continue;
        };
        if !metadata_kind_can_own_forms(kind) {
            continue;
        }
        let owner_path = PathBuf::from(folder).join(sanitize_source_path_segment(&header.name));
        let Some(references) = owned_form_uuid_values_matching(&row.text, &form_uuids) else {
            continue;
        };
        for reference in references {
            owner_paths_by_ref
                .entry(reference)
                .or_default()
                .insert(owner_path.clone());
        }
    }

    let mut diagnostics = BTreeMap::new();
    for form in forms {
        let owner_paths = owner_paths_by_ref.get(&form.uuid);
        let owner_count = owner_paths.map_or(0, BTreeSet::len);
        let expected_owners =
            if declared_common_forms.is_some_and(|forms| forms.contains(&form.uuid)) {
                0
            } else {
                1
            };
        if owner_count == expected_owners {
            continue;
        }

        let candidates = owner_paths
            .map(|paths| {
                paths
                    .iter()
                    .map(|path| path.to_string_lossy().replace('\\', "/"))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let candidates = if candidates.is_empty() {
            "none".to_string()
        } else {
            candidates.join(", ")
        };
        let owner_label = if expected_owners == 1 {
            "owner"
        } else {
            "owners"
        };
        diagnostics.insert(
            format!("{}.0", form.uuid),
            format!(
                "form \"{}\" ({}) owner resolution expected exactly {expected_owners} {owner_label}, found {}; candidates: {}; fallback path: CommonForms/{}.xml",
                form.name,
                form.uuid,
                owner_count,
                candidates,
                sanitize_source_path_segment(&form.name)
            ),
        );
    }

    diagnostics
}

// Platform-level 1C markers for owned form lists in metadata blobs. These are
// not configuration object UUIDs and must not be replaced with DB-specific IDs.
#[allow(dead_code)]
pub(super) fn build_template_source_reference_index(
    rows: &[ConfigRow],
) -> BTreeMap<String, TemplateSourceReference> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_template_source_reference_index_from_texts(rows, &metadata_texts)
}

pub(super) fn build_template_source_reference_index_from_texts(
    rows: &[ConfigRow],
    metadata_texts: &[MetadataTextRow],
) -> BTreeMap<String, TemplateSourceReference> {
    build_template_refs_for_rows(rows, &SourceRows::new(metadata_texts, None))
}

pub(super) fn build_template_refs_for_rows<'a>(
    rows: &[ConfigRow],
    sources: &SourceRows<'a>,
) -> BTreeMap<String, TemplateSourceReference> {
    let metadata_texts = sources.texts;
    let rows_by_file_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    // The owner directory of an EDS child carries its own chain, which the
    // row's folder alone does not name.
    let eds_dirs = sources.owner_dirs();
    // Which rows are templates and which can own one, in parallel; then only
    // the uuid-like values that name a template are kept for the owners (the
    // index below asks for nothing else), in row order.
    enum TemplateRow<'a> {
        /// The template row and whether it is a row of its own family (a
        /// `CommonTemplate`) rather than a child of some owner.
        Template(MetadataHeader, super::TemplateDeclaration),
        Owner(&'a MetadataTextRow, PathBuf),
    }
    let classify = |row: &'a MetadataTextRow| -> Option<TemplateRow<'a>> {
        if let Some(declaration) = row.template_declaration() {
            return row
                .header
                .clone()
                .map(|header| TemplateRow::Template(header, declaration));
        }
        let (Some(kind), Some(folder), Some(header)) =
            (row.kind.as_deref(), row.folder, row.header.as_ref())
        else {
            return None;
        };
        if !metadata_kind_can_own_templates(kind) || !sources.may_own(row) {
            return None;
        }
        let owner_path = eds_dirs.get(&header.uuid).cloned().unwrap_or_else(|| {
            PathBuf::from(folder).join(sanitize_source_path_segment(&header.name))
        });
        Some(TemplateRow::Owner(row, owner_path))
    };
    let classified =
        parallel::install(|| metadata_texts.par_iter().map(classify).collect::<Vec<_>>())
            .unwrap_or_else(|_| metadata_texts.iter().map(classify).collect());
    let mut templates = Vec::new();
    let mut owners = Vec::new();
    for row in classified.into_iter().flatten() {
        match row {
            TemplateRow::Template(header, declaration) => templates.push((header, declaration)),
            TemplateRow::Owner(row, owner_path) => owners.push((row, owner_path)),
        }
    }
    let template_uuids = templates
        .iter()
        .map(|(template, _)| template.uuid.as_str())
        .collect::<std::collections::HashSet<_>>();
    let named = |(row, _): &(&MetadataTextRow, PathBuf)| {
        uuid_like_values(&row.text)
            .into_iter()
            .filter(|reference| template_uuids.contains(reference.as_str()))
            .collect::<Vec<_>>()
    };
    let owner_refs = parallel::install(|| owners.par_iter().map(named).collect::<Vec<_>>())
        .unwrap_or_else(|_| owners.iter().map(named).collect());
    let mut owner_paths_by_ref = BTreeMap::<String, Vec<PathBuf>>::new();
    for ((_, owner_path), references) in owners.iter().zip(owner_refs) {
        for reference in references {
            owner_paths_by_ref
                .entry(reference)
                .or_default()
                .push(owner_path.clone());
        }
    }

    let mut index = BTreeMap::new();
    // The root inventory decides which common templates exist at all; an
    // unlisted row is a stale store record the platform never exports.
    let roots = configuration_root_metadata_file_names_from_texts(metadata_texts);
    for (template, declaration) in templates {
        let owner_matches = owner_paths_by_ref
            .get(&template.uuid)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let orphaned = declaration.common
            && roots
                .as_ref()
                .is_some_and(|ids| !ids.contains(&template.uuid));
        let relative_path = if let [owner_path] = owner_matches {
            owner_path
                .join("Templates")
                .join(sanitize_source_path_segment(&template.name))
                .with_extension("xml")
        } else {
            PathBuf::from("CommonTemplates")
                .join(sanitize_source_path_segment(&template.name))
                .with_extension("xml")
        };
        let body_id = format!("{}.0", template.uuid);
        let template_type = declaration
            .template_type
            .or_else(|| {
                rows_by_file_name
                    .get(body_id.as_str())
                    .and_then(|row| row.binary_bytes().ok())
                    .and_then(|bytes| infer_template_type_from_body(&bytes))
            })
            .unwrap_or("BinaryData");
        index.insert(
            template.uuid,
            TemplateSourceReference {
                relative_path,
                template_type,
                orphaned,
            },
        );
    }

    index
}

#[allow(dead_code)]
pub(super) fn build_subsystem_source_reference_index(
    rows: &[ConfigRow],
) -> BTreeMap<String, SubsystemSourceReference> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_subsystem_source_reference_index_from_texts(&metadata_texts)
}

pub(super) fn build_subsystem_source_reference_index_from_texts(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, SubsystemSourceReference> {
    build_subsystem_refs_for_rows(&SourceRows::new(rows, None))
}

pub(super) fn build_subsystem_refs_for_rows(
    sources: &SourceRows<'_>,
) -> BTreeMap<String, SubsystemSourceReference> {
    let mut subsystems = BTreeMap::<String, (MetadataHeader, String)>::new();

    for row in sources.texts {
        let Some(kind) = row.kind.as_deref() else {
            continue;
        };
        if kind != ibcmd_format_schema::subsystem::KIND || !sources.may_own(row) {
            continue;
        }
        let Some(header) = row.header.as_ref() else {
            continue;
        };
        subsystems.insert(header.uuid.clone(), (header.clone(), row.text.clone()));
    }

    let subsystem_uuids = subsystems.keys().cloned().collect::<BTreeSet<_>>();
    let mut owners_by_child = BTreeMap::<String, Vec<String>>::new();
    for (owner_uuid, (_, owner_text)) in &subsystems {
        for reference in uuid_like_values(owner_text) {
            if reference != *owner_uuid && subsystem_uuids.contains(&reference) {
                owners_by_child
                    .entry(reference)
                    .or_default()
                    .push(owner_uuid.clone());
            }
        }
    }
    let mut parent_by_child = BTreeMap::<String, String>::new();
    for (child_uuid, owners) in owners_by_child {
        if let [owner_uuid] = owners.as_slice() {
            parent_by_child.insert(child_uuid, owner_uuid.clone());
        }
    }

    let mut memo = BTreeMap::<String, PathBuf>::new();
    for uuid in subsystems.keys() {
        let mut visiting = BTreeSet::<String>::new();
        let _ = resolve_subsystem_source_path(
            uuid,
            &subsystems,
            &parent_by_child,
            &mut memo,
            &mut visiting,
        );
    }

    memo.into_iter()
        .map(|(uuid, relative_path)| (uuid, SubsystemSourceReference { relative_path }))
        .collect()
}

pub(super) fn resolve_subsystem_source_path(
    uuid: &str,
    subsystems: &BTreeMap<String, (MetadataHeader, String)>,
    parent_by_child: &BTreeMap<String, String>,
    memo: &mut BTreeMap<String, PathBuf>,
    visiting: &mut BTreeSet<String>,
) -> Option<PathBuf> {
    if let Some(path) = memo.get(uuid) {
        return Some(path.clone());
    }
    if !visiting.insert(uuid.to_string()) {
        return None;
    }
    let (header, _) = subsystems.get(uuid)?;
    let name = sanitize_source_path_segment(&header.name);
    let relative_path = if let Some(parent_uuid) = parent_by_child.get(uuid) {
        resolve_subsystem_source_path(parent_uuid, subsystems, parent_by_child, memo, visiting)
            .map(|parent_path| {
                parent_path
                    .with_extension("")
                    .join("Subsystems")
                    .join(&name)
                    .with_extension("xml")
            })
            .unwrap_or_else(|| {
                PathBuf::from("Subsystems")
                    .join(&name)
                    .with_extension("xml")
            })
    } else {
        PathBuf::from("Subsystems")
            .join(&name)
            .with_extension("xml")
    };
    visiting.remove(uuid);
    memo.insert(uuid.to_string(), relative_path.clone());
    Some(relative_path)
}

pub(super) fn infer_template_type_from_body(bytes: &[u8]) -> Option<&'static str> {
    let inflated = inflate_raw_deflate(bytes).ok()?;
    if inflated.starts_with(b"MOXCEL") {
        return Some("SpreadsheetDocument");
    }
    let Ok(text) = std::str::from_utf8(&inflated) else {
        return Some("BinaryData");
    };
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let xml_text = text
        .starts_with("<?xml")
        .then_some(text)
        .or_else(|| text.find("<?xml").map(|index| &text[index..]));
    if xml_text.is_some_and(|xml| xml.contains("data-composition-system/appearance-template")) {
        Some("DataCompositionAppearanceTemplate")
    } else if xml_text.is_some_and(|xml| xml.contains("data-composition-system/schema")) {
        Some("DataCompositionSchema")
    } else if xml_text.is_some_and(|xml| xml.contains("8.3/xcf/scheme")) {
        Some("GraphicalSchema")
    } else if text.starts_with("<!DOCTYPE")
        || text.starts_with("<html")
        || text.starts_with("<?xml") && text.contains("<html")
    {
        Some("HTMLDocument")
    } else if ibcmd_xml::looks_like_geographical_schema_blob_text(text) {
        Some(ibcmd_schema::external_named::GEOGRAPHICAL_SCHEMA_TEMPLATE_TYPE)
    } else if looks_like_graphical_scheme_blob_text(text) {
        // Real ERP UH bytes: a `GraphicalSchema` Template body is not
        // always pre-serialized XML (the three markers above cover that
        // case) -- the platform also stores it in the same brace-tuple
        // grammar `BusinessProcess.Flowchart`'s `Ext/Flowchart.xml` decodes
        // from (`parse_business_process_flowchart_text_with_types`; see
        // `flowchart_grammar_fields`'s doc comment). Falling through to
        // `TextDocument` here (the previous behavior) wrote every one of
        // these at `Templates/<name>/Ext/Template.txt` -- a path the
        // platform never produces -- while the platform's own
        // `Templates/<name>/Ext/Template.xml` sat unwritten: the entire
        // evidenced `extra` class documented in `output-path-collisions-
        // and-module-text-fallback-20260825.md` section 4. Recognizing the
        // shape here only fixes the *type* (and so the output path); the
        // write-time decode can still fail on an item shape this project's
        // flowchart parser does not yet model (e.g. a `Decoration` with a
        // `Picture`), which is a typed failure, not a second wrong default.
        Some("GraphicalSchema")
    } else {
        Some("TextDocument")
    }
}

pub(super) fn form_help_asset_paths(
    rows: &[ConfigRow],
    rows_by_file_name: &BTreeMap<&str, &ConfigRow>,
    form_refs: &BTreeMap<String, FormSourceReference>,
) -> BTreeMap<String, SourceAsset> {
    let file_names = rows
        .iter()
        .map(|row| row.file_name.as_str())
        .collect::<BTreeSet<_>>();
    let mut paths = BTreeMap::new();
    for (form_uuid, form_ref) in form_refs {
        let row_prefix = format!("{form_uuid}.");
        let mut form_dir = form_ref.relative_path.clone();
        form_dir.set_extension("");
        // The form's rows sort together right after the prefix: a range read
        // instead of a scan of every file name for each form.
        for body_id in file_names
            .range(row_prefix.as_str()..)
            .take_while(|file_name| file_name.starts_with(&row_prefix))
        {
            let module_body_id = format!("{form_uuid}.0");
            if *body_id == module_body_id.as_str() {
                continue;
            }
            if let Some(row) = rows_by_file_name.get(*body_id)
                && let Ok(bytes) = row.binary_bytes()
                && parse_help_blob_pages(&bytes).is_some()
            {
                paths.insert(
                    (*body_id).to_string(),
                    SourceAsset {
                        primary_path: form_dir.join("Ext").join("Help.xml"),
                        kind: SourceAssetKind::Help,
                    },
                );
            }
        }
    }
    paths
}

#[allow(dead_code)]
pub(super) fn parse_configuration_reference_blob(blob: &[u8]) -> Option<String> {
    let inflated = inflate_raw_deflate(blob).ok()?;
    let text = String::from_utf8(inflated).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    parse_configuration_reference_text(text)
}

pub(super) fn parse_configuration_reference_text(text: &str) -> Option<String> {
    parse_configuration_reference_text_with_identity(text).map(|(_, name)| name)
}

pub(super) fn parse_configuration_reference_text_for_row(
    text: &str,
    expected_identity: &str,
) -> Option<String> {
    let (identity, name) = parse_configuration_reference_text_with_identity(text)?;
    identity
        .eq_ignore_ascii_case(expected_identity)
        .then_some(name)
}

fn parse_configuration_reference_text_with_identity(text: &str) -> Option<(String, String)> {
    let envelope = parse_configuration_root_envelope(text)?;
    let header_uuid = parse_configuration_header_uuid(text)?;
    let header = parse_metadata_header_from_text(text, &header_uuid)?;
    Some((envelope.identity, header.name))
}

/// The configuration row `text` is an extension's root: its header, the one
/// under `header_uuid`, records an adoption.
fn extension_root_row(text: &str, header_uuid: &str) -> bool {
    ibcmd_dump_readers::extension::adoption::header_of(text, header_uuid)
        .and_then(ibcmd_dump_readers::extension::adoption::parse)
        .is_some_and(|adoption| adoption.adopted)
}

/// The parts of a configuration extension's root row that the extension export
/// prints itself (`extension::root`): the header, the properties tuple as
/// trimmed member texts, the contained objects and the root's children.
pub(super) struct ExtensionRootParts {
    pub(super) header: MetadataHeader,
    /// The uuid of the md header (the row's own uuid names the element).
    pub(super) header_uuid: String,
    pub(super) fields: Vec<String>,
    pub(super) contained_objects: Vec<ConfigurationContainedObject>,
    pub(super) child_objects: Option<Vec<ConfigurationRootChildObject>>,
}

pub(super) fn extension_root_parts(
    text: &str,
    uuid: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<ExtensionRootParts> {
    let header_uuid = parse_configuration_header_uuid(text)?;
    let mut header = parse_metadata_header_from_text(text, &header_uuid)?;
    header.uuid = uuid.to_string();
    let layout = parse_configuration_root_layout(text, uuid)?;
    let envelope = parse_configuration_root_envelope(text)?;
    let fields = configuration_section_properties(envelope.sections.first()?)?
        .iter()
        .map(|field| field.trim().to_owned())
        .collect();
    let child_objects = resolve_configuration_root_child_objects(&layout, object_refs);
    Some(ExtensionRootParts {
        header,
        header_uuid,
        fields,
        contained_objects: layout.contained_objects,
        child_objects,
    })
}

/// The reference index needs the configuration's own compatibility and the
/// extension mode used when the root carries only that second setting.
pub(super) struct ConfigurationModes {
    pub(super) own: Option<String>,
    own_is_version81: bool,
    extension: Option<String>,
}

pub(super) fn configuration_modes(
    text: &str,
    source_version: InfobaseConfigSourceVersion,
) -> Option<ConfigurationModes> {
    use ibcmd_format_schema::configuration as cfg;

    let header_uuid = parse_configuration_header_uuid(text)?;
    let fields = configuration_root_fields(text)?;
    let platform = ibcmd_platform_spec::platform::for_xml_version(source_version).ok()?;
    let stored = |id| {
        fields
            .get(cfg::property_slot(id)?)
            .map(|field| field.trim())
    };
    let mode = |id| configuration_compatibility_mode_xml_for(stored(id)?, source_version);
    // Native configurations export the reader's own extension mode, even
    // when the two stored settings differ (config_compat). An adopted root
    // instead carries the extension's setting (extension_roots).
    let adopted = extension_root_row(text, &header_uuid);
    let extension = if adopted {
        mode(cfg::F_CONFIG_EXT_COMPAT_MODE)
    } else {
        Some(platform.compatibility_mode())
    };
    // A base configuration's descriptor can use a short code which
    // differs from the service version and from an extension's mode.
    let own = stored(cfg::F_COMPATIBILITY_MODE)
        .filter(|_| !adopted)
        .and_then(|value| cfg::ROOT_COMPATIBILITY_SENTINELS.from_brace(value))
        .and_then(|entry| entry.xml)
        .map(str::to_owned)
        .or_else(|| mode(cfg::F_COMPATIBILITY_MODE));
    Some(ConfigurationModes {
        own,
        own_is_version81: stored(cfg::F_COMPATIBILITY_MODE)
            .and_then(|value| value.parse::<u32>().ok())
            == Some(ibcmd_metadata_model::metadata_model::root::VERSION_8_1_PACKED),
        extension,
    })
}

/// Compatibility and script variant are in the common prefix of all
/// measured revisions. Read the actual tuple from the root envelope without
/// padding its tail or mistaking a nested value for the properties record.
pub(super) fn configuration_root_fields(text: &str) -> Option<Vec<&str>> {
    use ibcmd_format_schema::configuration as cfg;
    use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout;

    let envelope = parse_configuration_root_envelope(text)?;
    let fields = configuration_section_properties(envelope.sections.first()?)?;
    let tag = fields.first()?.trim();
    let known = [cfg::V67, cfg::BASE.revision, cfg::V76, cfg::V79]
        .iter()
        .any(|rev| rev.revision_tag == tag && rev.arity == fields.len())
        || ConfigurationRecordLayout::export_prefix(tag, fields.len()).is_some();
    known.then_some(fields)
}

fn configuration_section_properties(section: &str) -> Option<Vec<&str>> {
    let contained_fields = split_1c_braced_fields(section.trim(), 0)?;
    if contained_fields.len() != 2 {
        return None;
    }
    let payload_fields = split_1c_braced_fields(contained_fields.get(1)?.trim(), 0)?;
    if payload_fields.first()?.trim() != "1" {
        return None;
    }
    split_1c_braced_fields(payload_fields.get(1)?.trim(), 0)
}

fn configuration_root_stored_property_fields<'a>(
    text: &'a str,
    uuid: &str,
) -> Option<Vec<&'a str>> {
    parse_configuration_root_layout(text, uuid)?;
    let envelope = parse_configuration_root_envelope(text)?;
    // Both footer variants reach this 60/61/77-length tuple shape and feed
    // `configuration_properties_evidenced_default_block_policy`'s "matches
    // the evidenced all-default reference outside six proven bytes" claim.
    // WMS5's `МодульWebОбмена_ERP25.cf` (Bare footer) proved that claim can
    // hold for Bare data too, once genuinely new evidence is accounted for:
    // its `InterfaceCompatibilityMode` byte (`'3'`) was a not-yet-seen enum
    // member (now mapped to `Taxi`, matching its native `Configuration.xml`),
    // and once that was fixed, every other verbatim-compared field matched
    // the reference exactly. So the earlier Checksummed-only restriction was
    // evidence the *policy* wasn't ready yet, not evidence the footer
    // variant itself mattered -- `envelope.footer` needs no check here
    // beyond what `parse_configuration_root_layout` already required.
    let first_section = envelope.sections.first()?.trim();
    let fields = configuration_section_properties(first_section)?;
    let mut object_ids = configuration_contained_object_ids(first_section).into_iter();
    let object_id = object_ids.next()?;
    if object_ids.next().is_some() {
        return None;
    }
    if !is_configuration_root_property_header(fields.get(1)?.trim(), &object_id) {
        return None;
    }
    Some(fields)
}

/// Exact V76 interface pair from the validated Configuration owner, never a
/// nested textual `{76,` hit or the normalized 61-field projection.
/// Err commits the recognized V76 family to an addressed publication refusal.
pub(super) fn configuration_v76_interface_mode(
    text: &str,
    uuid: &str,
) -> Result<Option<ibcmd_schema::configuration_root::V76InterfaceCompatibility>, &'static str> {
    let Some(fields) = configuration_root_stored_property_fields(text, uuid) else {
        return Ok(None);
    };
    use ibcmd_format_schema::configuration::{V76, V79};
    let tag = fields.first().map(|field| field.trim());
    let Some(revision) = [V76, V79].into_iter().find(|r| Some(r.revision_tag) == tag) else {
        return Ok(None);
    };
    // A partial SQL/per-field root may have the same tuple tag and header,
    // but its arbitrary section class does not own native Properties. Keep
    // that existing dialect out of this native pair/profile authority.
    let Some(layout) = parse_configuration_root_layout(text, uuid) else {
        return Ok(None);
    };
    if !layout.contained_objects.first().is_some_and(|owner| {
        owner
            .class_id
            .eq_ignore_ascii_case(ibcmd_metadata_model::metadata_model::root::MODULE_GROUP_CLASS_ID)
    }) {
        return Ok(None);
    }
    if fields.len() != revision.arity {
        return Err("invalid_v76_tuple_arity");
    }
    let digit = |field: &str| {
        let bytes = field.trim().as_bytes();
        match bytes {
            [digit @ b'0'..=b'9'] => Some(*digit - b'0'),
            _ => None,
        }
    };
    let first = digit(fields[38]).ok_or("invalid_v76_interface_scalar")?;
    let second = digit(fields[62]).ok_or("invalid_v76_interface_scalar")?;
    ibcmd_schema::configuration_root::V76InterfaceCompatibility::from_stored_codes(first, second)
        .map(Some)
        .ok_or("unknown_v76_interface_pair")
}

#[cfg(test)]
#[test]
fn configuration_root_validates_added_values() {
    use ibcmd_restructure::brace::NIL_UUID;

    let id = "11111111-1111-4111-8111-111111111111";
    let property = "22222222-2222-4222-8222-222222222222";
    let accepts = |revision, tail: &str| {
        let field = format!(r#"{{0,{{{revision},{{1,0,{id}}},"Root",{{0}},"",0,{tail}}}}}"#);
        is_configuration_root_property_header(&field, id)
    };
    assert!(accepts(2, &format!("1,{property},3,{NIL_UUID}")));
    assert!(!accepts(2, &format!("1,{NIL_UUID},3,{NIL_UUID}")));
    assert!(!accepts(2, &format!("1,{property},0,{NIL_UUID}")));
    for (revision, suffix) in [(3, ""), (4, ",0,3")] {
        assert!(accepts(revision, &format!("0,{NIL_UUID},0{suffix}")));
        for triplet in [
            "not-a-guid,3,0".to_owned(),
            format!("{property},1,0"),
            // Even well-formed additions belong to adopted headers only.
            format!(r#"{property},3,{{"Pattern"}}"#),
        ] {
            let tail = format!("0,{NIL_UUID},1,{triplet}{suffix}");
            assert!(!accepts(revision, &tail), "V{revision}: {tail}");
        }
    }
}

fn is_configuration_root_property_header(field: &str, object_id: &str) -> bool {
    use ibcmd_format_schema::md_object::MdHeaderRevision;
    use ibcmd_ir::{MdObjectHeader, ObjectBelonging, PropertyState};
    use ibcmd_restructure::brace::{Brace, NIL_UUID, parse_row_strict};

    let Ok(wrapper) = parse_row_strict(field.as_bytes()) else {
        return false;
    };
    let Some([_, inner]) = wrapper.as_list() else {
        return false;
    };
    // Extension roots have already been normalized to native headers here.
    // The codec checks the wrapper tag and the entire revision-specific tail,
    // including the rule that only adopted objects can carry added values.
    let Ok((revision, header)) = MdObjectHeader::decode_with_revision(&wrapper) else {
        return false;
    };
    if !matches!(
        revision,
        MdHeaderRevision::V2 | MdHeaderRevision::V3 | MdHeaderRevision::V4
    ) || header.belonging != ObjectBelonging::Native
        || !header.uuid.eq_ignore_ascii_case(object_id)
    {
        return false;
    }
    // Native decoding drops legacy property states. Preserve the narrower
    // root check on the original pairs (e.g. V2 command interfaces, state 3).
    let Some(fields) = inner.as_list() else {
        return false;
    };
    let Some(pairs) = fields
        .get(6)
        .and_then(Brace::as_atom)
        .and_then(|count| count.parse::<usize>().ok())
    else {
        return false;
    };
    (0..pairs).all(|index| {
        fields
            .get(7 + 2 * index)
            .and_then(Brace::as_atom)
            .is_some_and(|guid| guid != NIL_UUID)
            && matches!(
                fields
                    .get(8 + 2 * index)
                    .and_then(Brace::as_atom)
                    .and_then(|state| PropertyState::parse(state).ok()),
                Some(PropertyState::Recorded | PropertyState::Extended)
            )
    })
}

/// The evidenced Configuration root envelope shared by every root consumer:
/// `{2,{Identity},N,<section 1>...<section N>,{footer}}` — a flat field list
/// whose declared section count must match the actual slots exactly (see
/// `docs/evidence/configuration-body-8.3.27.md` and the retained CF corpora
/// under `tests/fixtures/native-evidence/8.3.27.2214`). This parser is the
/// single source of truth for the outer root shape; consumers layer their own
/// stricter requirements (section count, footer variant) on top of it instead
/// of re-deriving the slot arithmetic.
struct ConfigurationRootEnvelope<'a> {
    identity: String,
    sections: Vec<&'a str>,
    footer: ConfigurationRootFooter,
}

/// Root discovery visits ordinary descriptors too. Stop at their first field
/// before allocating a vector or scanning their nested metadata.
fn configuration_root_members(text: &str) -> Option<(String, Vec<&str>)> {
    let mut root = Vec::new();
    ibcmd_1c_text::for_each_1c_braced_field(text.trim_start(), 0, |field, _| {
        let field = field.trim();
        if root.is_empty() {
            if field != ROOT_ENVELOPE_TAG {
                return false;
            }
            root.reserve(ROOT_SECTIONS.len() + ROOT_NON_SECTION_FIELDS);
        }
        root.push(field);
        true
    })?;
    let identity = root.get(1)?.strip_prefix('{')?.strip_suffix('}')?;
    Some((parse_non_zero_uuid(identity.trim())?, root))
}

/// The outer configuration UUID, distinct from the inner module-group header.
pub(super) fn configuration_root_envelope_identity(text: &str) -> Option<String> {
    configuration_root_members(text).map(|(identity, _)| identity)
}

fn parse_configuration_root_envelope(text: &str) -> Option<ConfigurationRootEnvelope<'_>> {
    let (identity, root) = configuration_root_members(text)?;
    let section_count = root.get(2)?.parse::<usize>().ok()?;
    if section_count == 0 || section_count.checked_add(ROOT_NON_SECTION_FIELDS)? != root.len() {
        return None;
    }
    let footer = classify_configuration_root_footer(root.last()?.trim())?;
    Some(ConfigurationRootEnvelope {
        identity,
        sections: root[3..3 + section_count].to_vec(),
        footer,
    })
}

pub(super) fn parse_configuration_root_layout(
    text: &str,
    uuid: &str,
) -> Option<ConfigurationRootLayout> {
    let envelope = parse_configuration_root_envelope(text)?;
    // Both evidenced footer variants carry the identical
    // `{ClassId,{1,{payload}}}` section shape the loop below decodes.
    // Confirmed against ERP УХ's `Web_Service.cf` and WMS5's
    // `МодульWebОбмена_ERP25.cf`: both carry a `{{0,"",""}}` (Bare) root
    // footer, and both native reference trees still emit the full
    // `InternalInfo`/`ChildObjects` shape for their Configuration.xml --
    // requiring `Checksummed` here silently dropped ~2/3 of Configuration.xml
    // (no InternalInfo, no ChildObjects, ~15 Properties fields) for every
    // configuration whose root record happens to carry the Bare footer.
    // Any *other* footer shape already fails closed inside
    // `classify_configuration_root_footer`, which built this envelope.
    if envelope.identity != uuid
        || !(ROOT_SECTIONS.len() - 1..=ROOT_SECTIONS.len()).contains(&envelope.sections.len())
        || !matches!(
            envelope.footer,
            ConfigurationRootFooter::Bare | ConfigurationRootFooter::Checksummed
        )
    {
        return None;
    }

    let mut contained_objects = Vec::with_capacity(envelope.sections.len());
    let mut child_families = Vec::new();
    for field in &envelope.sections {
        let contained_fields = split_1c_braced_fields(field.trim(), 0)?;
        if contained_fields.len() != 2 {
            return None;
        }
        let class_id = parse_non_zero_uuid(contained_fields.first()?.trim())?;
        let object_ids = configuration_contained_object_ids(field);
        if object_ids.len() != 1 {
            return None;
        }
        let object_id = object_ids.into_iter().next()?;
        let families = configuration_family_sequence(contained_fields.get(1)?.trim(), &object_id)?;
        contained_objects.push(ConfigurationContainedObject {
            class_id,
            object_id,
        });
        child_families.extend(families);
    }
    // A root saved before a class existed stores fewer sections (MONITOR-
    // TRIAL-2.cf: six, no IntegrationService). 8.3.27.2214 prints the missing
    // one anyway, under an ObjectId it draws afresh on every load (1a3c6800-…,
    // then bcdb59fc-… for the same file) -- no export can match it; this one
    // derives it from the configuration so repeated exports agree.
    let stored = contained_objects.len();
    if stored < ROOT_SECTIONS.len()
        && !contained_objects
            .iter()
            .zip(&ROOT_SECTIONS)
            .all(|(object, section)| object.class_id == section.class_id)
    {
        return None;
    }
    for section in &ROOT_SECTIONS[stored..] {
        let class_id = section.class_id;
        contained_objects.push(ConfigurationContainedObject {
            class_id: class_id.to_owned(),
            object_id: derived_uuid(&format!("{uuid}/{class_id}")),
        });
    }

    Some(ConfigurationRootLayout {
        contained_objects,
        child_families,
    })
}

/// A name-based (SHA-1, version 5 layout) uuid of `seed`.
fn derived_uuid(seed: &str) -> String {
    use sha1::{Digest, Sha1};
    let digest = Sha1::digest(seed.as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(bytes).hyphenated().to_string()
}

/// The two evidenced Configuration root-control tails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfigurationRootFooter {
    /// `{{0,"",""}}` — the db-resident tail recorded for the 8.3.27.1989
    /// cohort (`docs/evidence/configuration-body-8.3.27.md`) and emitted by
    /// the clean-room bootstrap writer (`compiler::root`).
    Bare,
    /// `{{1,"",""},{checksum}}` — a `{1,"",""}` marker followed by a signed
    /// 32-bit body checksum, e.g. `{{1,"",""},{-1648891888}}` (see
    /// `tests/fixtures/native-evidence/8.3.27.2214/dcs-area-style-item-uuid`,
    /// confirmed identically across all 19 retained CF corpora). The checksum
    /// value itself is opaque and is not interpreted or re-derived here.
    Checksummed,
}

fn classify_configuration_root_footer(field: &str) -> Option<ConfigurationRootFooter> {
    let fields = split_1c_braced_fields(field, 0)?;
    let marker = split_1c_braced_fields(fields.first()?.trim(), 0)?;
    // A root signed by its vendor spells the two strings of the bare footer
    // as a public key and a signature (1C:ЗУП 3.1.18, `{{0,"MIIB…","MC0C…"}}`);
    // it is the same bare footer otherwise.
    if marker.len() == 3
        && fields.len() == 1
        && marker.first().map(|value| value.trim()) == Some("0")
        && marker[1..].iter().all(|field| {
            parse_1c_quoted_string(field.trim()).is_some_and(|value| !value.is_empty())
        })
    {
        return Some(ConfigurationRootFooter::Bare);
    }
    let marker_tail_valid = marker.len() == 3
        && marker
            .get(1)
            .and_then(|field| parse_1c_quoted_string(field.trim()))
            .is_some_and(|value| value.is_empty())
        && marker
            .get(2)
            .and_then(|field| parse_1c_quoted_string(field.trim()))
            .is_some_and(|value| value.is_empty());
    if !marker_tail_valid {
        return None;
    }
    match (marker.first()?.trim(), fields.len()) {
        ("0", 1) => Some(ConfigurationRootFooter::Bare),
        ("1", 2) => {
            let checksum = split_1c_braced_fields(fields.get(1)?.trim(), 0)?;
            (checksum.len() == 1
                && checksum
                    .first()
                    .is_some_and(|value| value.trim().parse::<i32>().is_ok()))
            .then_some(ConfigurationRootFooter::Checksummed)
        }
        _ => None,
    }
}

fn configuration_contained_object_ids(text: &str) -> Vec<String> {
    const MARKER: &str = "{1,0,";

    let mut object_ids = Vec::new();
    let mut search_start = 0;
    while let Some(relative_start) = text[search_start..].find(MARKER) {
        let marker_start = search_start + relative_start;
        search_start = marker_start + 1;
        let Some(fields) = split_1c_braced_fields(text, marker_start) else {
            continue;
        };
        if fields.len() != 3
            || fields.first().map(|field| field.trim()) != Some("1")
            || fields.get(1).map(|field| field.trim()) != Some("0")
        {
            continue;
        }
        if let Some(object_id) = fields
            .get(2)
            .and_then(|field| parse_non_zero_uuid(field.trim()))
        {
            object_ids.push(object_id);
        }
    }
    object_ids
}

fn configuration_family_sequence(text: &str, object_id: &str) -> Option<Vec<ConfigurationFamily>> {
    let mut candidates = Vec::new();
    collect_configuration_family_sequences(text, object_id, 0, &mut candidates);
    let minimum_depth = candidates.iter().map(|(depth, _)| *depth).min()?;
    let mut nearest = candidates
        .into_iter()
        .filter(|(depth, _)| *depth == minimum_depth)
        .map(|(_, families)| families);
    let families = nearest.next()?;
    nearest.next().is_none().then_some(families)
}

fn collect_configuration_family_sequences(
    text: &str,
    object_id: &str,
    depth: usize,
    candidates: &mut Vec<(usize, Vec<ConfigurationFamily>)>,
) {
    let Some(fields) = split_1c_braced_fields(text, 0) else {
        return;
    };
    let initial_candidate_count = candidates.len();

    for count_index in 1..fields.len() {
        let Some(family_count) = fields
            .get(count_index)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        if family_count == 0 || fields.len() - count_index - 1 != family_count {
            continue;
        }
        if !fields[..count_index].iter().any(|field| {
            configuration_contained_object_ids(field)
                .iter()
                .any(|candidate| candidate == object_id)
        }) {
            continue;
        }

        let mut families = Vec::with_capacity(family_count);
        let mut valid = true;
        for family in fields.iter().skip(count_index + 1) {
            let Some(children) = parse_configuration_family(family.trim()) else {
                valid = false;
                break;
            };
            families.push(children);
        }
        if valid {
            candidates.push((depth, families));
        }
    }

    if candidates.len() != initial_candidate_count {
        return;
    }

    for field in &fields {
        let field = field.trim();
        if field.starts_with('{') {
            collect_configuration_family_sequences(field, object_id, depth + 1, candidates);
        }
    }
}

fn parse_configuration_family(text: &str) -> Option<ConfigurationFamily> {
    let fields = split_1c_braced_fields(text, 0)?;
    let class_id = parse_non_zero_uuid(fields.first()?.trim())?;
    let child_count = fields.get(1)?.trim().parse::<usize>().ok()?;
    if fields.len() - 2 != child_count {
        return None;
    }
    let children = fields
        .iter()
        .skip(2)
        .map(|field| parse_non_zero_uuid(field.trim()))
        .collect::<Option<_>>()?;
    Some(ConfigurationFamily {
        kind: root_class_kind(&class_id),
        children,
    })
}

fn resolve_configuration_root_child_objects(
    layout: &ConfigurationRootLayout,
    object_refs: &BTreeMap<String, String>,
) -> Option<Vec<ConfigurationRootChildObject>> {
    let mut seen_uuids = BTreeSet::new();
    let mut seen_kinds = BTreeSet::new();
    let mut groups = Vec::new();

    for family in &layout.child_families {
        let family = &family.children;
        if family.is_empty() {
            continue;
        }
        let mut family_kind = None;
        let mut names = Vec::with_capacity(family.len());
        for uuid in family {
            if !seen_uuids.insert(uuid.as_str()) {
                return None;
            }
            let reference = object_refs.get(uuid)?;
            let (kind, name) = reference.split_once('.')?;
            if name.is_empty() || name.contains('.') {
                return None;
            }
            let (order, kind) = configuration_root_child_kind(kind)?;
            if family_kind.is_some_and(|(_, candidate)| candidate != kind) {
                return None;
            }
            family_kind = Some((order, kind));
            names.push(name.to_string());
        }
        let (order, kind) = family_kind?;
        if !seen_kinds.insert(kind) {
            return None;
        }
        groups.push((order, kind, names));
    }

    groups.sort_by_key(|(order, _, _)| *order);
    Some(
        groups
            .into_iter()
            .flat_map(|(_, kind, names)| {
                names
                    .into_iter()
                    .map(move |name| ConfigurationRootChildObject { kind, name })
            })
            .collect(),
    )
}

fn configuration_root_child_kind(kind: &str) -> Option<(usize, &'static str)> {
    ibcmd_schema::configuration_root::child_xml_kind(kind)
}

/// Interpret stored compatibility against the release writing this XML dialect.
pub(super) fn configuration_compatibility_mode_xml_for(
    value: &str,
    source_version: InfobaseConfigSourceVersion,
) -> Option<String> {
    let ceiling = ibcmd_platform_spec::platform::for_xml_version(source_version)
        .ok()?
        .compatibility_packed();
    if let Some(value) = parse_1c_quoted_string(value) {
        return if value.is_empty() { None } else { Some(value) };
    }
    let version = value.parse::<u32>().ok()?;
    if version > ceiling {
        return None;
    }
    let profile = ibcmd_format_schema::ProfileId::from_xml_version(source_version.as_str())?;
    ibcmd_restructure::configuration_service::CompatibilityMode::stored_xml_name(version, profile)
        .ok()
}

/// The first compatibility mode whose forms declare the data-composition
/// schema namespace on their root. 8.3.27.2214 writes `xmlns:dcssch` on
/// `<Form>` from `Version8_3_19` on and leaves it out below: an extension's
/// common form under `ConfigurationExtensionCompatibilityMode` 8.3.11 … 8.3.18
/// without it, 8.3.19 … 8.3.26 with it; a configuration's under
/// `CompatibilityMode` 8.2.16, 8.3.8, 8.3.10 without, 8.3.19 and 8.3.27 with
/// (its `ConfigurationExtensionCompatibilityMode` plays no part).
const FORM_DCS_SCHEMA_NAMESPACE_FROM: (u32, u32, u32) = (8, 3, 19);

/// Whether forms written under `compatibility_mode` declare `xmlns:dcssch` on
/// their root. With nothing read -- an external object, an unknown spelling --
/// the platform writes under its own edition, which declares it.
pub(super) fn forms_declare_dcs_schema_namespace(compatibility_mode: Option<&str>) -> bool {
    let Some(version) = compatibility_mode.and_then(|mode| mode.strip_prefix("Version")) else {
        return true;
    };
    let mut parts = version.split('_').map(str::parse::<u32>);
    let (Some(Ok(major)), Some(Ok(minor))) = (parts.next(), parts.next()) else {
        return true;
    };
    let patch = match parts.next() {
        None => 0,
        Some(Ok(patch)) => patch,
        Some(Err(_)) => return true,
    };
    (major, minor, patch) >= FORM_DCS_SCHEMA_NAMESPACE_FROM
}

// The compatibility-mode rules of the form writer are the `ibcmd-form-body`
// crate's (`FormParseContext` holds a `FormCompatibility`); the readers of
// the mode off the rows follow.
pub(super) use ibcmd_form_body::{
    FormCompatibility, compatibility_mode_spells_any_ref, forms_mark_no_main_table_default_picture,
    forms_write_usual_group_behavior,
};

// Only spreadsheet templates interpret the stored sentinel before the
// platform fallback. Forms and reference indexes keep their existing modes.
pub(super) fn template_compatibility_mode_from_texts(
    rows: &[MetadataTextRow],
    source_version: InfobaseConfigSourceVersion,
) -> Option<String> {
    use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout;

    rows.iter().find_map(|row| {
        let modes = configuration_modes(&row.text, source_version)?;
        if modes.own_is_version81 {
            Some(ConfigurationRecordLayout::LEGACY_CONFIGURATION_MODE.to_owned())
        } else {
            modes.own.or(modes.extension)
        }
    })
}

/// The compatibility mode the configuration (or extension) among `rows` runs
/// in: its `CompatibilityMode`, or the extension compatibility where that is
/// the only one read.
pub(super) fn configuration_compatibility_mode_from_texts(
    rows: &[MetadataTextRow],
    source_version: InfobaseConfigSourceVersion,
) -> Option<String> {
    rows.iter().find_map(|row| {
        let modes = configuration_modes(&row.text, source_version)?;
        modes.own.or(modes.extension)
    })
}

/// The form rules of the rows' configuration or extension. The two rules read
/// different modes of an extension: the explicit `Usual` group behavior does
/// not follow its own compatibility mode (fixture `group_behavior_extension`:
/// 8.3.14 still writes it; a real extension at 8.3.9 agrees), while the
/// `~List.DefaultPicture` mark does (a real extension at 8.3.10 leaves it
/// unmarked, as a configuration below 8.3.19 does).
pub(super) fn form_compatibility_from_texts(
    rows: &[MetadataTextRow],
    source_version: InfobaseConfigSourceVersion,
) -> FormCompatibility {
    let own_mode = rows.iter().find_map(|row| {
        let header_uuid = parse_configuration_header_uuid(&row.text)?;
        if extension_root_row(&row.text, &header_uuid) {
            return None;
        }
        configuration_modes(&row.text, source_version)?.own
    });
    let any_mode = configuration_compatibility_mode_from_texts(rows, source_version);
    FormCompatibility {
        usual_group_behavior: forms_write_usual_group_behavior(own_mode.as_deref()),
        no_main_table_default_picture_marked: forms_mark_no_main_table_default_picture(
            any_mode.as_deref(),
        ),
    }
}

struct ConfigurationChildObject {
    header: MetadataHeader,
}

fn parse_configuration_child_objects(
    text: &str,
    uuid: &str,
    header_uuid: &str,
) -> Vec<ConfigurationChildObject> {
    nested_headers_with_offsets_from_text(text, uuid, |_| true)
        .into_iter()
        .filter_map(|(header, marker_start)| {
            if header.uuid == header_uuid {
                return None;
            }
            configuration_child_object_tag(text, marker_start, &header.uuid)
                .map(|_| ConfigurationChildObject { header })
        })
        .collect()
}

pub(super) fn configuration_child_object_tag(
    text: &str,
    marker_start: usize,
    child_uuid: &str,
) -> Option<&'static str> {
    let mut search_end = marker_start;
    let mut tag = None;
    while let Some(start) = text[..search_end].rfind('{') {
        search_end = start;
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        if marker_start >= end {
            continue;
        }
        let object_text = &text[start..end];
        if object_text.contains("{68,") {
            continue;
        }
        let Some(fields) = split_1c_braced_fields(object_text, 0) else {
            continue;
        };
        let Some(code) = fields
            .first()
            .and_then(|field| field.trim().parse::<u32>().ok())
        else {
            continue;
        };
        if let Some((kind, _)) = metadata_source_for_object_text(code, object_text, child_uuid) {
            if matches!(kind, "CommonForm" | "CommonTemplate") {
                return None;
            }
            tag = Some(kind);
        }
    }
    tag
}

#[allow(dead_code)]
pub(super) fn build_command_interface_reference_index(
    rows: &[ConfigRow],
) -> BTreeMap<String, String> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_command_interface_reference_index_from_texts(&metadata_texts)
}

pub(super) fn build_command_interface_reference_index_from_texts(
    rows: &[MetadataTextRow],
) -> BTreeMap<String, String> {
    build_command_interface_reference_index_from_sources(&SourceRows::new(rows, None))
}

pub(super) fn build_command_interface_reference_index_from_sources(
    sources: &SourceRows<'_>,
) -> BTreeMap<String, String> {
    let rows = sources.texts;
    let per_row = |row: &MetadataTextRow| {
        if sources.may_own(row) {
            command_interface_reference_entries_from_text(row)
        } else {
            Vec::new()
        }
    };
    let row_entries = parallel::install(|| rows.par_iter().map(per_row).collect::<Vec<_>>())
        .unwrap_or_else(|_| rows.iter().map(per_row).collect());
    let mut index = BTreeMap::new();
    for entries in row_entries {
        for (uuid, reference) in entries {
            index.insert(uuid, reference);
        }
    }
    index
}

pub(super) fn command_interface_reference_entries_from_text(
    row: &MetadataTextRow,
) -> Vec<(String, String)> {
    let (Some(kind), Some(header)) = (row.kind.as_deref(), row.header.as_ref()) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    if kind == "CommonCommand" {
        entries.push((
            row.file_name.clone(),
            format!("CommonCommand.{}", header.name),
        ));
    }
    entries.extend(
        nested_command_headers_for_owner_from_text(kind, &row.text, &row.file_name)
            .into_iter()
            .map(|command| {
                (
                    command.uuid,
                    format!("{}.{}.Command.{}", kind, header.name, command.name),
                )
            }),
    );
    entries
}

#[allow(dead_code)]
pub(super) fn parse_metadata_command_reference_blob(
    blob: &[u8],
    uuid: &str,
) -> Option<(String, MetadataHeader, String)> {
    let inflated = inflate_raw_deflate(blob).ok()?;
    let text = String::from_utf8(inflated).ok()?;
    let text = text.trim_start_matches('\u{feff}').to_string();
    let object_code = parse_metadata_object_code(&text)?;
    let kind = if object_code == 12 {
        "CommonModule"
    } else {
        metadata_source_for_text(object_code, &text, uuid)?.0
    };
    let header = parse_metadata_header_from_text(&text, uuid)?;
    Some((kind.to_string(), header, text))
}

#[cfg(test)]
mod mobile_short_table_tests {
    use super::*;
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext,
        brace::{Brace, parse_row, serialize_row},
        compile_descriptor,
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::Compat,
    };

    const ROOT_UUID: &str = "10000000-0000-4000-8000-000000000435";

    fn compiled_root(enabled: &[u32]) -> (Brace, DescriptorContext) {
        let info = [
            "9cd510cd-abfc-11d4-9434-004095e12fc7",
            "9fcd25a0-4822-11d4-9414-008048da11f9",
            "e3687481-0a87-462c-a166-9f34594f9bba",
            "9de14907-ec23-4a07-96f0-85521cb6b53b",
            "51f2d5d8-ea4d-4064-8892-82951750031e",
            "e68182ea-4237-4383-967f-90c1e3370bc7",
            "fb282519-d103-4dd3-bc12-cb271d631dfc",
        ].iter().enumerate().map(|(index, class)| format!(
            "<xr:ContainedObject><xr:ClassId>{class}</xr:ClassId><xr:ObjectId>20000000-0000-4000-8000-{:012}</xr:ObjectId></xr:ContainedObject>", index+1
        )).collect::<String>();
        let flags = ibcmd_schema::configuration_mobile::FUNCTIONALITIES
            .iter()
            .map(|(id, name)| {
                format!(
                    "<app:functionality><app:functionality>{name}</app:functionality><app:use>{}</app:use></app:functionality>",
                    enabled.contains(id)
                )
            })
            .collect::<String>();
        let source = format!(
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" version=\"2.20\"><Configuration uuid=\"{ROOT_UUID}\"><InternalInfo>{info}</InternalInfo><Properties><Name>OwnShortMobile</Name><Synonym/><Comment/><DefaultRunMode>ManagedApplication</DefaultRunMode><ScriptVariant>Russian</ScriptVariant><CompatibilityMode>Version8_3_24</CompatibilityMode><UsedMobileApplicationFunctionalities>{flags}</UsedMobileApplicationFunctionalities></Properties><ChildObjects/></Configuration></MetaDataObject>"
        );
        let root = Path::new(".");
        let path = root.join("Configuration.xml");
        let files = [(
            path.clone(),
            std::sync::Arc::new(source.as_bytes().to_vec()),
        )];
        let context = DescriptorContext::with_files(root, "2.20", &files).unwrap();
        let row = parse_row(
            &compile_descriptor("Configuration", &path, source.as_bytes(), &context).unwrap(),
        )
        .unwrap();
        (row, context)
    }

    fn table(row: &mut Brace) -> &mut Vec<Brace> {
        row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap()[53]
            .as_list_mut()
            .unwrap()
    }

    fn export_root(row: &Brace, context: &DescriptorContext, dialect: &str) -> Result<String> {
        export_descriptor(
            "Configuration",
            &serialize_row(row),
            &ExportContext {
                names: NameIndex::from_config_index(&context.index),
                version: dialect.to_owned(),
                compat: Compat(8, 3, 24),
            },
        )
    }

    #[test]
    fn compiled_short_mobile_root_keeps_tail_flag_and_full_roster_both_xml_editions() {
        let all = ibcmd_schema::configuration_mobile::FUNCTIONALITIES
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        for enabled in [vec![], vec![1, 18, 35, 41], all] {
            let (mut row, context) = compiled_root(&enabled);
            let tuple = row.at(&[3, 1, 1]).unwrap().as_list().unwrap();
            assert_eq!(tuple[0].as_atom(), Some("67"));
            assert_eq!(tuple.len(), 60);
            let own = table(&mut row);
            assert_eq!(own[0].as_atom(), Some("2"));
            assert_eq!(own[1].as_atom(), Some("37"));
            assert_eq!(own.len(), 40);
            assert_eq!(
                own[39].as_atom(),
                Some(if enabled.contains(&41) { "1" } else { "0" })
            );
            let expected: Vec<u32> = enabled.clone();
            for dialect in ["2.20", "2.21"] {
                let xml = export_root(&row, &context, dialect).unwrap();
                let document = ibcmd_xml::XmlReader::from_slice(xml.as_bytes()).unwrap();
                assert_eq!(
                    ibcmd_xml::metadata::parse_configuration_mobile_functionalities(&document)
                        .unwrap(),
                    Some(expected.clone())
                );
                assert_eq!(xml.matches("<app:functionality>").count(), 76);
            }
        }
    }

    #[test]
    fn compiled_short_mobile_root_rejects_malformed_counts_ids_flags_and_messages() {
        let (original, context) = compiled_root(&[41]);
        for case in 0..10 {
            let mut row = original.clone();
            let own = table(&mut row);
            match case {
                0 => own[0] = Brace::num(9),
                1 => own[1] = Brace::num(36),
                2 => own[1] = Brace::num(38),
                3 => own[39] = Brace::num(2),
                4 => own[2].as_list_mut().unwrap()[1] = Brace::num(2),
                5 => own.swap(2, 3),
                6 => own[3] = own[2].clone(),
                7 => own[2].as_list_mut().unwrap()[0] = Brace::num(999),
                8 => {
                    own.remove(3);
                }
                9 => {
                    own.push(Brace::List(vec![
                        Brace::num(22),
                        Brace::List(vec![Brace::num(0)]),
                    ]));
                }
                _ => unreachable!(),
            }
            for dialect in ["2.20", "2.21"] {
                assert!(
                    export_root(&row, &context, dialect).is_err(),
                    "{dialect}: malformed case{case}"
                );
            }
        }
    }
}

#[cfg(test)]
mod command_collection_lookup_tests {
    use super::*;

    #[test]
    fn owner_specific_lookup_matches_the_broad_lookup_for_every_family() {
        let kinds = [
            "DataProcessor",
            "Catalog",
            "Document",
            "InformationRegister",
            "Report",
            "DocumentJournal",
            "ExchangePlan",
            "BusinessProcess",
            "Task",
            "ChartOfAccounts",
            "FilterCriterion",
            "ChartOfCharacteristicTypes",
            "AccountingRegister",
            "AccumulationRegister",
        ];

        for (index, (kind, marker)) in kinds
            .into_iter()
            .zip(COMMAND_COLLECTION_LIST_MARKERS)
            .enumerate()
        {
            let text = format!("prefix{marker}1,child}}suffix");
            let offset = text.find("child").unwrap();
            assert!(is_offset_inside_command_collection(&text, offset));
            assert!(is_offset_inside_owner_command_collection(
                kind, &text, offset
            ));
            assert!(!is_offset_inside_owner_command_collection(
                kinds[(index + 1) % kinds.len()],
                &text,
                offset,
            ));
            assert!(is_offset_inside_owner_command_collection(
                "UnknownOwnerFamily",
                &text,
                offset,
            ));
        }
    }
}

#[cfg(test)]
mod template_reference_tests {
    use super::*;

    #[test]
    fn template_names_include_all_external_source_owners() {
        let reference = |path: &str| {
            template_source_reference_name(&TemplateSourceReference {
                relative_path: PathBuf::from(path),
                template_type: "TextDocument",
                orphaned: false,
            })
        };
        for (path, expected) in [
            ("CommonTemplates/T.xml", "CommonTemplate.T"),
            ("Reports/R/Templates/T.xml", "Report.R.Template.T"),
            (
                "ExternalDataSources/S/Tables/B/Templates/T.xml",
                "ExternalDataSource.S.Table.B.Template.T",
            ),
            (
                "ExternalDataSources/S/Cubes/C/Templates/T.xml",
                "ExternalDataSource.S.Cube.C.Template.T",
            ),
            (
                "ExternalDataSources/S/Cubes/C/DimensionTables/D/Templates/T.xml",
                "ExternalDataSource.S.Cube.C.DimensionTable.D.Template.T",
            ),
        ] {
            assert_eq!(reference(path).as_deref(), Some(expected));
        }
        assert_eq!(
            reference("ExternalDataSources/S/Cubes/Templates/T.xml"),
            None
        );
        assert_eq!(
            reference("ExternalDataSources/S/Tables/B/DimensionTables/D/Templates/T.xml"),
            None
        );
        assert_eq!(reference("Reports/R/Forms/F/Templates/T.xml"), None);
    }
}
