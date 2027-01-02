//! The root's side of the form body reader (`ibcmd_form_body::form_body`): the entry
//! points that decode a stored form through the root's managed-form codec
//! (`compiler::bodies::form`) or build a `FormParseContext` with the state of
//! the extension export running now ([`active_form_extension_export`]), and
//! the test that reads the root's metadata rows. `mssql_dump` reaches them by
//! their old names.

use super::*;

/// The extension export running now, as a form reads it; `None` in an
/// ordinary export. The extended configuration's compatibility mode is read
/// once, right after the export activates its context
/// (`extension::export_extension_records_to_source`), so this is a cached read.
pub(super) fn active_form_extension_export() -> Option<FormExtensionExport> {
    super::extension::active().map(|extension| FormExtensionExport {
        extended_compatibility_mode: extension.extended_compatibility_mode().map(str::to_owned),
    })
}

/// Read a compatible legacy fragment or a proven modern body. This helper
/// does not admit a stored physical profile for source publication.
#[allow(dead_code)]
#[doc(hidden)]
pub fn extract_form_body_xml(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    extract_form_body_xml_with_profile(bytes, object_refs, false)
}

/// Validate declared modern profiles before extracting source XML. An unknown
/// revision-59 trailer cannot use the legacy fragment reader at this boundary.
#[doc(hidden)]
pub fn extract_form_body_xml_strict(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    extract_form_body_xml_with_profile(bytes, object_refs, true)
}

#[doc(hidden)]
pub enum ImportFormReadback {
    Xml(Vec<u8>),
    MissingName(String),
}

/// Read a stored compatibility edit without a configuration export. A
/// modern request needs the appended 8.5 properties as well as the layout.
#[doc(hidden)]
pub fn extract_import_form_xml(
    bytes: &[u8],
    xml_2_21: bool,
    adopted: bool,
) -> Result<ImportFormReadback> {
    use ibcmd_form_body::form_body::{
        DetailedFormBodyExtraction, FormSchemaWriteError, extract_form_body_xml_for_dialect,
    };
    use ibcmd_form_body::layout_8_5_1::{down_convert_form_body_8_5_1, is_form_body_8_5_1};

    let refs = BTreeMap::new();
    let version = if xml_2_21 {
        InfobaseConfigSourceVersion::V2_21
    } else {
        InfobaseConfigSourceVersion::V2_20
    };
    let body = ibcmd_compiler::compiler::bodies::form::decode_compatible_managed_form(bytes)?;
    let converted = is_form_body_8_5_1(body.parsed())
        .then(|| down_convert_form_body_8_5_1(body.parsed()))
        .transpose()?;
    let layout = converted
        .as_ref()
        .map_or(body.parsed(), |(layout, _)| layout);
    let collisions = BTreeSet::new();
    let types = DcsTypeIndex::new();
    let fields = Arc::new(BTreeMap::new());
    let registers = BTreeMap::new();
    let dimensions = Arc::new(InformationRegisterMasterDimensionIndex::new());
    let adapter = MssqlLegacyAdapter::from_legacy_selector(version);
    let target = ProfileId::parse(&format!("xml-{}", version.as_str()))
        .expect("source version has an XML profile");
    let context = FormParseContext::new(
        &refs,
        &collisions,
        &types,
        &refs,
        &fields,
        &registers,
        &dimensions,
        None,
        active_form_extension_export(),
    )
    .with_dcs_profiles(adapter.provider_id().clone(), target)
    .diagnose_missing_names();
    let (adoption_body, export_8_5) =
        super::form_extension::form_export_layout(version, body.parsed(), layout);
    let adoption = super::form_extension::form_adoption(
        adoption_body,
        &context,
        version,
        &refs,
        adopted,
        None,
    )?;
    let result =
        extract_form_body_xml_for_dialect(layout, &context, adoption.as_ref(), None, |xml| {
            match &converted {
                _ if !export_8_5 => Ok(xml),
                Some((_, facts)) => super::form::apply_form_facts_8_5_1_for_export(
                    xml,
                    facts,
                    &refs,
                    adoption.as_ref(),
                    version,
                    None,
                )
                .map(|(xml, _)| xml),
                None => super::form::upgrade_legacy_form(&xml, version),
            }
        })?;
    match result {
        Some(DetailedFormBodyExtraction::Emitted { xml, .. }) => {
            Ok(ImportFormReadback::Xml(if xml_2_21 {
                super::source_assets::source_xml_file_bytes(xml, version)
            } else {
                xml.into_bytes()
            }))
        }
        Some(DetailedFormBodyExtraction::Rejected {
            error: FormSchemaWriteError::MissingListReference { reference },
            ..
        }) => Ok(ImportFormReadback::MissingName(reference)),
        Some(DetailedFormBodyExtraction::Rejected { error, .. }) => {
            anyhow::bail!("cannot export stored Form.xml: {error:?}")
        }
        _ => anyhow::bail!("cannot export stored Form.xml"),
    }
}

fn extract_form_body_xml_with_profile(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    strict: bool,
) -> Option<String> {
    let body =
        ibcmd_compiler::compiler::bodies::form::decode_compatible_managed_form(bytes).ok()?;
    let modern = if strict {
        super::form::layout_8_5_1::is_form_body_8_5_1(body.parsed())
    } else {
        super::form::layout_8_5_1::has_valid_form_body_8_5_1_trailer(body.parsed())
    };
    if modern {
        let (converted, _) =
            super::form::layout_8_5_1::down_convert_form_body_8_5_1(body.parsed()).ok()?;
        return extract_form_body_xml_from_body(&converted, object_refs, object_refs);
    }
    extract_form_body_xml_from_body(body.parsed(), object_refs, object_refs)
}

pub(super) fn extract_form_body_xml_from_body(
    body: &ParsedFormBodyBlob,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    extract_form_body_xml_from_body_timed(
        body,
        &FormParseContext::new(
            type_index,
            &BTreeSet::new(),
            &DcsTypeIndex::new(),
            object_refs,
            &Arc::new(BTreeMap::new()),
            &BTreeMap::new(),
            &Arc::new(InformationRegisterMasterDimensionIndex::new()),
            None,
            active_form_extension_export(),
        ),
        None,
    )
}

#[allow(clippy::too_many_arguments)]
#[doc(hidden)]
pub fn trace_form_body_with_context(
    body: &ParsedFormBodyBlob,
    type_index: &BTreeMap<String, String>,
    dcs_type_index: &DcsTypeIndex,
    object_refs: &BTreeMap<String, String>,
    field_type_refs: &Arc<BTreeMap<String, String>>,
    information_register_field_refs: &InformationRegisterFieldReferenceIndex,
    information_register_master_dimensions: &Arc<InformationRegisterMasterDimensionIndex>,
    form_owner_reference: Option<&str>,
    header_revision: Option<ibcmd_format_schema::md_object::MdHeaderRevision>,
    trace_sink: &dyn FormItemTraceSink,
) -> Option<()> {
    let type_index_collisions = BTreeSet::new();
    let context = FormParseContext::new(
        type_index,
        &type_index_collisions,
        dcs_type_index,
        object_refs,
        field_type_refs,
        information_register_field_refs,
        information_register_master_dimensions,
        form_owner_reference,
        active_form_extension_export(),
    )
    .with_stored_header_revision(header_revision)
    .with_trace_sink(trace_sink);
    extract_form_body_xml_from_body_timed(body, &context, None).map(|_| ())
}

#[doc(hidden)]
pub fn unpack_form_body_module_text(blob: &[u8]) -> Option<Vec<u8>> {
    let body = ibcmd_compiler::compiler::bodies::form::decode_compatible_managed_form(blob).ok()?;
    form_body_module_text_bytes(body.parsed())
}

/// The Form.xml this exporter writes for a whole form body, read against the
/// offline context of a saved dump -- the form writer's whole-form harness
/// renders a compiled body and the stored one through it and compares.
#[cfg(feature = "test-fixtures")]
pub(crate) fn render_form_body_xml_offline(
    body: &ParsedFormBodyBlob,
    context: &super::offline_context::OfflineFormContext,
    form_uuid: &str,
) -> Option<String> {
    let collisions = BTreeSet::new();
    let owner = context
        .form_owner_references
        .get(form_uuid)
        .map(String::as_str);
    let parse_context = FormParseContext::new(
        &context.type_index,
        &collisions,
        &context.dcs_type_index,
        &context.object_refs,
        &context.field_type_refs,
        &context.information_register_field_refs,
        &context.information_register_master_dimensions,
        owner,
        active_form_extension_export(),
    )
    .with_stored_header_revision(context.form_header_revisions.get(form_uuid).copied());
    extract_form_body_xml_from_body_timed(body, &parse_context, None)
}

#[cfg(test)]
mod reference_alias_tests {
    use super::*;

    #[test]
    fn renamed_reference_removes_auto_fields_in_both_script_variants() {
        for (script_code, reference, description) in
            [("0", "Ref", "Description"), ("1", "Ссылка", "Наименование")]
        {
            let root =
                super::super::tests::configuration_properties_row(68, 61, &[(3, script_code)]);
            let declarations = refs::build_metadata_field_declaration_index_from_texts(
                &[root],
                &BTreeMap::new(),
                &BTreeMap::new(),
                None,
            );
            assert_eq!(declarations.english_script(), script_code == "0");
            let query = format!("SELECT P.{reference} AS SelectedRef FROM Catalog.Products AS P");
            let selected = parse_form_dynamic_list_query_selection(&query).unwrap();
            let fields = form_dynamic_list_main_table_auto_fields(
                "Catalog.Products",
                &selected,
                &BTreeMap::new(),
                Some(&declarations),
                None,
            )
            .unwrap();
            assert!(fields.is_empty());

            let query = format!("SELECT P.{reference} AS {reference} FROM Catalog.Products AS P");
            let selected = parse_form_dynamic_list_query_selection(&query).unwrap();
            let fields = form_dynamic_list_main_table_auto_fields(
                "Catalog.Products",
                &selected,
                &BTreeMap::new(),
                Some(&declarations),
                None,
            )
            .unwrap();
            assert!(fields.contains(reference));
            assert!(fields.contains(description));
        }
    }
}
