pub(crate) use super::additional_indexes::AdditionalIndexesOwner;
mod help_html;
use super::eds_export::SourceRows;
use super::moxel_entry::AbsoluteFontScale;
use super::{
    BTreeMap, BTreeSet, BusinessProcessFlowchart, ConfigRow, ConstantValueType, DeclaredFormType,
    DetailedFormBodyExtraction, DumpRowContext, FamilyId, FormParseContext,
    FormSourceAssetDiagnostic, FormSourceReference, InfobaseConfigSourceVersion, Instant,
    MetadataCommandReference, MetadataSourceFailureClass, MetadataTextRow,
    MoxelChartSeriesAutomaticName, MssqlDumpTimingReport, MssqlLegacyAdapter, OutputWriter,
    ParsedFormBodyBlob, Path, PathBuf, ProfileId, Result, SubsystemSourceReference,
    TemplateSourceReference, anyhow, bail, build_metadata_text_rows,
    build_role_rights_object_reference_index, decode_base64_mime, dedup_form_item_assets,
    elapsed_ms, escape_xml_element_text, escape_xml_text, ext_picture_file_name,
    extract_base64_payload, extract_form_body_xml_for_dialect, extract_form_item_assets,
    extract_form_item_assets_from_text, extract_style_body_with_model, form_help_asset_paths,
    form_owner_reference_name, format_business_process_flowchart_xml,
    format_client_application_interface_xml, format_command_interface_xml,
    format_exchange_plan_content_xml_with_extension, format_home_page_work_area_xml,
    format_role_rights_xml_for_version, fs, inflate_raw_deflate, is_configuration_module_group,
    is_uuid_text, looks_like_graphical_scheme_blob_text, metadata_owner_value_reference_key,
    metadata_owner_value_reference_key_parts, metadata_text_row_from_blob, metadata_type_xml_name,
    module_owner_route, number_allowed_sign_xml, parallel, parse_1c_bool_flag,
    parse_1c_quoted_string, parse_1c_quoted_string_with_len, parse_business_process_flowchart_blob,
    parse_business_process_flowchart_text_with_types, parse_client_application_interface_blob,
    parse_command_interface_blob, parse_command_interface_blob_with_subsystem_refs,
    parse_exchange_plan_content_blob, parse_exchange_plan_content_extension, parse_form_body_blob,
    parse_home_page_work_area_blob, parse_metadata_type_pattern, parse_non_zero_uuid,
    parse_role_rights_blob, parse_uuid_field, sanitize_source_path_segment, scan_1c_braced_value,
    skip_ascii_ws_at, split_1c_braced_fields, standard_picture_name, unpack_module_blob_text,
    xml_bool,
};
#[cfg(test)]
use super::{MxlDiagnostic, MxlDiagnosticStage};
use anyhow::Context;
use ibcmd_compiler_families::compiler::families::assets::{
    ConfigRowId, SourceAssetRelationError, SourceAssetRole, SourceAssetRoute,
};
use ibcmd_metadata_model::metadata_model::export::NameIndex;
use rayon::prelude::{IntoParallelRefIterator, ParallelIterator};

#[derive(Debug, Clone)]
pub(super) struct BodyOwnerSourceReference {
    pub(super) kind: String,
    pub(super) canonical_name: String,
    pub(super) object_path: PathBuf,
}

#[allow(dead_code)]
pub(super) fn build_body_owner_source_index(
    rows: &[ConfigRow],
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> BTreeMap<String, BodyOwnerSourceReference> {
    let metadata_texts = build_metadata_text_rows(rows);
    build_body_owner_source_index_from_texts(&metadata_texts, subsystem_refs)
}

pub(super) fn build_body_owner_source_index_from_texts(
    rows: &[MetadataTextRow],
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> BTreeMap<String, BodyOwnerSourceReference> {
    build_body_owner_source_index_for_rows(&SourceRows::new(rows, None), subsystem_refs)
}

pub(super) fn build_body_owner_source_index_for_rows(
    sources: &SourceRows<'_>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> BTreeMap<String, BodyOwnerSourceReference> {
    let rows = sources.texts;
    let mut index = BTreeMap::new();
    // An EDS child's source tree hangs off `ExternalDataSources/<root>/...`,
    // which its own folder does not name.
    let eds_dirs = sources.owner_dirs();
    // A common template the configuration root does not name is a stale store
    // record; neither its descriptor nor its own body and help are exported.
    let roots = super::configuration_root_metadata_file_names_from_texts(rows);
    for row in rows {
        let (Some(kind), Some(folder), Some(header)) =
            (row.kind.as_deref(), row.folder, row.header.as_ref())
        else {
            continue;
        };
        if ibcmd_schema::metadata_kind::is_common_template_kind(kind)
            && roots
                .as_ref()
                .is_some_and(|ids| !ids.contains(&row.file_name))
        {
            continue;
        }
        let object_path = if kind == "Subsystem" {
            subsystem_refs
                .get(&row.file_name)
                .map(|subsystem_ref| subsystem_ref.relative_path.with_extension(""))
                .unwrap_or_else(|| {
                    PathBuf::from(folder).join(sanitize_source_path_segment(&header.name))
                })
        } else if let Some(dir) = eds_dirs.get(&header.uuid) {
            dir.clone()
        } else {
            PathBuf::from(folder).join(sanitize_source_path_segment(&header.name))
        };
        index.insert(
            row.file_name.clone(),
            BodyOwnerSourceReference {
                kind: kind.to_string(),
                canonical_name: header.name.clone(),
                object_path,
            },
        );
    }
    index
}

pub(super) fn configuration_module_groups(
    file_names: &BTreeSet<String>,
    metadata: &[MetadataTextRow],
) -> BTreeSet<String> {
    // Even a sparse root (including an extension with a single module)
    // states its header. Only selections without a root need suffix evidence.
    if let Some(root) = metadata
        .iter()
        .find(|row| super::is_configuration_metadata_row(row))
    {
        return super::parse_configuration_header_uuid(&root.text)
            .into_iter()
            .collect();
    }
    let mut suffixes_by_id = BTreeMap::<&str, BTreeSet<&str>>::new();
    for file_name in file_names {
        let Ok(row_id) = ConfigRowId::parse(file_name) else {
            continue;
        };
        suffixes_by_id
            .entry(row_id.owner())
            .or_default()
            .insert(row_id.suffix_component());
    }
    suffixes_by_id
        .into_iter()
        .filter(|(metadata_id, suffixes)| {
            !file_names.contains(*metadata_id)
                && is_configuration_module_group(metadata_id, suffixes)
        })
        .map(|(metadata_id, _)| metadata_id.to_string())
        .collect()
}

fn configuration_standalone_route() -> &'static SourceAssetRoute {
    ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .route("Configuration", SourceAssetRole::StandaloneContent)
        .expect("configuration standalone route is registered")
}

pub(super) fn file_names_have_standalone_content_asset<'a>(
    file_names: impl IntoIterator<Item = &'a str>,
) -> bool {
    !standalone_content_asset_file_names(file_names).is_empty()
}

pub(super) fn standalone_content_asset_file_names<'a>(
    file_names: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<String> {
    // This prefetch runs before reading the configuration. A sparse root
    // may have only standalone content. The header decides ownership later.
    let suffix = configuration_standalone_route().suffix();
    file_names
        .into_iter()
        .filter(|name| name.ends_with(suffix) && ConfigRowId::parse(name).is_ok())
        .map(str::to_owned)
        .collect()
}

pub(super) fn standalone_content_reference_uuids_from_config_rows(
    rows: &[ConfigRow],
) -> BTreeSet<String> {
    let mut refs = BTreeSet::new();
    let suffix = configuration_standalone_route().suffix();
    for row in rows {
        if !row.file_name.ends_with(suffix) {
            continue;
        }
        let Ok(bytes) = row.binary_bytes() else {
            continue;
        };
        refs.extend(standalone_content_reference_uuids_from_blob(&bytes));
    }
    refs
}

pub(super) fn standalone_content_reference_uuids_from_blob(bytes: &[u8]) -> BTreeSet<String> {
    let mut refs = BTreeSet::new();
    let Ok(inflated) = inflate_raw_deflate(bytes) else {
        return refs;
    };
    let Ok(text) = String::from_utf8(inflated) else {
        return refs;
    };
    let Some(fields) = split_1c_braced_fields(text.trim_start_matches('\u{feff}'), 0) else {
        return refs;
    };
    if fields.first().map(|field| field.trim()) != Some("2") {
        return refs;
    }
    let Some(count) = fields
        .get(1)
        .and_then(|field| field.trim().parse::<usize>().ok())
    else {
        return refs;
    };
    if fields.len() < 2 + count {
        return refs;
    }
    refs.extend(
        fields
            .iter()
            .skip(2)
            .take(count)
            .filter_map(|field| parse_non_zero_uuid(field.trim())),
    );

    let mut index = 2 + count;
    let Some(child_count) = fields
        .get(index)
        .and_then(|field| field.trim().parse::<usize>().ok())
    else {
        return refs;
    };
    index += 1;
    if fields.len() < index + child_count {
        return refs;
    }
    refs.extend(
        fields
            .iter()
            .skip(index)
            .take(child_count)
            .filter_map(|field| parse_non_zero_uuid(field.trim())),
    );
    refs.extend(
        fields
            .iter()
            .skip(index + child_count)
            .filter_map(|field| parse_non_zero_uuid(field.trim())),
    );
    refs
}

pub(super) fn dynamic_source_asset(
    context: &DumpRowContext<'_>,
    file_name: &str,
    bytes: &[u8],
) -> Option<SourceAsset> {
    let row_id = ConfigRowId::parse(file_name).ok()?;
    let owner_uuid = row_id.owner();
    let suffix = row_id.suffix_component();

    if let Some(form_ref) = context.form_refs.get(owner_uuid)
        && suffix != "0"
        && parse_help_blob_pages(bytes).is_some()
    {
        let mut form_dir = form_ref.relative_path.clone();
        form_dir.set_extension("");
        return Some(SourceAsset {
            primary_path: form_dir.join(
                ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                    .help_relative_path(),
            ),
            kind: SourceAssetKind::Help,
        });
    }

    // An empty interface (`{7,0,0,0,0,0,0}`) is named in ConfigDumpInfo.xml
    // but never written (fixture `empty_root_interface`, 8.3.27.2214).
    if context.is_configuration_group(owner_uuid)
        && let Some(route) =
            ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                .route_by_suffix("Configuration", suffix)
        && matches!(
            route.role(),
            SourceAssetRole::MainSectionCommandInterface | SourceAssetRole::CommandInterface
        )
        && parse_command_interface_blob(bytes, context.command_refs, context.metadata_refs)
            .is_some()
    {
        return Some(SourceAsset {
            primary_path: PathBuf::from(route.relative_path()),
            kind: SourceAssetKind::CommandInterface,
        });
    }

    let owner = context.body_owners.get(owner_uuid)?;
    if let Some(asset) = dynamic_owner_bound_source_asset(
        &row_id,
        owner,
        context.object_refs.get(owner_uuid).map(String::as_str),
        bytes,
        context.role_rights_object_refs,
        context.field_refs,
    ) {
        return Some(asset);
    }
    if let Some(route) = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .route_by_suffix(&owner.kind, suffix)
        .filter(|route| {
            route.role() == ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::CommandInterface
        })
        && matches!(suffix, "0" | "1")
        && parse_command_interface_blob(bytes, context.command_refs, context.metadata_refs)
            .is_some()
    {
        return Some(SourceAsset {
            primary_path: owner.object_path.join(route.relative_path()),
            kind: SourceAssetKind::CommandInterface,
        });
    }
    if parse_help_blob_pages(bytes).is_some() {
        let preferred_help_body_id = preferred_help_body_id(&owner.kind, owner_uuid);
        if context.file_names.contains(preferred_help_body_id.as_str())
            && file_name != preferred_help_body_id
        {
            return None;
        }
        return Some(SourceAsset {
            primary_path: owner.object_path.join(
                ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                    .help_relative_path(),
            ),
            kind: SourceAssetKind::Help,
        });
    }
    if let Some(model) = predefined_data_source_model(&owner.kind)
        && predefined_data_suffix(&owner.kind) == Some(suffix)
        && parse_predefined_data_blob_with_model(bytes, context.type_index, model).is_some()
    {
        let route = predefined_data_route(&owner.kind)?;
        return Some(SourceAsset {
            primary_path: owner.object_path.join(route.relative_path()),
            kind: SourceAssetKind::PredefinedData {
                model,
                owner_uuid: owner_uuid.to_string(),
            },
        });
    }
    if let Some(module_route) = module_owner_route(&owner.kind, suffix)
        && unpack_module_blob_text(bytes).is_err()
        && is_binary_module_container(bytes)
    {
        return Some(SourceAsset {
            primary_path: owner
                .object_path
                .join(Path::new(module_route.relative_path()).with_extension("bin")),
            kind: SourceAssetKind::InflatedBinary,
        });
    }
    None
}

// Stable storage report codes for rows retained only in ConfigDumpInfo.
pub(super) const EMPTY_HELP: &str = "EmptyHelp";
pub(super) const EMPTY_AGGREGATES: &str = "EmptyAggregates";
pub(super) const EMPTY_COMMAND_INTERFACE: &str = "EmptyCommandInterface";
pub(super) const EMPTY_PREDEFINED_DATA: &str = "EmptyPredefinedData";

// Keep the generic help probe page-based. An empty HTML template has the
// same bytes, so only a known Help route can prove the omission.
fn empty_help_body(bytes: &[u8]) -> bool {
    use ibcmd_metadata_model::metadata_model::bodies_rows::EMPTY_HELP_ROW as STUB;
    ibcmd_restructure::configuration_service::inflate_complete_row_bounded(bytes, STUB.len())
        .is_ok_and(|plain| plain == STUB)
}

pub(super) fn empty_body_kind(
    context: &DumpRowContext<'_>,
    id: &str,
    bytes: &[u8],
) -> Option<&'static str> {
    let row = ConfigRowId::parse(id).ok()?;
    let kind = context.owner_kind(row.owner())?;
    let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .route_by_suffix(kind, row.suffix_component())?;
    match route.role() {
        SourceAssetRole::Help if empty_help_body(bytes) => Some(EMPTY_HELP),
        SourceAssetRole::Aggregates => parse_accumulation_register_aggregates_blob(bytes)?
            .is_empty()
            .then_some(EMPTY_AGGREGATES),
        _ => None,
    }
}

pub(super) fn dynamic_owner_bound_source_asset(
    row_id: &ConfigRowId<'_>,
    owner: &BodyOwnerSourceReference,
    owner_reference: Option<&str>,
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
) -> Option<SourceAsset> {
    let owner_family = FamilyId::parse(&owner.kind).ok()?;
    let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .owner_bound_relation(&owner_family, row_id.suffix())
        .ok()?;
    owner_bound_source_asset(
        route,
        &owner.object_path,
        &owner.canonical_name,
        owner_reference,
        bytes,
        object_refs,
        field_refs,
    )
    .ok()
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum OwnerBoundSourceAssetFailure {
    Decoder,
    /// Decoded cleanly to zero items -- not a decoder failure, but still not
    /// an asset: the platform does not write `Ext/Aggregates.xml` for a
    /// register whose aggregates row decodes to an empty set (ERP UH
    /// `AccumulationRegisters/ОперацииБюджетов`, confirmed against its
    /// native tree). Kept distinct from `Decoder` so the miss reason stays
    /// honest about what actually happened.
    Empty,
    Relation(SourceAssetRelationError),
}

const ROLE_RIGHTS_DECODER_MISS: &str = "role_rights_decoder_failed";
const ACCUMULATION_REGISTER_AGGREGATES_DECODER_MISS: &str =
    "accumulation_register_aggregates_decoder_failed";
pub(super) const ACCUMULATION_REGISTER_AGGREGATES_EMPTY: &str =
    "accumulation_register_aggregates_empty";

pub(super) fn owner_bound_source_asset(
    route: &SourceAssetRoute,
    object_path: &Path,
    header_name: &str,
    owner_reference: Option<&str>,
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
) -> std::result::Result<SourceAsset, OwnerBoundSourceAssetFailure> {
    let registry = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry;
    match route.role() {
        SourceAssetRole::Rights => {
            parse_role_rights_blob(bytes, object_refs, field_refs)
                .ok_or(OwnerBoundSourceAssetFailure::Decoder)?;
            registry
                .canonical_owner_name(route, header_name, owner_reference)
                .map_err(OwnerBoundSourceAssetFailure::Relation)?;
            Ok(SourceAsset {
                primary_path: object_path.join(route.relative_path()),
                kind: SourceAssetKind::RoleRights,
            })
        }
        SourceAssetRole::Aggregates => {
            let aggregates = parse_accumulation_register_aggregates_blob(bytes)
                .ok_or(OwnerBoundSourceAssetFailure::Decoder)?;
            if aggregates.is_empty() {
                return Err(OwnerBoundSourceAssetFailure::Empty);
            }
            let register_name = registry
                .canonical_owner_name(route, header_name, owner_reference)
                .map_err(OwnerBoundSourceAssetFailure::Relation)?
                .to_owned();
            Ok(SourceAsset {
                primary_path: object_path.join(route.relative_path()),
                kind: SourceAssetKind::AccumulationRegisterAggregates { register_name },
            })
        }
        _ => Err(OwnerBoundSourceAssetFailure::Relation(
            SourceAssetRelationError::UnsupportedFamily,
        )),
    }
}

fn owner_bound_decoder_miss(role: SourceAssetRole) -> Option<&'static str> {
    match role {
        SourceAssetRole::Rights => Some(ROLE_RIGHTS_DECODER_MISS),
        SourceAssetRole::Aggregates => Some(ACCUMULATION_REGISTER_AGGREGATES_DECODER_MISS),
        _ => None,
    }
}

pub(super) fn is_binary_module_container(bytes: &[u8]) -> bool {
    let Ok(inflated) = inflate_raw_deflate(bytes) else {
        return false;
    };
    let Some(names) = v8_container_element_names(&inflated) else {
        return false;
    };
    ibcmd_compiler_families::compiler::families::assets::BinaryModuleMemberLayout::from_member_names(&names)
        .is_some_and(|layout| {
            !layout.text_member_present || unpack_module_blob_text(bytes).is_err()
        })
}

pub(super) fn v8_container_element_names(bytes: &[u8]) -> Option<BTreeSet<String>> {
    const V8_MAGIC_NUMBER: u32 = 0x7fff_ffff;
    const FILE_HEADER_SIZE: usize = 16;
    const BLOCK_HEADER_SIZE: usize = 31;
    const ELEM_ADDR_SIZE: usize = 12;
    const ELEM_HEADER_PREFIX_SIZE: usize = 20;

    if bytes.len() < FILE_HEADER_SIZE + BLOCK_HEADER_SIZE {
        return None;
    }
    if read_le_u32(bytes, 0)? != V8_MAGIC_NUMBER {
        return None;
    }
    // Storage revision: 1 and 2 (ИТК), 0 in a delivery without source
    // (MONITOR-TRIAL-2.cf, 204 closed and 28 open modules).
    if !matches!(read_le_u32(bytes, 8)?, 0..=2) {
        return None;
    }
    let toc_header = read_v8_block_header(bytes, FILE_HEADER_SIZE)?;
    let toc_start = FILE_HEADER_SIZE + BLOCK_HEADER_SIZE;
    let toc_end = toc_start.checked_add(toc_header.0)?;
    if toc_end > bytes.len() || toc_header.0 % ELEM_ADDR_SIZE != 0 {
        return None;
    }
    let mut names = BTreeSet::new();
    for entry in bytes[toc_start..toc_end].chunks_exact(ELEM_ADDR_SIZE) {
        if read_le_u32(entry, 8)? != V8_MAGIC_NUMBER {
            continue;
        }
        let header_addr = read_le_u32(entry, 0)? as usize;
        let header = read_v8_block_payload(bytes, header_addr)?;
        if header.len() < ELEM_HEADER_PREFIX_SIZE {
            return None;
        }
        let mut units = Vec::new();
        for pair in header[ELEM_HEADER_PREFIX_SIZE..].chunks_exact(2) {
            let unit = u16::from_le_bytes([pair[0], pair[1]]);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        names.insert(String::from_utf16(&units).ok()?);
    }
    Some(names)
}

pub(super) fn read_v8_block_payload(bytes: &[u8], offset: usize) -> Option<&[u8]> {
    let header = read_v8_block_header(bytes, offset)?;
    let start = offset.checked_add(31)?;
    let data_end = start.checked_add(header.0)?;
    let page_end = start.checked_add(header.1)?;
    if data_end > bytes.len() || page_end > bytes.len() || header.2 != 0x7fff_ffff {
        return None;
    }
    Some(&bytes[start..data_end])
}

pub(super) fn read_v8_block_header(bytes: &[u8], offset: usize) -> Option<(usize, usize, u32)> {
    let end = offset.checked_add(31)?;
    let raw = bytes.get(offset..end)?;
    if raw[0] != b'\r'
        || raw[1] != b'\n'
        || raw[10] != b' '
        || raw[19] != b' '
        || raw[28] != b' '
        || raw[29] != b'\r'
        || raw[30] != b'\n'
    {
        return None;
    }
    Some((
        parse_hex_usize(&raw[2..10])?,
        parse_hex_usize(&raw[11..19])?,
        parse_hex_u32_bytes(&raw[20..28])?,
    ))
}

pub(super) fn read_le_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

pub(super) fn parse_hex_usize(bytes: &[u8]) -> Option<usize> {
    usize::from_str_radix(std::str::from_utf8(bytes).ok()?, 16).ok()
}

pub(super) fn parse_hex_u32_bytes(bytes: &[u8]) -> Option<u32> {
    u32::from_str_radix(std::str::from_utf8(bytes).ok()?, 16).ok()
}

/// Every storage entry whose output path another entry also claims, with the
/// message naming both claimants.
///
/// A collision is a refusal about those entries, not about the export: writing
/// either one would silently overwrite the other, so both are withheld and
/// named, and every entry that claims its path alone is still produced. Taking
/// down the whole run instead hides the rest of the picture, which is exactly
/// what a foreign configuration is exported to reveal.
pub(super) fn colliding_source_asset_paths(
    source_assets: &BTreeMap<String, SourceAsset>,
    diagnostics: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut claimants = BTreeMap::<String, Vec<&str>>::new();
    for (file_name, asset) in source_assets {
        let path = asset.primary_path.to_string_lossy().replace('\\', "/");
        claimants.entry(path).or_default().push(file_name.as_str());
    }
    let mut refused = BTreeMap::<String, String>::new();
    for (path, names) in claimants {
        if names.len() < 2 {
            continue;
        }
        let mut message = format!(
            "source asset output path {path} is produced by both {} and {}",
            names[0],
            names[1..].join(" and ")
        );
        for name in &names {
            append_source_asset_diagnostic(&mut message, name, diagnostics);
        }
        for name in names {
            refused.insert(name.to_string(), message.clone());
        }
    }
    refused
}

fn append_source_asset_diagnostic(
    message: &mut String,
    file_name: &str,
    diagnostics: &BTreeMap<String, String>,
) {
    if let Some(diagnostic) = diagnostics.get(file_name) {
        message.push_str("; ");
        message.push_str(file_name);
        message.push_str(": ");
        message.push_str(diagnostic);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum OutputWriteRoute {
    SourceAsset,
    MetadataXml,
    ModuleText,
}

/// Refused output paths for the write routes `colliding_source_asset_paths`
/// cannot see: a form/template/subsystem's own descriptor XML, and a
/// canonical module body. Grouped by write route rather than a single flat
/// file-name key because the same row uuid can be a claimant on more than
/// one route at once -- a form body is both a source asset (`Ext/Form.xml`)
/// and a module-text owner (`Ext/Form/Module.bsl`) -- so refusing one
/// route's collision must never silently withhold the other, unrelated
/// route's output for the same uuid.
#[derive(Debug, Default)]
pub(super) struct ReferenceOutputCollisions {
    /// Additional `source_assets` entries this pass refuses that
    /// `colliding_source_asset_paths` could not see, because the collision
    /// is with a form/template/subsystem/module path rather than another
    /// source asset. Keyed exactly like `source_assets`.
    pub(super) source_assets: BTreeMap<String, String>,
    /// Keyed by the metadata row's own uuid: a form, template, or
    /// subsystem's own descriptor-XML row.
    pub(super) metadata_xml: BTreeMap<String, String>,
    /// Keyed by the module body row id (`<uuid>.<suffix>`), matching
    /// `module_text_paths`.
    pub(super) module_text: BTreeMap<String, String>,
}

fn record_output_claim(
    claimants: &mut BTreeMap<String, Vec<(OutputWriteRoute, String)>>,
    route: OutputWriteRoute,
    file_name: &str,
    path: &Path,
) {
    let path = path.to_string_lossy().replace('\\', "/");
    claimants
        .entry(path)
        .or_default()
        .push((route, file_name.to_string()));
}

/// Every canonical output path claimed by more than one row across every
/// file-writing route: `source_assets`, form/template/subsystem descriptor
/// XML, and canonical module bodies. `colliding_source_asset_paths` only
/// sees `source_assets` -- forms, templates, subsystems, and modules resolve
/// their own output path through their own reference index
/// (`form_refs`/`template_refs`/`subsystem_refs`/`module_text_paths`) that
/// never passed through that check, so two objects resolving to the
/// identical path there raced a writer instead of being refused. Folding
/// `source_assets` back in here also catches a collision between routes, not
/// just within one. A collision is a refusal about those specific
/// claimants, not about the export: both are withheld and named, and every
/// path claimed once alone is still produced.
pub(super) fn colliding_reference_output_paths(
    source_assets: &BTreeMap<String, SourceAsset>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
    module_text_paths: &BTreeMap<String, PathBuf>,
) -> ReferenceOutputCollisions {
    let mut claimants = BTreeMap::<String, Vec<(OutputWriteRoute, String)>>::new();
    for (file_name, asset) in source_assets {
        record_output_claim(
            &mut claimants,
            OutputWriteRoute::SourceAsset,
            file_name,
            &asset.primary_path,
        );
    }
    for (uuid, form_ref) in form_refs {
        record_output_claim(
            &mut claimants,
            OutputWriteRoute::MetadataXml,
            uuid,
            &form_ref.relative_path,
        );
    }
    for (uuid, template_ref) in template_refs {
        if template_ref.orphaned {
            continue;
        }
        record_output_claim(
            &mut claimants,
            OutputWriteRoute::MetadataXml,
            uuid,
            &template_ref.relative_path,
        );
    }
    for (uuid, subsystem_ref) in subsystem_refs {
        record_output_claim(
            &mut claimants,
            OutputWriteRoute::MetadataXml,
            uuid,
            &subsystem_ref.relative_path,
        );
    }
    for (file_name, path) in module_text_paths {
        record_output_claim(
            &mut claimants,
            OutputWriteRoute::ModuleText,
            file_name,
            path,
        );
    }

    let mut refused = ReferenceOutputCollisions::default();
    for (path, entries) in claimants {
        let mut distinct_names = entries
            .iter()
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>();
        distinct_names.sort_unstable();
        distinct_names.dedup();
        if distinct_names.len() < 2 {
            continue;
        }
        let message = format!(
            "output path {path} is produced by both {} and {}",
            distinct_names[0],
            distinct_names[1..].join(" and ")
        );
        for (route, name) in entries {
            let bucket = match route {
                OutputWriteRoute::SourceAsset => &mut refused.source_assets,
                OutputWriteRoute::MetadataXml => &mut refused.metadata_xml,
                OutputWriteRoute::ModuleText => &mut refused.module_text,
            };
            bucket.insert(name, message.clone());
        }
    }
    refused
}

#[derive(Clone, Copy)]
pub(crate) enum PredefinedDataRowsetLayout {
    NestedTable,
    Root,
}

#[derive(Clone, Copy)]
pub(crate) enum PredefinedItemLayout {
    Generic,
    /// Reads exactly like `Generic`, but its items carry a value-type slot, so
    /// every item writes a `Type` element -- empty for the folders that have no
    /// type. All 166 items of this shape in 1C:УТ 11.5.27.75 write one: 144
    /// typed leaves and 22 empty folders, with no counterexample.
    Characteristic,
    Account,
    Calculation,
}

#[derive(Clone, Copy)]
pub(crate) struct PredefinedDataSourceModel {
    xsi_type: &'static str,
    root_tag: &'static str,
    rowset_layout: PredefinedDataRowsetLayout,
    unwrap_single_root: bool,
    item_layout: PredefinedItemLayout,
}

#[derive(Clone)]
pub(crate) enum SourceAssetKind {
    AccumulationRegisterAggregates {
        register_name: String,
    },
    AdditionalIndexes {
        owner: AdditionalIndexesOwner,
    },
    CommandInterface,
    ClientApplicationInterface,
    ExchangePlanContent,
    BusinessProcessFlowchart,
    DataCompositionSchema,
    ExtPicture,
    Form {
        owner_reference: Option<String>,
        header_revision: Option<ibcmd_format_schema::md_object::MdHeaderRevision>,
    },
    Help,
    HomePageWorkArea,
    InflatedBase64OrBinary,
    InflatedBinary,
    MoxelSpreadsheet,
    /// A vendor configuration kept for support: the row holds the `.cf`
    /// deflated once more than the storage layer's own deflate.
    ParentConfigurationFile,
    /// Preserve the list itself when it cannot name all stored files.
    UnresolvedParentList(String),
    PredefinedData {
        model: PredefinedDataSourceModel,
        /// The metadata object that owns the body. A chart of accounts names
        /// its accounting flags and its ext dimension types through its own
        /// record, and a predefined item uuid is unique only inside its owner.
        owner_uuid: String,
    },
    RoleRights,
    Schedule,
    StandaloneContent,
    StyleBody,
    TemplateGeographicalSchema,
    TemplateGraphicalScheme,
    // A form body whose owning record declared no form type this reader can
    // name. Refused rather than guessed.
    UndeclaredFormType,
    WsDefinition,
}

#[derive(Clone, Default)]
pub(super) struct StandaloneContentReferences {
    pub(super) object_refs: BTreeMap<String, String>,
    /// Every uuid that owns a configuration storage record.
    ///
    /// A standalone-content list may still name a uuid this configuration no
    /// longer stores. The platform drops such an item from its own
    /// `Ext/StandaloneConfigurationContent.bin` -- ERP УХ 3.3.3.3 lists
    /// `b5cd6fb8-8130-459a-9a23-96f1f1f5e17e`, which owns no `Config` row, and
    /// the native file writes 5,269 items and never mentions it. Keeping the
    /// set separate lets a name that is missing for a record that *does* exist
    /// stay fail-closed, because that would be a gap in this index.
    pub(super) storage_record_uuids: BTreeSet<String>,
}

pub(super) struct SourceAsset {
    pub(super) primary_path: PathBuf,
    pub(super) kind: SourceAssetKind,
}

pub(super) enum WrittenSourceAsset {
    /// The platform retains the storage row in its inventory and writes no file.
    NativeOmission(&'static str),
    Emitted {
        primary_path: PathBuf,
        diagnostics: Vec<FormSourceAssetDiagnostic>,
    },
    OpaqueNotEmitted {
        primary_path: PathBuf,
        diagnostics: Vec<FormSourceAssetDiagnostic>,
    },
    RejectedNotEmitted {
        primary_path: PathBuf,
        diagnostics: Vec<FormSourceAssetDiagnostic>,
    },
    /// A classified refusal from a non-form source-asset codec, collected
    /// instead of aborting the diagnostic traversal. The codec named a stable
    /// diagnostic code and a failure class, which is what makes the refusal
    /// reportable rather than an arbitrary error.
    TypedRejectionNotEmitted {
        primary_path: PathBuf,
        family: &'static str,
        code: &'static str,
        classification: &'static str,
        raw_length: usize,
        raw_sha256: String,
    },
}

/// A refusal a codec located in the stored source data.
///
/// Carrying a stable code and a failure class is what makes a refusal
/// reportable: the diagnostic export records it and continues, while every
/// other error stays fatal. A codec must raise it before it writes any part of
/// the asset, so a collected refusal never leaves a partial file behind.
#[derive(Debug)]
pub(super) struct SourceAssetRefusal {
    code: &'static str,
    class: MetadataSourceFailureClass,
    detail: String,
}

impl SourceAssetRefusal {
    pub(super) fn new(
        code: &'static str,
        class: MetadataSourceFailureClass,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            code,
            class,
            detail: detail.into(),
        }
    }

    pub(super) const fn code(&self) -> &'static str {
        self.code
    }

    pub(super) const fn class(&self) -> MetadataSourceFailureClass {
        self.class
    }
}

impl std::fmt::Display for SourceAssetRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Same header shape the persisted diagnostic ledger uses.
        write!(
            formatter,
            "[error {} {}] {}",
            self.code,
            self.class.as_str(),
            self.detail
        )
    }
}

impl std::error::Error for SourceAssetRefusal {}

/// Digest of the exact stored bytes a refusal was raised for.
pub(super) fn raw_body_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Stable family token used by the completeness report and its clusters.
pub(super) const fn source_asset_family_token(kind: &SourceAssetKind) -> &'static str {
    match kind {
        SourceAssetKind::Form { .. } => "form",
        SourceAssetKind::DataCompositionSchema => "dcs",
        _ => "unknown",
    }
}

/// A classified refusal is collectible when the codec located the failure in
/// the source data: the bytes are outside the evidenced cohort, malformed, or
/// unresolved against the configuration. Internal invariants and unclassified
/// failures stay fatal, because they describe a defect in this tool.
pub(super) const fn is_collectible_source_refusal(class: MetadataSourceFailureClass) -> bool {
    matches!(
        class,
        MetadataSourceFailureClass::Unsupported
            | MetadataSourceFailureClass::Malformed
            | MetadataSourceFailureClass::Unresolved
            | MetadataSourceFailureClass::Ambiguous
    )
}

/// Whether a storage row's owner names a configuration generation an online
/// update has already superseded.
///
/// An online (dynamic) configuration update renames the outgoing generation's
/// rows by inserting `_dynupdate_<generation uuid>` before the storage suffix
/// -- the alias `mssql_main_activation` itself writes when it performs that
/// transition -- and leaves them beside the active ones. They are a previous
/// configuration, not a second claimant on this one's source tree.
///
/// Evidence, ERP УХ 3.3.3.3: the `Config` table carries 156 such rows, under
/// the two generations `15bcc426-54ca-410a-9543-768987b832ac` and
/// `17894f1a-0404-4132-9792-15816a396671`, and the native export publishes the
/// content of none of them. Only one of them was ever visible in the output:
/// `Ext/ParentConfigurations.bin` is named by the configuration root's own
/// uuid, which both superseded generations also carry, so all three rows
/// claimed the one path and the collision rule withheld the active row along
/// with the two stale ones -- the one file the 2026-09-19 native tree has and
/// that export did not.
///
/// Re-verified 2026-09-21 against that same database, because the 14 643 450
/// byte `Ext/ParentConfigurations.bin` in the 2026-09-19 native tree reads
/// like a body only an aliased row could hold, which would make this filter
/// the defect. It is not, on every axis checked:
///
/// * Inflating all three claimants (raw deflate) gives 16 bytes
///   `{6,0,0,0,1,0}` -- zero parent configurations -- for the plain row, and
///   4 013 769 bytes for each alias. The aliases carry a *different* support
///   chain, versions `2.0.9.27` and `2.0.9.28`, where the native file carries
///   one entry at `3.3.3.3`; neither alias's bytes occur anywhere inside it.
///   Publishing an alias here would not reproduce that file even once.
/// * No table in the database (`Config`, `ConfigSave`, `Params`, `Files`,
///   `DepotFiles`, `ConfigCAS`, `ConfigCASSave`) holds a `DynamicallyUpdated`
///   row, so no generation is active and `dynamic_generation`'s overlay is
///   correctly inert. The 156 aliases were all written 2023-09-07.
/// * The 14 MB body is simply gone. The native tree was captured 2026-09-19
///   22:42; at 23:24 that day an `ibcmd-rs` load-parity run rewrote the plain
///   `.4` row to the stub together with `root`, `version`, `versions` and two
///   objects, leaving its marker in a synonym -- "(ibcmd-rs load parity
///   2026-09-19 x1)". The configuration came off support *after* the
///   baseline was taken.
/// * Native `ibcmd` 8.3.27.2214 re-run against the live database on
///   2026-09-21 writes those same 16 bytes, byte-identical to this export
///   (sha256 `144e8c19…`). The baseline entry is stale, not a parity gap.
/// * Diffed whole-tree, that re-run settles it: this export against the
///   2026-09-21 native tree is 140 709 unchanged and 0 different, while the
///   *native* re-run against its own 2026-09-19 tree reproduces the very same
///   140 704 / 5 split -- the same five paths, the same hashes. All five are
///   the 23:24 rows: the two objects, this `.4` row, and the three
///   `configVersion` entries they move in `ConfigDumpInfo.xml`.
///
/// So this filter stays: it is what leaves the plain row the sole claimant on
/// `Ext/ParentConfigurations.bin` instead of colliding it into a refusal.
/// `publishes_the_plain_row_when_superseded_generations_claim_its_path` pins
/// that.
fn is_superseded_generation_owner(owner: &str) -> bool {
    let Some((base, generation)) = owner.split_once("_dynupdate_") else {
        return false;
    };
    !base.is_empty() && uuid::Uuid::parse_str(generation).is_ok()
}

#[expect(
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
pub(super) fn source_asset_paths_with_indexes(
    rows: &[ConfigRow],
    sources: &SourceRows<'_>,
    configuration_groups: &BTreeSet<String>,
    command_refs: &BTreeMap<String, String>,
    metadata_refs: &BTreeMap<String, MetadataCommandReference>,
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> BTreeMap<String, SourceAsset> {
    let rows_by_file_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let file_names = rows
        .iter()
        .map(|row| row.file_name.as_str())
        .collect::<BTreeSet<_>>();
    let mut suffixes_by_id = BTreeMap::<&str, BTreeSet<&str>>::new();
    for file_name in &file_names {
        let Ok(row_id) = ConfigRowId::parse(file_name) else {
            continue;
        };
        if is_superseded_generation_owner(row_id.owner()) {
            continue;
        }
        suffixes_by_id
            .entry(row_id.owner())
            .or_default()
            .insert(row_id.suffix_component());
    }
    let role_rights_object_refs = build_role_rights_object_reference_index(object_refs, form_refs);
    // An EDS child's assets hang off `ExternalDataSources/<root>/...`, which
    // its own folder does not name.
    let metadata_texts = sources.texts;
    let eds_dirs = sources.owner_dirs();

    let has_configuration = super::config_dump_info::configuration_top_level_reference(object_refs)
        .is_some()
        || metadata_texts
            .iter()
            .any(super::is_configuration_metadata_row);
    let mut paths = BTreeMap::new();
    for (metadata_id, suffixes) in suffixes_by_id {
        if file_names.contains(metadata_id) {
            continue;
        }
        let is_configuration_group = configuration_groups.contains(metadata_id);
        // The fixed alias can also hold the supplier list. Preserve its
        // selected asset routes without admitting it as a module group.
        if has_configuration
            && !is_configuration_group
            && !super::config_dump_info::is_configuration_alias(metadata_id, object_refs)
        {
            continue;
        }
        for route in ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
            .configuration_routes()
        {
            let Some(kind) = configuration_source_asset_kind(route.role()) else {
                continue;
            };
            let suffix = route.suffix().trim_start_matches('.');
            if !is_configuration_group && matches!(kind, SourceAssetKind::ExtPicture) {
                continue;
            }
            if !is_configuration_group && !suffixes.contains(suffix) {
                continue;
            }
            let body_id = format!("{metadata_id}.{suffix}");
            if file_names.contains(body_id.as_str()) {
                paths.insert(
                    body_id,
                    SourceAsset {
                        primary_path: PathBuf::from(route.relative_path()),
                        kind,
                    },
                );
            }
        }
        let route = configuration_standalone_route();
        let standalone_id = format!("{metadata_id}{}", route.suffix());
        if is_configuration_group && file_names.contains(standalone_id.as_str()) {
            paths.insert(
                standalone_id,
                SourceAsset {
                    primary_path: PathBuf::from(route.relative_path()),
                    kind: SourceAssetKind::StandaloneContent,
                },
            );
        }
        for role in [
            ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::MainSectionCommandInterface,
            ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::CommandInterface,
        ] {
            let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                .route("Configuration", role)
                .expect("configuration command-interface route is registered");
            let suffix = route.suffix().trim_start_matches('.');
            if !is_configuration_group && !suffixes.contains(suffix) {
                continue;
            }
            let interface_id = format!("{metadata_id}.{suffix}");
            let is_selected_header = rows_by_file_name
                .get(interface_id.as_str())
                .is_some_and(|row| row.binary_is_empty());
            // A decoded-but-entirely-empty root command interface (wire
            // shape `{7,0,0,0,0,0,0}`) is a record the platform tracks by
            // identity without ever rendering a file for -- confirmed
            // against WMS5's `МодульWebОбмена_ERP25.cf`, whose Configuration
            // `.9`/`.a` records decode cleanly to zero sections and stay
            // absent from the native export tree. `CommandInterface::is_empty`
            // is the fail-closed line: it only suppresses emission when
            // every section decoded to nothing, never on a decode failure.
            let is_command_interface = is_selected_header
                || rows_by_file_name
                    .get(interface_id.as_str())
                    .and_then(|row| row.binary_bytes().ok())
                    .is_some_and(|bytes| {
                        parse_command_interface_blob(&bytes, command_refs, metadata_refs)
                            .is_some_and(|interface| !interface.is_empty())
                    });
            if is_command_interface {
                paths.insert(
                    interface_id,
                    SourceAsset {
                        primary_path: PathBuf::from(route.relative_path()),
                        kind: SourceAssetKind::CommandInterface,
                    },
                );
            }
        }
    }
    let discoveries = parallel::install(|| {
        metadata_texts
            .par_iter()
            .map(|row| {
                source_assets_from_metadata_text_inner(
                    row,
                    &file_names,
                    &rows_by_file_name,
                    command_refs,
                    metadata_refs,
                    &role_rights_object_refs,
                    field_refs,
                    type_index,
                    subsystem_refs,
                    eds_dirs,
                )
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_else(|_| {
        metadata_texts
            .iter()
            .map(|row| {
                source_assets_from_metadata_text_inner(
                    row,
                    &file_names,
                    &rows_by_file_name,
                    command_refs,
                    metadata_refs,
                    &role_rights_object_refs,
                    field_refs,
                    type_index,
                    subsystem_refs,
                    eds_dirs,
                )
            })
            .collect()
    });
    for discovery in discoveries.into_iter().flatten() {
        for (body_id, asset) in discovery.assets {
            paths.insert(body_id, asset);
        }
    }
    paths.extend(form_help_asset_paths(rows, &rows_by_file_name, form_refs));
    paths.extend(form_body_asset_paths(
        form_refs,
        &file_names,
        &declared_form_types(metadata_texts),
    ));
    paths.extend(template_body_asset_paths(template_refs, &file_names));
    // A dropped common template takes every source file of its own record
    // with it (its help pages, its body). The record is identified by its
    // uuid: a live template that sanitizes to the same directory name keeps
    // its files.
    let orphaned: Vec<&str> = template_refs
        .iter()
        .filter(|(_, template_ref)| template_ref.orphaned)
        .map(|(uuid, _)| uuid.as_str())
        .collect();
    if !orphaned.is_empty() {
        paths.retain(|body_id, _| {
            !orphaned.iter().any(|uuid| {
                body_id
                    .strip_prefix(uuid)
                    .is_some_and(|rest| rest.starts_with('.'))
            })
        });
    }

    paths
}

pub(super) const TEMPLATE_TYPE_MISS: &str = "template_source_asset_type_unclassified";
const COMMAND_INTERFACE_EMPTY_MISS: &str = "command_interface_empty";
const COMMAND_INTERFACE_DECODER_MISS: &str = "command_interface_decoder_failed";
const CONFIGURATION_INTERFACE_DECODER_MISS: &str = "configuration_command_interface_decoder_failed";
const PREDEFINED_DATA_DECODER_MISS: &str = "predefined_data_decoder_failed";

pub(super) const FORM_HELP_DISCOVERY_MISS: &str = "form_help_decoder_failed";
pub(super) const HELP_DISCOVERY_MISS: &str = "help_decoder_failed";

impl super::MssqlDumpRowManifest {
    // A header-only probe can miss an asset the payload later proves
    // empty. Keep unrelated discovery and owner diagnostics intact.
    pub(super) fn reconcile_empty_body(&self, misses: &mut BTreeMap<String, String>) {
        let Some(kind) = self.no_file_kind else {
            return;
        };
        let Some(reason) = misses.get(&self.file_name) else {
            return;
        };
        if matches!(
            (kind, reason.as_str()),
            (EMPTY_HELP, FORM_HELP_DISCOVERY_MISS | HELP_DISCOVERY_MISS)
                | (
                    EMPTY_AGGREGATES,
                    ACCUMULATION_REGISTER_AGGREGATES_EMPTY
                        | ACCUMULATION_REGISTER_AGGREGATES_DECODER_MISS
                )
                | (
                    EMPTY_COMMAND_INTERFACE,
                    COMMAND_INTERFACE_EMPTY_MISS
                        | COMMAND_INTERFACE_DECODER_MISS
                        | CONFIGURATION_INTERFACE_DECODER_MISS
                )
                | (EMPTY_PREDEFINED_DATA, PREDEFINED_DATA_DECODER_MISS)
        ) {
            misses.remove(&self.file_name);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn source_asset_discovery_misses(
    sources: &SourceRows<'_>,
    file_names: &BTreeSet<&str>,
    configuration_groups: &BTreeSet<String>,
    rows_by_file_name: &BTreeMap<&str, &ConfigRow>,
    command_refs: &BTreeMap<String, String>,
    metadata_refs: &BTreeMap<String, MetadataCommandReference>,
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
    form_refs: &BTreeMap<String, FormSourceReference>,
    template_refs: &BTreeMap<String, TemplateSourceReference>,
) -> BTreeMap<String, String> {
    // The diagnostics use the same owner directories as the paths themselves.
    let metadata_texts = sources.texts;
    let eds_dirs = sources.owner_dirs();
    let row_misses = parallel::install(|| {
        metadata_texts
            .par_iter()
            .filter(|row| row.folder.is_some())
            .map(|row| {
                source_asset_discovery_misses_for_metadata_row(
                    row,
                    file_names,
                    rows_by_file_name,
                    command_refs,
                    metadata_refs,
                    object_refs,
                    field_refs,
                    type_index,
                    subsystem_refs,
                    eds_dirs,
                )
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_else(|_| {
        metadata_texts
            .iter()
            .filter(|row| row.folder.is_some())
            .map(|row| {
                source_asset_discovery_misses_for_metadata_row(
                    row,
                    file_names,
                    rows_by_file_name,
                    command_refs,
                    metadata_refs,
                    object_refs,
                    field_refs,
                    type_index,
                    subsystem_refs,
                    eds_dirs,
                )
            })
            .collect()
    });
    let mut misses = BTreeMap::new();
    for row_misses in row_misses {
        misses.extend(row_misses);
    }
    for owner_id in configuration_groups {
        for suffix in ["9", "a"] {
            let body_id = format!("{owner_id}.{suffix}");
            if !file_names.contains(body_id.as_str()) {
                continue;
            }
            // The streamed reader has only the header until conversion.
            if rows_by_file_name
                .get(body_id.as_str())
                .is_some_and(|row| row.binary_is_empty())
            {
                continue;
            }
            let parsed = rows_by_file_name
                .get(body_id.as_str())
                .and_then(|row| row.binary_bytes().ok())
                .is_some_and(|bytes| {
                    parse_command_interface_blob(&bytes, command_refs, metadata_refs).is_some()
                });
            if !parsed {
                misses.insert(body_id, CONFIGURATION_INTERFACE_DECODER_MISS.to_string());
            }
        }
    }
    for form_uuid in form_refs.keys() {
        let help_id = format!("{form_uuid}.1");
        if !file_names.contains(help_id.as_str()) {
            continue;
        }
        let parsed = rows_by_file_name
            .get(help_id.as_str())
            .and_then(|row| row.binary_bytes().ok())
            .is_some_and(|bytes| parse_help_blob_pages(&bytes).is_some());
        if !parsed {
            misses.insert(help_id, FORM_HELP_DISCOVERY_MISS.to_owned());
        }
    }
    for (uuid, template_ref) in template_refs {
        if template_ref.orphaned {
            continue;
        }
        let body_id = format!("{uuid}.0");
        if file_names.contains(body_id.as_str())
            && template_body_source_asset(template_ref.template_type).is_none()
        {
            misses.insert(body_id, TEMPLATE_TYPE_MISS.to_string());
        }
    }
    misses
}

#[allow(clippy::too_many_arguments)]
fn source_asset_discovery_misses_for_metadata_row(
    row: &MetadataTextRow,
    file_names: &BTreeSet<&str>,
    rows_by_file_name: &BTreeMap<&str, &ConfigRow>,
    command_refs: &BTreeMap<String, String>,
    metadata_refs: &BTreeMap<String, MetadataCommandReference>,
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
    eds_dirs: &BTreeMap<String, PathBuf>,
) -> BTreeMap<String, String> {
    match source_assets_from_metadata_text_inner(
        row,
        file_names,
        rows_by_file_name,
        command_refs,
        metadata_refs,
        object_refs,
        field_refs,
        type_index,
        subsystem_refs,
        eds_dirs,
    ) {
        Some(discovery) => discovery.misses,
        None => BTreeMap::from([(
            row.file_name.clone(),
            "metadata_source_asset_relation_unclassified".to_string(),
        )]),
    }
}

pub(super) fn template_body_asset_paths(
    template_refs: &BTreeMap<String, TemplateSourceReference>,
    file_names: &BTreeSet<&str>,
) -> BTreeMap<String, SourceAsset> {
    let mut paths = BTreeMap::new();
    for (uuid, template_ref) in template_refs {
        if template_ref.orphaned {
            continue;
        }
        let body_id = format!("{uuid}.0");
        if !file_names.contains(body_id.as_str()) {
            continue;
        }
        let Some((file_name, kind)) = template_body_source_asset(template_ref.template_type) else {
            continue;
        };
        paths.insert(
            body_id,
            SourceAsset {
                primary_path: template_ref
                    .relative_path
                    .with_extension("")
                    .join("Ext")
                    .join(file_name),
                kind,
            },
        );
    }

    paths
}

pub(super) fn template_body_source_asset(
    template_type: &str,
) -> Option<(&'static str, SourceAssetKind)> {
    if ibcmd_schema::external_named::is_geographical_schema_template_type(template_type) {
        return Some(("Template.xml", SourceAssetKind::TemplateGeographicalSchema));
    }
    match template_type {
        "AddIn" => Some(("Template.bin", SourceAssetKind::InflatedBase64OrBinary)),
        "BinaryData" => Some(("Template.bin", SourceAssetKind::InflatedBase64OrBinary)),
        "DataCompositionAppearanceTemplate" => {
            Some(("Template.xml", SourceAssetKind::InflatedBinary))
        }
        "DataCompositionSchema" => Some(("Template.xml", SourceAssetKind::DataCompositionSchema)),
        "GraphicalSchema" => Some(("Template.xml", SourceAssetKind::TemplateGraphicalScheme)),
        "HTMLDocument" => Some(("Template.xml", SourceAssetKind::Help)),
        "TextDocument" => Some(("Template.txt", SourceAssetKind::InflatedBinary)),
        "SpreadsheetDocument" => Some(("Template.xml", SourceAssetKind::MoxelSpreadsheet)),
        _ => None,
    }
}

type StoredFormType = (
    DeclaredFormType,
    Option<ibcmd_format_schema::md_object::MdHeaderRevision>,
);

/// Every form uuid these metadata rows declare, mapped to the form type the
/// record itself declares. A uuid absent from this map declared nothing this
/// reader can name; the body routing below turns that into a typed refusal.
pub(super) fn declared_form_types(
    metadata_texts: &[MetadataTextRow],
) -> BTreeMap<String, StoredFormType> {
    let extension = super::extension::active();
    let mut types = BTreeMap::new();
    for row in metadata_texts {
        let Some(declaration) = super::forms::row_form_declaration(&row.text, &row.file_name)
        else {
            continue;
        };
        let inherited = extension.as_ref().and_then(|extension| {
            if row.kind.as_deref() == Some(ibcmd_schema::metadata_kind::COMMON_FORM_KIND) {
                extension.inherited_common_form_type(&row.file_name)
            } else {
                None
            }
        });
        if let Some(form_type) = inherited.or(declaration.kind) {
            // Both 8.5 profiles share the form body layout. Read the
            // descriptor's own header before down-converting the body.
            let revision = split_1c_braced_fields(declaration.header, 0).and_then(|parts| {
                ibcmd_format_schema::md_object::MdHeaderRevision::from_tag(parts.first()?.trim())
            });
            types.insert(row.file_name.clone(), (form_type, revision));
        }
    }
    types
}

pub(super) fn form_body_asset_paths(
    form_refs: &BTreeMap<String, FormSourceReference>,
    file_names: &BTreeSet<&str>,
    form_types: &BTreeMap<String, StoredFormType>,
) -> BTreeMap<String, SourceAsset> {
    let mut paths = BTreeMap::new();
    for (form_uuid, form_ref) in form_refs {
        let body_id = format!("{form_uuid}.0");
        if !file_names.contains(body_id.as_str()) {
            continue;
        }
        let mut form_dir = form_ref.relative_path.clone();
        form_dir.set_extension("");
        // The declared form type, not the shape of the body, picks the file
        // the platform writes: a managed form gets the rendered `Form.xml`,
        // an ordinary one gets its stored body verbatim as `Form.bin`.
        // Confirmed byte-for-byte on all nine ordinary ERP УХ 3.2.12.6 forms
        // (`docs/evidence/uh-ordinary-form-body-20260826.md`).
        let asset = match form_types.get(form_uuid) {
            Some((DeclaredFormType::Ordinary, _)) => SourceAsset {
                primary_path: form_dir.join("Ext").join("Form.bin"),
                kind: SourceAssetKind::InflatedBinary,
            },
            Some((DeclaredFormType::Managed, header_revision)) => SourceAsset {
                primary_path: form_dir.join("Ext").join("Form.xml"),
                kind: SourceAssetKind::Form {
                    owner_reference: form_owner_reference_name(form_ref),
                    header_revision: *header_revision,
                },
            },
            None => SourceAsset {
                primary_path: form_dir.join("Ext").join("Form.xml"),
                kind: SourceAssetKind::UndeclaredFormType,
            },
        };
        paths.insert(body_id, asset);
    }

    paths
}

/// The list and the vendor files can have different owners. The list belongs
/// to the configuration header, the vendor UUIDs suffix its descriptor ID.
pub(super) fn insert_parent_configuration_assets(
    paths: &mut BTreeMap<String, SourceAsset>,
    list_texts: &BTreeMap<String, String>,
    file_names: &BTreeSet<&str>,
    metadata: &[MetadataTextRow],
) {
    for (list_id, text) in list_texts {
        let Some(list) = paths.get_mut(list_id) else {
            continue;
        };
        if list.primary_path != Path::new("Ext/ParentConfigurations.bin") {
            continue;
        }
        let Some(fields) = split_1c_braced_fields(text.trim_start_matches('\u{feff}'), 0) else {
            continue;
        };
        let bodies = if let Some((uuid, name)) = single_parent_fields(&fields) {
            // Retain the single-supplier lookup even for a detached row set.
            let suffix = format!(".{uuid}");
            let mut matches = file_names.iter().filter(|id| id.ends_with(suffix.as_str()));
            let (Some(body), None) = (matches.next(), matches.next()) else {
                continue;
            };
            vec![(body.to_string(), name)]
        } else if ibcmd_schema::configuration_root::has_multiple_suppliers(&fields) {
            let Some(mut bodies) = parent_configuration_bodies(text, metadata) else {
                list.kind = SourceAssetKind::UnresolvedParentList(
                    "ParentConfigurations.bin saved, supplier names or IDs could not be matched uniquely".to_owned(),
                );
                continue;
            };
            let mut missing = Vec::new();
            bodies.retain(|(key, name)| {
                let stored = file_names.contains(key.as_str());
                if !stored {
                    missing.push(format!("{name}.cf ({key})"));
                }
                stored
            });
            if !missing.is_empty() {
                list.kind = SourceAssetKind::UnresolvedParentList(format!(
                    "ParentConfigurations.bin saved, missing stored supplier bodies: {}",
                    missing.join(", ")
                ));
            }
            bodies
        } else {
            continue;
        };
        for (body, name) in bodies {
            paths.insert(
                body,
                SourceAsset {
                    primary_path: PathBuf::from("Ext/ParentConfigurations")
                        .join(format!("{name}.cf")),
                    kind: SourceAssetKind::ParentConfigurationFile,
                },
            );
        }
    }
}

fn parent_configuration_bodies(
    text: &str,
    metadata: &[MetadataTextRow],
) -> Option<Vec<(String, String)>> {
    let suppliers = multiple_parent_configurations(text)?;
    let mut roots = metadata
        .iter()
        .filter(|row| super::is_configuration_metadata_row(row));
    let root = &roots.next()?.file_name;
    if roots.next().is_some() {
        return None;
    }
    Some(
        suppliers
            .into_iter()
            .map(|(id, name)| (format!("{root}.{id}"), name))
            .collect(),
    )
}

/// A complete distribution record with a unique, portable filename per ID.
/// The caller joins these names to the stored bodies or the source files.
#[doc(hidden)]
pub fn multiple_parent_configurations(text: &str) -> Option<Vec<(String, String)>> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if scan_1c_braced_value(text, 0)? != text.len() {
        return None;
    }
    let fields = split_1c_braced_fields(text, 0)?;
    let suppliers = ibcmd_schema::configuration_root::distribution_suppliers(&fields)?;
    if suppliers.len() < 2 {
        return None;
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut bodies = Vec::new();
    for (id, quoted) in suppliers {
        let (name, used) = parse_1c_quoted_string_with_len(quoted)?;
        if used != quoted.len()
            || !ibcmd_1c_text::is_source_path_segment(&name)
            || !ids.insert(id.to_ascii_lowercase())
            || !names.insert(name.to_lowercase())
        {
            return None;
        }
        bodies.push((id.to_owned(), name));
    }
    Some(bodies)
}

/// The single-parent layout supported by both export and sync cleanup.
pub(super) fn parent_configuration_entry(text: &str) -> Option<(String, String)> {
    let text = text.trim_start_matches('\u{feff}');
    single_parent_fields(&split_1c_braced_fields(text, 0)?)
}

fn single_parent_fields(fields: &[&str]) -> Option<(String, String)> {
    if fields.first().map(|field| field.trim()) != Some("6")
        || fields.get(2).map(|field| field.trim()) != Some("1")
    {
        return None;
    }
    let uuid = parse_uuid_field(fields.get(3)?.trim())?;
    let name = parse_1c_quoted_string(fields.get(8)?.trim())?;
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    Some((uuid, name))
}

/// The rows that hold a configuration's `Ext/ParentConfigurations.bin`.
pub(super) fn parent_configuration_list_ids(paths: &BTreeMap<String, SourceAsset>) -> Vec<String> {
    paths
        .iter()
        .filter(|(_, asset)| asset.primary_path == Path::new("Ext/ParentConfigurations.bin"))
        .map(|(id, _)| id.clone())
        .collect()
}

/// A deflated row's text, when it inflates to UTF-8 with any content.
pub(super) fn inflated_row_text(bytes: &[u8]) -> Option<String> {
    let inflated = inflate_raw_deflate(bytes).ok()?;
    let text = String::from_utf8(inflated).ok()?;
    (!text.is_empty()).then_some(text)
}

fn configuration_source_asset_kind(
    role: ibcmd_compiler_families::compiler::families::assets::SourceAssetRole,
) -> Option<SourceAssetKind> {
    use ibcmd_compiler_families::compiler::families::assets::SourceAssetRole;
    match role {
        SourceAssetRole::Splash | SourceAssetRole::Logo | SourceAssetRole::MainSectionPicture => {
            Some(SourceAssetKind::ExtPicture)
        }
        SourceAssetRole::Help => Some(SourceAssetKind::Help),
        SourceAssetRole::ParentConfigurations | SourceAssetRole::MobileClientSignature => {
            Some(SourceAssetKind::InflatedBinary)
        }
        SourceAssetRole::HomePageWorkArea => Some(SourceAssetKind::HomePageWorkArea),
        SourceAssetRole::ClientApplicationInterface => {
            Some(SourceAssetKind::ClientApplicationInterface)
        }
        _ => None,
    }
}

#[allow(dead_code)]
#[expect(
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
pub(super) fn source_assets_from_metadata_blob(
    blob: &[u8],
    uuid: &str,
    file_names: &BTreeSet<&str>,
    rows_by_file_name: &BTreeMap<&str, &ConfigRow>,
    command_refs: &BTreeMap<String, String>,
    metadata_refs: &BTreeMap<String, MetadataCommandReference>,
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> Vec<(String, SourceAsset)> {
    // The blob entry point does not carry the row set an EDS chain needs.
    let eds_dirs = BTreeMap::new();
    metadata_text_row_from_blob(uuid, blob)
        .and_then(|row| {
            source_assets_from_metadata_text_inner(
                &row,
                file_names,
                rows_by_file_name,
                command_refs,
                metadata_refs,
                object_refs,
                field_refs,
                type_index,
                subsystem_refs,
                &eds_dirs,
            )
        })
        .map(|discovery| discovery.assets)
        .unwrap_or_default()
}

#[allow(dead_code)]
#[expect(
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
pub(super) fn source_assets_from_metadata_text(
    row: &MetadataTextRow,
    file_names: &BTreeSet<&str>,
    rows_by_file_name: &BTreeMap<&str, &ConfigRow>,
    command_refs: &BTreeMap<String, String>,
    metadata_refs: &BTreeMap<String, MetadataCommandReference>,
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
) -> Vec<(String, SourceAsset)> {
    // The unused-owner helper has no row set to derive an EDS chain from.
    let eds_dirs = BTreeMap::new();
    source_assets_from_metadata_text_inner(
        row,
        file_names,
        rows_by_file_name,
        command_refs,
        metadata_refs,
        object_refs,
        field_refs,
        type_index,
        subsystem_refs,
        &eds_dirs,
    )
    .map(|discovery| discovery.assets)
    .unwrap_or_default()
}

pub(super) struct SourceAssetDiscovery {
    pub(super) assets: Vec<(String, SourceAsset)>,
    pub(super) misses: BTreeMap<String, String>,
}

#[expect(
    clippy::too_many_arguments,
    reason = "moved verbatim in #559; cleanup later"
)]
pub(super) fn source_assets_from_metadata_text_inner(
    row: &MetadataTextRow,
    file_names: &BTreeSet<&str>,
    rows_by_file_name: &BTreeMap<&str, &ConfigRow>,
    command_refs: &BTreeMap<String, String>,
    metadata_refs: &BTreeMap<String, MetadataCommandReference>,
    object_refs: &BTreeMap<String, String>,
    field_refs: &BTreeMap<String, String>,
    type_index: &BTreeMap<String, String>,
    subsystem_refs: &BTreeMap<String, SubsystemSourceReference>,
    eds_dirs: &BTreeMap<String, PathBuf>,
) -> Option<SourceAssetDiscovery> {
    let uuid = row.file_name.as_str();
    let kind = row.kind.as_deref()?;
    let folder = row.folder?;
    let header = row.header.as_ref()?;
    let owner_family = FamilyId::parse(kind).ok()?;
    let registry = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry;
    let object_path = if kind == "Subsystem" {
        subsystem_refs
            .get(uuid)
            .map(|subsystem_ref| subsystem_ref.relative_path.with_extension(""))
            .unwrap_or_else(|| {
                PathBuf::from(folder).join(sanitize_source_path_segment(&header.name))
            })
    } else if let Some(dir) = eds_dirs.get(uuid) {
        dir.clone()
    } else {
        PathBuf::from(folder).join(sanitize_source_path_segment(&header.name))
    };
    let mut assets = Vec::new();
    let mut misses = BTreeMap::new();

    if kind == "ExchangePlan" {
        let content_id = format!("{uuid}.1");
        if file_names.contains(content_id.as_str()) {
            assets.push((
                content_id,
                SourceAsset {
                    primary_path: object_path.join("Ext").join("Content.xml"),
                    kind: SourceAssetKind::ExchangePlanContent,
                },
            ));
        }
    }

    if kind == "BusinessProcess" {
        let flowchart_id = format!("{uuid}.7");
        if file_names.contains(flowchart_id.as_str()) {
            assets.push((
                flowchart_id,
                SourceAsset {
                    primary_path: object_path.join("Ext").join("Flowchart.xml"),
                    kind: SourceAssetKind::BusinessProcessFlowchart,
                },
            ));
        }
    }

    if let Some(suffix) = additional_indexes_body_suffix(kind) {
        let additional_indexes_id = format!("{uuid}.{suffix}");
        if file_names.contains(additional_indexes_id.as_str()) {
            assets.push((
                additional_indexes_id,
                SourceAsset {
                    primary_path: object_path.join("Ext").join("AdditionalIndexes.xml"),
                    kind: SourceAssetKind::AdditionalIndexes {
                        owner: AdditionalIndexesOwner {
                            kind: kind.to_string(),
                            name: header.name.clone(),
                            uuid: uuid.to_string(),
                        },
                    },
                },
            ));
        }
    }

    if let Some(route) = registry.owner_bound_route(&owner_family) {
        let body_id = format!("{uuid}{}", route.suffix());
        if file_names.contains(body_id.as_str()) {
            let row_id = ConfigRowId::parse(&body_id).ok()?;
            let route = registry
                .owner_bound_relation(&owner_family, row_id.suffix())
                .ok()?;
            let relation_result = rows_by_file_name
                .get(body_id.as_str())
                .and_then(|row| row.binary_bytes().ok())
                .map(|bytes| {
                    owner_bound_source_asset(
                        route,
                        &object_path,
                        &header.name,
                        object_refs.get(uuid).map(String::as_str),
                        &bytes,
                        object_refs,
                        field_refs,
                    )
                })
                .unwrap_or(Err(OwnerBoundSourceAssetFailure::Decoder));
            match relation_result {
                Ok(asset) => assets.push((body_id, asset)),
                Err(OwnerBoundSourceAssetFailure::Decoder) => {
                    let reason = owner_bound_decoder_miss(route.role())?;
                    misses.insert(body_id, reason.to_owned());
                }
                Err(OwnerBoundSourceAssetFailure::Empty) => {
                    misses.insert(body_id, ACCUMULATION_REGISTER_AGGREGATES_EMPTY.to_owned());
                }
                Err(OwnerBoundSourceAssetFailure::Relation(_)) => {}
            }
        }
    }

    let body_id = format!("{uuid}.0");
    if file_names.contains(body_id.as_str()) {
        let asset = match kind {
            "CommonPicture" => ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                .route(
                    "CommonPicture",
                    ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::Picture,
                )
                .map(|route| SourceAsset {
                    primary_path: object_path.join(route.relative_path()),
                    kind: SourceAssetKind::ExtPicture,
                }),
            "ScheduledJob" => Some(SourceAsset {
                primary_path: object_path.join("Ext").join("Schedule.xml"),
                kind: SourceAssetKind::Schedule,
            }),
            "XDTOPackage" => ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                .route(
                    "XDTOPackage",
                    ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::Package,
                )
                .map(|route| SourceAsset {
                    primary_path: object_path.join(route.relative_path()),
                    kind: SourceAssetKind::InflatedBinary,
                }),
            "Style" => Some(SourceAsset {
                primary_path: object_path.join("Ext").join("Style.xml"),
                kind: SourceAssetKind::StyleBody,
            }),
            "WSReference" => Some(SourceAsset {
                primary_path: object_path.join("Ext").join("WSDefinition.xml"),
                kind: SourceAssetKind::WsDefinition,
            }),
            _ => None,
        };
        let asset = asset.or_else(|| {
            ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                .route(
                    kind,
                    ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::InterfaceBody,
                )
                .map(|route| SourceAsset {
                    primary_path: object_path.join(route.relative_path()),
                    kind: SourceAssetKind::InflatedBinary,
                })
        });
        if let Some(asset) = asset {
            assets.push((body_id, asset));
        }
    }

    let command_mapped_ids = assets
        .iter()
        .map(|(body_id, _)| body_id.clone())
        .chain(misses.keys().cloned())
        .collect::<BTreeSet<_>>();
    for suffix in ["0", "1"] {
        let body_id = format!("{uuid}.{suffix}");
        if command_mapped_ids.contains(&body_id) {
            continue;
        }
        let is_command_relation = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
            .route_by_suffix(kind, suffix)
            .is_some_and(|route| {
                route.role() == ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::CommandInterface
            });
        if !is_command_relation || !file_names.contains(body_id.as_str()) {
            continue;
        }
        let decoded = rows_by_file_name
            .get(body_id.as_str())
            .and_then(|row| row.binary_bytes().ok())
            .and_then(|bytes| parse_command_interface_blob(&bytes, command_refs, metadata_refs));
        match decoded {
            // Mirrors the identical `CommandInterface::is_empty` check in
            // `source_asset_paths_with_indexes`'s Configuration-root loop: a
            // decoded-but-entirely-empty command interface is a record the
            // platform tracks by identity without ever rendering a file for.
            // Six ERP UH nested subsystems (e.g.
            // `Subsystems/ГосИС/Subsystems/ЗЕРНО`) decode their own
            // `.0`/`.1` command interface to zero sections and stay absent
            // from the native export tree.
            Some(interface) if !interface.is_empty() => {
                let route =
                    ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                        .route_by_suffix(kind, suffix)?;
                assets.push((
                    body_id,
                    SourceAsset {
                        primary_path: object_path.join(route.relative_path()),
                        kind: SourceAssetKind::CommandInterface,
                    },
                ));
            }
            Some(_) => {
                misses.insert(body_id, COMMAND_INTERFACE_EMPTY_MISS.to_string());
            }
            None => {
                misses.insert(body_id, COMMAND_INTERFACE_DECODER_MISS.to_string());
            }
        }
    }

    let preferred_help_body_id = preferred_help_body_id(kind, uuid);
    let mapped_ids = assets
        .iter()
        .map(|(body_id, _)| body_id.clone())
        .chain(misses.keys().cloned())
        .collect::<BTreeSet<_>>();
    // `rows_by_file_name` is keyed by `"<owner-uuid>.<suffix>"`, so every row
    // owned by this object lives in the exact lexicographic range
    // `[uuid+".", uuid+"/")` -- `.` (0x2E) and `/` (0x2F) are adjacent bytes,
    // so this range is tight: it holds precisely the keys whose owner prefix
    // equals `uuid`, nothing more and nothing less. Scanning that range
    // instead of the whole corpus turns an O(rows-per-object) owner lookup
    // into O(log rows), which matters here because this function runs once
    // per metadata object -- a full scan per object made the caller
    // quadratic in corpus size. The `row_id.owner() != uuid` check below is
    // kept as a defensive no-op so behavior is unchanged even if that
    // assumption is ever wrong for some key.
    let owner_range_start = format!("{uuid}.");
    let owner_range_end = format!("{uuid}/");
    for (body_id, body_row) in
        rows_by_file_name.range(owner_range_start.as_str()..owner_range_end.as_str())
    {
        let Ok(row_id) = ConfigRowId::parse(body_id) else {
            continue;
        };
        if row_id.owner() != uuid || mapped_ids.contains(*body_id) {
            continue;
        }
        let is_preferred_help = *body_id == preferred_help_body_id;
        let help_parsed = body_row
            .binary_bytes()
            .ok()
            .is_some_and(|help_bytes| parse_help_blob_pages(&help_bytes).is_some());
        if help_parsed {
            if rows_by_file_name.contains_key(preferred_help_body_id.as_str())
                && *body_id != preferred_help_body_id
            {
                continue;
            }
            assets.push((
                (*body_id).to_string(),
                SourceAsset {
                    primary_path: object_path.join(
                        ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                            .help_relative_path(),
                    ),
                    kind: SourceAssetKind::Help,
                },
            ));
            continue;
        }
        if let Some(model) = predefined_data_source_model(kind)
            && Some(row_id.suffix_component()) == predefined_data_suffix(kind)
        {
            let decoded = body_row
                .binary_bytes()
                .ok()
                .and_then(|bytes| parse_predefined_data_blob_with_model(&bytes, type_index, model));
            match decoded {
                Some(_) => {
                    let route = predefined_data_route(kind)?;
                    assets.push((
                        (*body_id).to_string(),
                        SourceAsset {
                            primary_path: object_path.join(route.relative_path()),
                            kind: SourceAssetKind::PredefinedData {
                                model,
                                owner_uuid: row_id.owner().to_string(),
                            },
                        },
                    ));
                }
                None => {
                    misses.insert(
                        (*body_id).to_string(),
                        PREDEFINED_DATA_DECODER_MISS.to_string(),
                    );
                }
            }
        } else if is_preferred_help {
            misses.insert((*body_id).to_string(), HELP_DISCOVERY_MISS.to_owned());
        }
    }

    Some(SourceAssetDiscovery { assets, misses })
}

pub(super) fn additional_indexes_body_suffix(kind: &str) -> Option<&'static str> {
    ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .additional_indexes_suffix(kind)
}

pub(super) fn preferred_help_body_id(kind: &str, uuid: &str) -> String {
    let suffix = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .help_suffix(kind)
        .expect("source-asset registry defines the help suffix policy")
        .trim_start_matches('.');
    format!("{uuid}.{suffix}")
}

/// The members of one `WSReference` body container, split by the role their
/// stored names give them.
pub(super) struct WsReferenceDefinitionMembers {
    /// The WSDL member, already carrying the UTF-8 BOM the platform writes.
    pub(super) definition: Vec<u8>,
    /// Every other member, under the exact name the container stores.
    pub(super) imports: Vec<(String, Vec<u8>)>,
}

/// Attribute values the XML Schema vocabulary spells as exactly one QName.
///
/// `memberTypes` is deliberately absent: it is a whitespace-separated *list* of
/// QNames, and nothing in the stand exercises it, so it is left alone rather
/// than rewritten by a reader that has never seen one.
const WS_DEFINITION_QNAME_ATTRIBUTES: [&str; 5] =
    ["type", "base", "ref", "itemType", "substitutionGroup"];

/// One start tag of a WSDL document, as its own bytes describe it.
struct WsDefinitionTag<'a> {
    name: &'a str,
    closing: bool,
    self_closing: bool,
    /// `(name, value, value byte range)` in document order.
    attributes: Vec<(&'a str, &'a str, std::ops::Range<usize>)>,
    /// Byte offset just past the tag's `>`.
    end: usize,
}

/// Rewrites the prefix of every QName inside `<types>` that names the
/// definition's own target namespace to the last prefix in scope bound to that
/// namespace, and touches nothing else. `None` means the document says nothing
/// to change - or says something this reader cannot spell - and the stored
/// bytes stand.
///
/// A `WSReference` body's WSDL member is otherwise the platform's own export
/// byte for byte; this is the single divergence the stand shows. Evidence (all
/// five `Ext/WSDefinition.xml` the stand publishes, across ERP УХ 3.2.12.6 and
/// 1С:УТ 11.5.27.75): inside `<types>` the platform writes 13 QNames that name
/// the definition's target namespace and spells every one of them with the
/// namespace's *other*, later-declared prefix - never `tns` - while outside
/// `<types>` it writes 881 QNames on that same namespace and spells every one
/// of them `tns`. Zero counterexamples either way. Four of the five members are
/// stored exactly as the platform publishes them, and this pass is a no-op on
/// all four; the fifth, ERP УХ's
/// `WSReferences/WSИнформацияПоРынкуЦенныхБумагЦБ`, stores a single
/// `type="tns:ArrayOfString"` inside its schema where the platform publishes
/// `type="xsd1:ArrayOfString"`, and this pass rewrites exactly that attribute.
pub(super) fn normalize_ws_definition_own_namespace_prefixes(wsdl: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(wsdl).ok()?;
    // Namespace declarations per open element, in declaration order.
    let mut scopes: Vec<Vec<(&str, &str)>> = vec![Vec::new()];
    let mut target_namespace: Option<&str> = None;
    let mut types_depth: Option<usize> = None;
    let mut depth = 0usize;
    let mut edits: Vec<(std::ops::Range<usize>, &str)> = Vec::new();
    let mut at = 0usize;
    while let Some(offset) = text.get(at..)?.find('<') {
        let start = at + offset;
        let rest = text.get(start..)?;
        if let Some(skip) = ws_definition_skipped_markup_end(rest) {
            at = start + skip;
            continue;
        }
        let tag = parse_ws_definition_tag(text, start)?;
        at = tag.end;
        if tag.closing {
            depth = depth.checked_sub(1)?;
            if types_depth.is_some_and(|types| depth <= types) {
                types_depth = None;
            }
            if scopes.len() > 1 {
                scopes.pop();
            }
            continue;
        }
        let mut declarations = Vec::new();
        for (name, value, _) in &tag.attributes {
            if let Some(prefix) = name.strip_prefix("xmlns:") {
                declarations.push((prefix, *value));
            }
        }
        let local_name = tag.name.rsplit(':').next()?;
        if depth == 0 && local_name == "definitions" {
            target_namespace = tag
                .attributes
                .iter()
                .find(|(name, _, _)| *name == "targetNamespace")
                .map(|(_, value, _)| *value);
        }
        if local_name == "types" && types_depth.is_none() {
            types_depth = Some(depth);
        }
        if types_depth.is_some()
            && let Some(target) = target_namespace
        {
            let in_scope = scopes
                .iter()
                .flatten()
                .copied()
                .chain(declarations.iter().copied())
                .collect::<Vec<_>>();
            let resolve = |prefix: &str| -> Option<&str> {
                in_scope
                    .iter()
                    .rev()
                    .find(|(declared, _)| *declared == prefix)
                    .map(|(_, uri)| *uri)
            };
            let published_prefix = in_scope
                .iter()
                .rfind(|(prefix, uri)| {
                    *uri == target && !prefix.is_empty() && resolve(prefix) == Some(target)
                })
                .map(|(prefix, _)| *prefix);
            for (name, value, range) in &tag.attributes {
                if !WS_DEFINITION_QNAME_ATTRIBUTES.contains(&name.rsplit(':').next()?) {
                    continue;
                }
                let Some((prefix, _)) = value.split_once(':') else {
                    continue;
                };
                if resolve(prefix) != Some(target) {
                    continue;
                }
                let Some(published) = published_prefix.filter(|published| *published != prefix)
                else {
                    continue;
                };
                edits.push((range.start..range.start + prefix.len(), published));
            }
        }
        if !tag.self_closing {
            scopes.push(declarations);
            depth += 1;
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(wsdl.len() + edits.len());
    let mut copied = 0usize;
    for (range, published) in edits {
        out.extend_from_slice(text.get(copied..range.start)?.as_bytes());
        out.extend_from_slice(published.as_bytes());
        copied = range.end;
    }
    out.extend_from_slice(text.get(copied..)?.as_bytes());
    Some(out)
}

/// The length of the markup at `rest` that carries no start tag - a processing
/// instruction, a comment, a CDATA section or a declaration - or `None` when
/// `rest` opens an element.
#[expect(clippy::manual_strip, reason = "moved verbatim in #559; cleanup later")]
fn ws_definition_skipped_markup_end(rest: &str) -> Option<usize> {
    for (open, close) in [
        ("<!--", "-->"),
        ("<![CDATA[", "]]>"),
        ("<?", "?>"),
        ("<!", ">"),
    ] {
        if rest.starts_with(open) {
            return rest[open.len()..]
                .find(close)
                .map(|at| open.len() + at + close.len());
        }
    }
    None
}

/// Reads one tag starting at `start`, with attribute values located by their
/// own byte ranges. `None` refuses anything this reader cannot spell.
fn parse_ws_definition_tag(text: &str, start: usize) -> Option<WsDefinitionTag<'_>> {
    let bytes = text.as_bytes();
    let mut at = start + 1;
    let closing = bytes.get(at) == Some(&b'/');
    if closing {
        at += 1;
    }
    let name_start = at;
    while bytes
        .get(at)
        .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'>' && *byte != b'/')
    {
        at += 1;
    }
    let name = text.get(name_start..at)?;
    if name.is_empty() {
        return None;
    }
    let mut attributes = Vec::new();
    let mut self_closing = false;
    loop {
        while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
            at += 1;
        }
        match bytes.get(at)? {
            b'>' => {
                at += 1;
                break;
            }
            b'/' => {
                self_closing = true;
                at += 1;
                if bytes.get(at)? != &b'>' {
                    return None;
                }
                at += 1;
                break;
            }
            _ => {}
        }
        let attribute_start = at;
        while bytes
            .get(at)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'=')
        {
            at += 1;
        }
        let attribute = text.get(attribute_start..at)?;
        if attribute.is_empty() {
            return None;
        }
        while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
            at += 1;
        }
        if bytes.get(at)? != &b'=' {
            return None;
        }
        at += 1;
        while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
            at += 1;
        }
        let quote = *bytes.get(at)?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        at += 1;
        let value_start = at;
        while bytes.get(at).is_some_and(|byte| *byte != quote) {
            at += 1;
        }
        let value = text.get(value_start..at)?;
        attributes.push((attribute, value, value_start..at));
        at += 1;
    }
    Some(WsDefinitionTag {
        name,
        closing,
        self_closing,
        attributes,
        end: at,
    })
}

/// Splits a `WSReference` body into the WSDL member and its sibling imports.
///
/// The body is a Format15 container, not a bare XML blob: its member names are
/// authoritative, so this reads the declared table of contents instead of
/// scanning the payload for a `<?xml` marker. Exactly one member must carry
/// the `.wsdl` extension -- that member becomes `Ext/WSDefinition.xml`; any
/// other member keeps its own name. A container that does not name exactly one
/// WSDL member is refused rather than guessed at.
pub(super) fn ws_reference_definition_members(
    inflated: &[u8],
) -> Result<WsReferenceDefinitionMembers> {
    let elements = crate::v8_container::parse_v8_container(inflated)?;
    let mut definition = None;
    let mut imports = Vec::new();
    for element in elements {
        if Path::new(&element.name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(std::ffi::OsStr::new("wsdl")))
        {
            if definition.is_some() {
                bail!(
                    "web service definition container names more than one WSDL member \
                     (second is `{}`)",
                    element.name
                );
            }
            let member = normalize_ws_definition_own_namespace_prefixes(&element.data)
                .unwrap_or(element.data);
            let mut content = Vec::with_capacity(3 + member.len());
            content.extend_from_slice(b"\xEF\xBB\xBF");
            content.extend_from_slice(&member);
            definition = Some(content);
            continue;
        }
        if Path::new(&element.name).file_name() != Some(std::ffi::OsStr::new(&element.name)) {
            bail!(
                "web service definition container member `{}` is not a plain file name",
                element.name
            );
        }
        imports.push((element.name, element.data));
    }
    let definition = definition
        .ok_or_else(|| anyhow!("web service definition container names no WSDL member"))?;
    Ok(WsReferenceDefinitionMembers {
        definition,
        imports,
    })
}

#[doc(hidden)]
pub fn write_source_xml_file(
    path: &Path,
    xml: impl AsRef<[u8]>,
    source_version: InfobaseConfigSourceVersion,
) -> Result<()> {
    fs::write(path, source_xml_file_bytes(xml, source_version))
        .with_context(|| format!("failed to write {}", path.display()))
}

/// The bytes a source XML file gets: the dialect's version attribute, and on
/// 2.21 the palette namespace beside every style one.
pub(crate) fn source_xml_file_bytes(
    xml: impl AsRef<[u8]>,
    source_version: InfobaseConfigSourceVersion,
) -> Vec<u8> {
    let adapter = MssqlLegacyAdapter::from_legacy_selector(source_version);
    let mut normalized =
        normalize_legacy_source_asset_xml_version_bytes(xml.as_ref(), adapter.xml_dialect());
    if source_version != InfobaseConfigSourceVersion::V2_20 {
        normalized = declare_palette_namespace_beside_style(normalized);
    }
    self_close_empty_languages(normalized)
}

const EMPTY_LANGUAGE_PAIR: &[u8] = b"<v8:lang></v8:lang>";

/// The platform writes an empty language as `<v8:lang/>` and never as a
/// start/end pair (not once across the 8.3.27.2214 and 8.5 corpora; ИТК
/// common module and common picture synonyms carry it), while several
/// writers here format whatever language they hold between the tags.
fn self_close_empty_languages(xml: Vec<u8>) -> Vec<u8> {
    if !xml
        .windows(EMPTY_LANGUAGE_PAIR.len())
        .any(|window| window == EMPTY_LANGUAGE_PAIR)
    {
        return xml;
    }
    let mut out = Vec::with_capacity(xml.len());
    let mut rest = xml.as_slice();
    while let Some(at) = rest
        .windows(EMPTY_LANGUAGE_PAIR.len())
        .position(|window| window == EMPTY_LANGUAGE_PAIR)
    {
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(b"<v8:lang/>");
        rest = &rest[at + EMPTY_LANGUAGE_PAIR.len()..];
    }
    out.extend_from_slice(rest);
    out
}

// The 2.21 palette namespace rule is the `ibcmd-1c-text` crate's, which the
// 2.21 form loader reads too; the root reaches it by this path.
pub(crate) use ibcmd_1c_text::declare_palette_namespace_beside_style;

/// Preserves historical MSSQL source-asset output behavior only.
///
/// Replacing a root `version` attribute is not a dialect migration. Keeping
/// this helper inside the legacy source-assets module prevents the future XCF
/// adapter from treating the compatibility rewrite as a general conversion.
pub(super) fn normalize_legacy_source_asset_xml_version_bytes(
    bytes: &[u8],
    xml_dialect: &ibcmd_core::version::XmlDialect,
) -> Vec<u8> {
    if xml_dialect.as_version().components() == [2, 22] {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return bytes.to_vec();
        };
        for source in [r#"version="2.20""#, r#"version="2.21""#] {
            if text.contains(source) {
                return text.replacen(source, r#"version="2.22""#, 1).into_bytes();
            }
        }
        return bytes.to_vec();
    }
    let from = match xml_dialect.to_string().as_str() {
        "2.20" => "version=\"2.21\"",
        "2.21" => "version=\"2.20\"",
        _ => return bytes.to_vec(),
    };
    let to = format!("version=\"{xml_dialect}\"");
    let Ok(text) = std::str::from_utf8(bytes) else {
        return bytes.to_vec();
    };
    if text.contains(from) {
        text.replace(from, &to).into_bytes()
    } else {
        bytes.to_vec()
    }
}

pub(super) fn is_xml_path(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()) == Some("xml")
}

// Streamed discovery can have only a header, especially for role rights.
// Use the registry to narrow the read, then let normal discovery decide.
pub(super) fn reference_asset_files(
    files: &BTreeSet<String>,
    assets: &BTreeMap<String, SourceAsset>,
    owners: &BTreeMap<String, BodyOwnerSourceReference>,
    configuration_groups: &BTreeSet<String>,
) -> BTreeSet<String> {
    let registry = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry;
    let candidate = |name: &str| {
        if let Some(asset) = assets.get(name) {
            return matches!(
                asset.kind,
                SourceAssetKind::RoleRights
                    | SourceAssetKind::CommandInterface
                    | SourceAssetKind::ExchangePlanContent
            );
        }
        let Ok(row) = ConfigRowId::parse(name) else {
            return false;
        };
        let has_references = |kind: &str| {
            registry
                .route_by_suffix(kind, row.suffix_component())
                .is_some_and(|route| {
                    matches!(
                        route.role(),
                        SourceAssetRole::Rights
                            | SourceAssetRole::CommandInterface
                            | SourceAssetRole::MainSectionCommandInterface
                    )
                })
        };
        (configuration_groups.contains(row.owner()) && has_references("Configuration"))
            || owners
                .get(row.owner())
                .is_some_and(|owner| has_references(&owner.kind))
    };
    files
        .iter()
        .filter(|name| candidate(name))
        .cloned()
        .collect()
}

impl DumpRowContext<'_> {
    pub(super) fn validate_asset_references(
        &self,
        file_name: &str,
        bytes: &[u8],
        continue_on_row_error: bool,
    ) -> Result<()> {
        let dynamic;
        let asset = match self.source_assets.get(file_name) {
            Some(asset) => asset,
            None => {
                dynamic = dynamic_source_asset(self, file_name, bytes);
                let Some(asset) = dynamic.as_ref() else {
                    return Ok(());
                };
                asset
            }
        };
        let check = |names| -> Result<()> {
            let mut references = super::AssetReferences::new(names);
            match asset.kind {
                SourceAssetKind::RoleRights => {
                    asset.role_rights(self, bytes, &mut references)?;
                }
                SourceAssetKind::CommandInterface => {
                    asset.command_interface(self, bytes, names)?;
                }
                SourceAssetKind::ExchangePlanContent => {
                    asset.exchange_content(self, bytes, &mut references)?;
                }
                _ => {}
            }
            Ok(())
        };
        // A best-effort export reports malformed rows individually. Keep
        // that policy only when the same parser fails without a name index.
        if let Err(error) = check(Some(self.asset_names))
            && (!continue_on_row_error || check(None).is_ok())
        {
            return Err(error);
        }
        Ok(())
    }
}

impl SourceAsset {
    fn role_rights(
        &self,
        context: &DumpRowContext<'_>,
        bytes: &[u8],
        references: &mut super::AssetReferences<'_>,
    ) -> Result<super::RoleRights> {
        super::parse_role_rights_for_export(
            bytes,
            context.role_rights_object_refs,
            context.field_refs,
            references,
        )
        .with_context(|| {
            format!(
                "failed to extract role rights from source asset {}",
                self.primary_path.display()
            )
        })
    }

    fn command_interface(
        &self,
        context: &DumpRowContext<'_>,
        bytes: &[u8],
        names: Option<&NameIndex>,
    ) -> Result<super::CommandInterface> {
        parse_command_interface_blob_with_subsystem_refs(
            bytes,
            context.command_refs,
            context.metadata_refs,
            context.subsystem_refs,
            names,
        )
        .with_context(|| {
            format!(
                "failed to extract command interface from source asset {}",
                self.primary_path.display()
            )
        })
    }

    fn exchange_content(
        &self,
        context: &DumpRowContext<'_>,
        bytes: &[u8],
        references: &mut super::AssetReferences<'_>,
    ) -> Result<Vec<super::ExchangePlanContentItem>> {
        let extension_context = super::extension::active();
        let base = extension_context
            .as_ref()
            .and_then(|context| context.base_indexes());
        parse_exchange_plan_content_blob(
            bytes,
            context.object_refs,
            context.type_index,
            context.metadata_order,
            base,
            references,
        )
        .with_context(|| {
            format!(
                "failed to extract exchange plan content from source asset {}",
                self.primary_path.display()
            )
        })
    }
}

pub(super) fn write_source_asset(
    context: &DumpRowContext<'_>,
    file_name: &str,
    asset: &SourceAsset,
    bytes: &[u8],
    parsed_form_body: Option<&ParsedFormBodyBlob>,
    timings: &mut MssqlDumpTimingReport,
) -> Result<WrittenSourceAsset> {
    match write_source_asset_inner(context, file_name, asset, bytes, parsed_form_body, timings) {
        Ok(written) => Ok(written),
        Err(error) => {
            // A classified refusal is reportable: the diagnostic export records
            // it and keeps traversing instead of losing every later row.
            if context.collect_all_source_asset_diagnostics
                && let Some(refusal) = error
                    .chain()
                    .find_map(|cause| cause.downcast_ref::<SourceAssetRefusal>())
                    .filter(|refusal| is_collectible_source_refusal(refusal.class()))
            {
                // The report keeps the code; the detail goes to the
                // diagnostic run's own log.
                eprintln!(
                    "source asset {} refused: {refusal}",
                    asset.primary_path.display()
                );
                return Ok(WrittenSourceAsset::TypedRejectionNotEmitted {
                    primary_path: asset.primary_path.clone(),
                    family: source_asset_family_token(&asset.kind),
                    code: refusal.code(),
                    classification: refusal.class().as_str(),
                    raw_length: bytes.len(),
                    raw_sha256: raw_body_sha256(bytes),
                });
            }
            Err(error)
        }
    }
}

fn write_source_asset_inner(
    context: &DumpRowContext<'_>,
    file_name: &str,
    asset: &SourceAsset,
    bytes: &[u8],
    parsed_form_body: Option<&ParsedFormBodyBlob>,
    timings: &mut MssqlDumpTimingReport,
) -> Result<WrittenSourceAsset> {
    let output_dir = context.output_dir;
    let mut diagnostics = Vec::new();
    let mut opaque_not_emitted = false;
    let mut references = super::AssetReferences::new(Some(context.asset_names));
    match &asset.kind {
        SourceAssetKind::ExtPicture => {
            let picture = extract_ext_picture(bytes).with_context(|| {
                format!(
                    "failed to extract picture from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let xml_path = output_dir.join(&asset.primary_path);
            if let Some(parent) = xml_path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }

            let picture_dir = output_dir.join(asset.primary_path.with_extension(""));
            context
                .output
                .create_dir_all(&picture_dir)
                .with_context(|| format!("failed to create {}", picture_dir.display()))?;
            let picture_file_name = ext_picture_file_name(&picture.content);
            let picture_path = picture_dir.join(picture_file_name);
            context
                .output
                .write(&picture_path, &picture.content)
                .with_context(|| format!("failed to write {}", picture_path.display()))?;
            context.output.write_xml(
                &xml_path,
                format_ext_picture_xml(
                    picture_file_name,
                    picture.transparent_pixel,
                    context.source_version,
                ),
                context.source_version,
            )?;
        }
        SourceAssetKind::Schedule => {
            let xml = extract_schedule_xml(bytes).with_context(|| {
                format!(
                    "failed to extract schedule from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write_xml(&path, xml, context.source_version)?;
        }
        SourceAssetKind::StandaloneContent => {
            let xml = extract_standalone_content_xml(bytes, context.standalone_refs).with_context(
                || {
                    format!(
                        "failed to extract standalone content from source asset {}",
                        asset.primary_path.display()
                    )
                },
            )?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write_xml(&path, xml, context.source_version)?;
        }
        SourceAssetKind::StyleBody => {
            let xml = extract_style_body_with_model(
                bytes,
                context.object_refs,
                context.configuration_root_child_order,
                context.source_version,
                context.model_export,
            )
            .with_context(|| {
                format!(
                    "failed to extract style body from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write_xml(&path, xml, context.source_version)?;
        }
        SourceAssetKind::Form {
            owner_reference,
            header_revision,
        } => {
            let form_xml_started = Instant::now();
            let owned_body;
            let body = if let Some(body) = parsed_form_body {
                body
            } else {
                owned_body = parse_form_body_blob(bytes).with_context(|| {
                    format!(
                        "failed to parse form body from source asset {}",
                        asset.primary_path.display()
                    )
                })?;
                &owned_body
            };
            // A platform 8.5 body is read through its 8.3.27 down-conversion;
            // what its appended members say is applied to the written XML.
            let original_body = body;
            let converted_8_5_1;
            let mut facts_8_5_1 = None;
            let body = if super::form::layout_8_5_1::is_form_body_8_5_1(body) {
                let (converted, facts) =
                    super::form::layout_8_5_1::down_convert_form_body_8_5_1(body)
                        .map_err(|error| {
                            anyhow::Error::new(SourceAssetRefusal::new(
                                "source.form.layout-8-5-1",
                                MetadataSourceFailureClass::Unsupported,
                                format!("{error:#}"),
                            ))
                        })
                        .with_context(|| {
                            format!(
                                "failed to down-convert 8.5 form body of source asset {}",
                                asset.primary_path.display()
                            )
                        })?;
                converted_8_5_1 = converted;
                facts_8_5_1 = Some(facts);
                &converted_8_5_1
            } else {
                body
            };
            let adapter = MssqlLegacyAdapter::from_legacy_selector(context.source_version);
            let dcs_target_profile =
                ProfileId::parse(&format!("xml-{}", context.source_version.as_str()))
                    .expect("legacy source-version profiles are valid");
            let extension = super::extension::active();
            let adopted_header = extension.as_ref().and_then(|extension| {
                file_name
                    .strip_suffix(".0")
                    .and_then(|uuid| extension.adopted(uuid))
            });
            let binding_source = adopted_header.and_then(|header| {
                let base = extension.as_ref()?.base_indexes()?;
                let uuid = header.extended_object.as_ref().unwrap_or(&header.uuid);
                let path = base.form_sources.get(uuid)?;
                let source_root = base.main_source_root.as_ref()?;
                Some((path, source_root, &base.type_index))
            });
            let inherited_bindings = binding_source
                .map(|(path, source_root, _)| {
                    let bytes = std::fs::read(path).with_context(|| {
                        format!("failed to read main form declarations {}", path.display())
                    })?;
                    let source =
                        ibcmd_metadata_blob::MetadataSourceContext::new(source_root.clone());
                    ibcmd_form_writer::inherited_form_binding_records(&bytes, &source)
                })
                .transpose()?;
            let form_context = FormParseContext::new(
                context.type_index,
                context.type_index_collisions,
                context.dcs_type_index,
                context.form_object_refs,
                context.field_type_refs,
                context.information_register_field_refs,
                context.information_register_master_dimensions,
                owner_reference.as_deref(),
                super::form_body_entry::active_form_extension_export(),
            )
            .with_stored_header_revision(*header_revision)
            .with_form_reference_index(context.role_rights_object_refs)
            .with_foreign_types(context.foreign_type_ids)
            .with_metadata_command_refs(context.metadata_refs)
            .with_metadata_command_facts(context.metadata_command_facts)
            .with_metadata_field_declarations(context.metadata_field_declarations)
            .with_object_ref_index(context.form_object_ref_index)
            .with_dcs_profiles(adapter.provider_id().clone(), dcs_target_profile)
            .with_dcs_schema_namespace(context.forms_declare_dcs_schema_namespace)
            .with_form_compatibility(context.form_compatibility)
            .with_inherited_bindings(
                inherited_bindings.as_ref(),
                binding_source.map(|(_, _, types)| types),
            );
            // What the writer spells for an adopted form beyond its body: the
            // call types of its handlers and its base form, itself written by
            // the same writer in the same dialect.
            // An extension's form of an adopted object (`<uuid>.0`) is
            // adopted whether or not it keeps a base form record.
            let (adoption_body, export_8_5) = super::form_extension::form_export_layout(
                context.source_version,
                original_body,
                body,
            );
            let adoption = super::form_extension::form_adoption(
                adoption_body,
                &form_context,
                context.source_version,
                context.object_refs,
                adopted_header.is_some(),
            )
            .with_context(|| {
                format!(
                    "failed to write the base form of source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let mut item_assets_8_5_1 = Vec::new();
            let extraction = extract_form_body_xml_for_dialect(
                body,
                &form_context,
                adoption.as_ref(),
                Some(timings),
                |xml| -> Result<String> {
                    let (xml, assets) = match &facts_8_5_1 {
                        _ if !export_8_5 => (xml, Vec::new()),
                        Some(facts) => super::form::apply_form_facts_8_5_1_for_export(
                            xml,
                            facts,
                            context.object_refs,
                            adoption.as_ref(),
                            context.source_version,
                        )
                            .map_err(|error| {
                                anyhow::Error::new(SourceAssetRefusal::new(
                                    "source.form.facts-8-5-1",
                                    MetadataSourceFailureClass::Unsupported,
                                    format!("{error:#}"),
                                ))
                            })
                            .with_context(|| {
                                format!(
                                    "failed to apply 8.5 form facts to source asset {}",
                                    asset.primary_path.display()
                                )
                            })?,
                        None => (
                            super::form::upgrade_legacy_form(&xml, context.source_version)
                                .map_err(|error| {
                                    anyhow::Error::new(SourceAssetRefusal::new(
                                        if context.source_version == InfobaseConfigSourceVersion::V2_22 {
                                            "source.form.xml-2-22-upgrade"
                                        } else {
                                            "source.form.xml-2-21-upgrade"
                                        },
                                        MetadataSourceFailureClass::Unsupported,
                                        format!("{error:#}"),
                                    ))
                                })
                                .with_context(|| {
                                    format!(
                                        "failed to upgrade the 8.3.27 form body of source asset {} to {}",
                                        asset.primary_path.display(), context.source_version.as_str()
                                    )
                                })?,
                            Vec::new(),
                        ),
                    };
                    item_assets_8_5_1 = assets;
                    Ok(xml)
                },
            )?
            .with_context(|| {
                format!(
                    "failed to extract form xml from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            match extraction {
                DetailedFormBodyExtraction::Emitted {
                    xml,
                    diagnostics: extraction_diagnostics,
                } => {
                    if let (Some(adoption), Some(extension)) = (&adoption, &extension)
                        && adoption.base_form.is_none()
                        && let Err(error) = super::extension::form::check_call_types(&xml, adoption)
                    {
                        // Check while the model is available. The extension pass
                        // fails the entry and removes all its recorded outputs.
                        extension.note_form_event_error(file_name, format!("{error:#}"));
                    }
                    diagnostics = extraction_diagnostics;
                    let form_write_started = Instant::now();
                    let path = output_dir.join(&asset.primary_path);
                    if let Some(parent) = path.parent() {
                        context
                            .output
                            .create_dir_all(parent)
                            .with_context(|| format!("failed to create {}", parent.display()))?;
                    }
                    context
                        .output
                        .write_xml(&path, xml, context.source_version)?;
                    timings.source_asset_form_write_cpu_ms += elapsed_ms(form_write_started);

                    let form_items_started = Instant::now();
                    // An 8.5 body's item records carry 8.5 revisions the
                    // picture-owner scan does not know; its down-converted
                    // layout names the same owners in the 8.3.27 shape.
                    let item_assets = if facts_8_5_1.is_some() {
                        let mut text = body.layout.clone();
                        for block in &body.trailing {
                            text.push_str(block);
                        }
                        let mut assets = extract_form_item_assets_from_text(&text);
                        assets.extend(item_assets_8_5_1);
                        dedup_form_item_assets(assets)
                    } else {
                        extract_form_item_assets(bytes)
                    };
                    for item_asset in item_assets {
                        let item_path = output_dir
                            .join(asset.primary_path.with_extension(""))
                            .join("Items")
                            .join(sanitize_source_path_segment(&item_asset.item_name))
                            .join(&item_asset.file_name);
                        if let Some(parent) = item_path.parent() {
                            context.output.create_dir_all(parent).with_context(|| {
                                format!("failed to create {}", parent.display())
                            })?;
                        }
                        context
                            .output
                            .write(&item_path, &item_asset.content)
                            .with_context(|| format!("failed to write {}", item_path.display()))?;
                    }
                    timings.source_asset_form_items_cpu_ms += elapsed_ms(form_items_started);
                }
                DetailedFormBodyExtraction::OpaqueNotEmitted {
                    diagnostics: extraction_diagnostics,
                } => {
                    debug_assert!(!extraction_diagnostics.is_empty());
                    diagnostics = extraction_diagnostics;
                    opaque_not_emitted = true;
                }
                DetailedFormBodyExtraction::Rejected {
                    diagnostics: extraction_diagnostics,
                    error,
                } => {
                    if context.collect_all_source_asset_diagnostics
                        && !extraction_diagnostics.is_empty()
                    {
                        return Ok(WrittenSourceAsset::RejectedNotEmitted {
                            primary_path: asset.primary_path.clone(),
                            diagnostics: extraction_diagnostics,
                        });
                    }
                    if let super::FormSchemaWriteError::UnsupportedChartSettings {
                        attribute,
                        reason,
                    } = &error
                    {
                        bail!(
                            "form source asset {} was rejected: attribute {attribute}, {reason}",
                            asset.primary_path.display()
                        );
                    }
                    let diagnostic_codes = extraction_diagnostics
                        .iter()
                        .map(|diagnostic| diagnostic.code)
                        .collect::<Vec<_>>();
                    bail!(
                        "form source asset {} was rejected: {error:?}; diagnostics={diagnostic_codes:?}",
                        asset.primary_path.display()
                    );
                }
            }
            timings.source_asset_form_xml_cpu_ms += elapsed_ms(form_xml_started);
        }
        SourceAssetKind::Help => {
            let is_template = !asset.primary_path.ends_with(
                ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                    .help_relative_path(),
            );
            let Some(help) = parse_help_blob_inner(bytes, is_template) else {
                // Configuration help is routed before discovery reads the payload.
                if !is_template && empty_help_body(bytes) {
                    return Ok(WrittenSourceAsset::NativeOmission(EMPTY_HELP));
                }
                bail!(
                    "failed to extract help from source asset {}",
                    asset.primary_path.display()
                );
            };
            if help.pages.is_empty() {
                return Ok(WrittenSourceAsset::NativeOmission("EmptyHtmlTemplate"));
            }
            let mut seen_pages = BTreeSet::new();
            for page in &help.pages {
                if !seen_pages.insert(page.file_name.to_lowercase()) {
                    bail!(
                        "duplicate help page output name {} in {}",
                        page.file_name,
                        asset.primary_path.display()
                    );
                }
            }
            let mut seen_files = BTreeSet::new();
            for file in &help.files {
                if !seen_files.insert(file.file_name.to_lowercase()) {
                    bail!(
                        "duplicate help attachment output name {} in {}",
                        file.file_name,
                        asset.primary_path.display()
                    );
                }
            }
            let xml_path = output_dir.join(&asset.primary_path);
            if let Some(parent) = xml_path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }

            let help_dir = output_dir.join(asset.primary_path.with_extension(""));
            context
                .output
                .create_dir_all(&help_dir)
                .with_context(|| format!("failed to create {}", help_dir.display()))?;
            let normalize_html = asset.primary_path.ends_with(
                ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                    .help_relative_path(),
            );
            for page in &help.pages {
                let page_path = help_dir.join(&page.file_name);
                context
                    .output
                    .write(
                        &page_path,
                        render_help_page(
                            &page.content,
                            context.help_refs,
                            &help.files,
                            normalize_html,
                        ),
                    )
                    .with_context(|| format!("failed to write {}", page_path.display()))?;
            }
            if !help.files.is_empty() {
                let files_dir = help_dir.join("_files");
                context
                    .output
                    .create_dir_all(&files_dir)
                    .with_context(|| format!("failed to create {}", files_dir.display()))?;
                for file in &help.files {
                    let file_path = files_dir.join(&file.file_name);
                    context
                        .output
                        .write(&file_path, &file.content)
                        .with_context(|| format!("failed to write {}", file_path.display()))?;
                }
            }
            context.output.write_xml(
                &xml_path,
                format_help_xml(&help.pages),
                context.source_version,
            )?;
        }
        SourceAssetKind::DataCompositionSchema => {
            let body = ibcmd_compiler::compiler::bodies::dcs::decode_compatible_dcs(
                ibcmd_compiler::compiler::bodies::dcs::DcsTemplateKind::Schema,
                bytes,
            )
            .with_context(|| {
                format!(
                    "failed to decode data-composition source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let adapter = MssqlLegacyAdapter::from_legacy_selector(context.source_version);
            let target_profile =
                ProfileId::parse(&format!("xml-{}", context.source_version.as_str()))
                    .expect("legacy source-version profiles are valid");
            let content = match body.layout() {
                ibcmd_compiler::compiler::bodies::dcs::DcsBodyLayout::NativeThreeDocument => {
                    let documents = body.documents();
                    match crate::mssql_dump::dcs::normalize_data_composition_schema_template_documents_with_profiles(
                        &documents,
                        context.dcs_type_index,
                        context.object_refs,
                        adapter.provider_id(),
                        &target_profile,
                    ) {
                        Ok(content) => content,
                        Err(error) => {
                            // The typed step-level reason travels out as this
                            // error's source, so `{error:#}` in the failed-row
                            // ledger names the stage that rejected the template
                            // instead of reporting a bare "failed to normalize",
                            // and the classified refusal stays machine-readable.
                            let refusal = SourceAssetRefusal::new(
                                error.code(),
                                error.class(),
                                format!("{error}"),
                            );
                            return Err(anyhow::Error::new(refusal).context(format!(
                                "failed to normalize native data-composition source asset {}",
                                asset.primary_path.display()
                            )));
                        }
                    }
                }
                ibcmd_compiler::compiler::bodies::dcs::DcsBodyLayout::DirectXml => {
                    body.plaintext().to_vec()
                }
            };
            let content = if context.metadata_field_declarations.english_script() {
                ibcmd_xml::dcs_parameters::with_english_parameter_names(&content)
                    .with_context(|| "failed to write English data-composition parameter names")?
            } else {
                content
            };
            // A schema stored by 8.5 declares the palette namespace on its
            // settings roots; 8.3.27 writes no such declaration (15 templates
            // of one 8.3.27 corpus, `ExchangePlans/ОбменССайтом/Templates/
            // СхемаВыгрузкиЗаказов` among them). Dropped only while nothing
            // in the document uses the `pal:` prefix.
            let (content, picture) = if context.source_version == InfobaseConfigSourceVersion::V2_20
            {
                (
                    ibcmd_xml::palette::strip_unused_palette_namespace(content),
                    None,
                )
            } else {
                // 8.5 names the kind of a settings picture
                // (`dcs_2_21::with_8_5_picture_values`).
                let text = String::from_utf8(content).with_context(|| {
                    format!(
                        "data-composition source asset {} is not UTF-8",
                        asset.primary_path.display()
                    )
                })?;
                let text = super::dcs_2_21::with_8_5_picture_values_for_policy(
                    &text,
                    context.object_refs,
                    context.empty_dcs_picture,
                )
                .with_context(|| {
                    format!(
                        "failed to write the 8.5 picture values of source asset {}",
                        asset.primary_path.display()
                    )
                })?;
                match super::dcs_2_21::extract_absolute_png_values(&text)? {
                    Some((xml, png)) => (xml.into_bytes(), Some(png)),
                    None => (text.into_bytes(), None),
                }
            };
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write_xml(&path, content, context.source_version)?;
            if let Some(png) = picture {
                let directory = path.with_extension("");
                context.output.create_dir_all(&directory)?;
                context
                    .output
                    .write(directory.join(ibcmd_schema::DCS_PICTURE_PNG_FILE), png)?;
            }
        }
        SourceAssetKind::WsDefinition => {
            let inflated = inflate_raw_deflate(bytes).with_context(|| {
                format!(
                    "failed to inflate source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let members = ws_reference_definition_members(&inflated).with_context(|| {
                format!(
                    "failed to read web service definition container for source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            let directory = path
                .parent()
                .ok_or_else(|| {
                    anyhow!(
                        "web service definition asset {} has no parent directory",
                        asset.primary_path.display()
                    )
                })?
                .to_path_buf();
            context
                .output
                .create_dir_all(&directory)
                .with_context(|| format!("failed to create {}", directory.display()))?;
            context
                .output
                .write_xml(&path, members.definition, context.source_version)?;
            // Imported schemas travel inside the very same container as the
            // WSDL and are written out verbatim under their own member names
            // -- no BOM, no dialect rewrite. Census over the whole corpus (five
            // `WSReference` bodies, `uh` + `ut`): four containers carry the
            // single `0.wsdl` member and write only `Ext/WSDefinition.xml`;
            // `uh`'s `WSСборОтчетностиРосстата` carries `0.wsdl` plus
            // `1.xsd`..`4.xsd` and the platform emits all four beside it, each
            // byte-identical to the stored member payload.
            for (member_name, member_bytes) in members.imports {
                let member_path = directory.join(&member_name);
                context
                    .output
                    .write(&member_path, member_bytes)
                    .with_context(|| format!("failed to write {}", member_path.display()))?;
            }
        }
        SourceAssetKind::HomePageWorkArea => {
            let work_area =
                parse_home_page_work_area_blob(bytes, context.form_refs, context.metadata_refs)
                    .with_context(|| {
                        format!(
                            "failed to extract home page work area from source asset {}",
                            asset.primary_path.display()
                        )
                    })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context.output.write_xml(
                &path,
                format_home_page_work_area_xml(&work_area, context.source_version),
                context.source_version,
            )?;
        }
        SourceAssetKind::ClientApplicationInterface => {
            let interface = parse_client_application_interface_blob(bytes).with_context(|| {
                format!(
                    "failed to extract client application interface from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context.output.write_xml(
                &path,
                format_client_application_interface_xml(&interface),
                context.source_version,
            )?;
        }
        SourceAssetKind::AccumulationRegisterAggregates { register_name } => {
            let aggregates =
                parse_accumulation_register_aggregates_blob(bytes).with_context(|| {
                    format!(
                        "failed to parse accumulation register aggregates from source asset {}",
                        asset.primary_path.display()
                    )
                })?;
            let xml = format_accumulation_register_aggregates_xml(
                &aggregates,
                register_name,
                context.field_refs,
            )
            .with_context(|| {
                format!(
                    "failed to format accumulation register aggregates for source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write_xml(&path, xml, context.source_version)?;
        }
        SourceAssetKind::UndeclaredFormType => {
            bail!(
                "form source asset {} declares no form-type discriminator",
                asset.primary_path.display()
            );
        }
        SourceAssetKind::ParentConfigurationFile => {
            // 8.5.1.1150 BSP: inflating the row twice gives the native
            // `БиблиотекаСтандартныхПодсистемДемо.cf`, all 103 199 340 bytes.
            let cf = inflate_raw_deflate(bytes)
                .and_then(|once| inflate_raw_deflate(&once))
                .with_context(|| {
                    format!(
                        "failed to inflate parent configuration {}",
                        asset.primary_path.display()
                    )
                })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write(&path, cf)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
        SourceAssetKind::InflatedBinary | SourceAssetKind::UnresolvedParentList(_) => {
            let inflated = inflate_raw_deflate(bytes).with_context(|| {
                format!(
                    "failed to inflate source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            if is_xml_path(&asset.primary_path) {
                // A document stored by 8.5 (an appearance template, say)
                // declares the palette namespace 8.3.27 never writes:
                // `CommonTemplates/ОформлениеОтчетовБежевый` of one 8.3.27
                // corpus.
                let inflated = if context.source_version == InfobaseConfigSourceVersion::V2_20 {
                    ibcmd_xml::palette::strip_unused_palette_namespace(inflated)
                } else {
                    inflated
                };
                context
                    .output
                    .write_xml(&path, inflated, context.source_version)?;
            } else {
                context
                    .output
                    .write(&path, inflated)
                    .with_context(|| format!("failed to write {}", path.display()))?;
            }
        }
        SourceAssetKind::InflatedBase64OrBinary => {
            let inflated = inflate_raw_deflate(bytes).with_context(|| {
                format!(
                    "failed to inflate source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let content = if let Ok(text) = std::str::from_utf8(&inflated) {
                extract_base64_payload(text)
                    .and_then(decode_base64_mime)
                    .unwrap_or(inflated)
            } else {
                inflated
            };
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            if is_xml_path(&asset.primary_path) {
                // A document stored by 8.5 (an appearance template, say)
                // declares the palette namespace 8.3.27 never writes.
                let content = if context.source_version == InfobaseConfigSourceVersion::V2_20 {
                    ibcmd_xml::palette::strip_unused_palette_namespace(content)
                } else {
                    content
                };
                context
                    .output
                    .write_xml(&path, content, context.source_version)?;
            } else {
                context
                    .output
                    .write(&path, content)
                    .with_context(|| format!("failed to write {}", path.display()))?;
            }
        }
        SourceAssetKind::PredefinedData { model, owner_uuid } => {
            let mut items =
                parse_predefined_data_blob_with_model(bytes, context.type_index, *model)
                    .with_context(|| {
                        format!(
                            "failed to extract predefined data from source asset {}",
                            asset.primary_path.display()
                        )
                    })?;
            // Decoded cleanly to zero predefined items: the platform keeps the
            // row identity without creating `Ext/Predefined.xml`.
            if items.is_empty() {
                return Ok(WrittenSourceAsset::NativeOmission(EMPTY_PREDEFINED_DATA));
            }
            // A stored string code longer than the catalog's `CodeLength` is
            // written cut to that length: ЛИМС КОРП
            // `Catalogs/лимсВидыТрудовыхОтношений` (CodeLength 5) stores
            // `000000002` and `000000001` and the platform writes `00000` for
            // both. `CodeLength` 0 cuts nothing: ERP УХ
            // `Catalogs/ГруппыПользователей` and Монитор `Catalogs/Триггеры`
            // keep `000000001` and `000001` whole.
            use ibcmd_schema::source_asset_storage_facts::PredefinedTextCodePolicy;
            let code_policy = PredefinedTextCodePolicy::for_source_type(model.xsi_type);
            let declared_code_length = match code_policy {
                PredefinedTextCodePolicy::CatalogCodeLength => context
                    .metadata_texts_by_file_name
                    .get(owner_uuid.as_str())
                    .and_then(|row| super::catalog_string_code_length(&row.text, owner_uuid)),
                PredefinedTextCodePolicy::Preserve => None,
            };
            if let Some(length) = code_policy.maximum_text_code_length(declared_code_length) {
                truncate_predefined_text_codes(&mut items, length);
            }
            let chart_names = match model.item_layout {
                PredefinedItemLayout::Account => Some(
                    context
                        .metadata_texts_by_file_name
                        .get(owner_uuid.as_str())
                        .with_context(|| {
                            format!("no metadata text for chart of accounts {owner_uuid}")
                        })
                        .and_then(|row| {
                            chart_of_accounts_predefined_names(
                                &row.text,
                                owner_uuid,
                                context.object_refs,
                            )
                        })
                        .with_context(|| {
                            format!(
                                "failed to read declared names for source asset {}",
                                asset.primary_path.display()
                            )
                        })?,
                ),
                _ => None,
            };
            let xml = format_predefined_data_xml(
                *model,
                &items,
                context
                    .model_export
                    .map(super::model_export::ModelExport::names),
                context.predefined_item_refs,
                chart_names.as_ref(),
            )
            .with_context(|| {
                format!(
                    "failed to serialize predefined data from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write_xml(&path, xml, context.source_version)?;
        }
        SourceAssetKind::RoleRights => {
            let rights = asset.role_rights(context, bytes, &mut references)?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context.output.write_xml(
                &path,
                format_role_rights_xml_for_version(&rights, context.source_version).with_context(
                    || format!("failed to export {}", asset.primary_path.display()),
                )?,
                context.source_version,
            )?;
        }
        SourceAssetKind::CommandInterface => {
            let entries = asset.command_interface(context, bytes, Some(context.asset_names))?;
            // The platform keeps the row identity without creating an XML file.
            if entries.is_empty() {
                return Ok(WrittenSourceAsset::NativeOmission(EMPTY_COMMAND_INTERFACE));
            }
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context.output.write_xml(
                &path,
                format_command_interface_xml(&entries),
                context.source_version,
            )?;
        }
        SourceAssetKind::ExchangePlanContent => {
            let items = asset.exchange_content(context, bytes, &mut references)?;
            let extension = parse_exchange_plan_content_extension(
                bytes,
                context.object_refs,
                context.type_index,
            )
            .with_context(|| {
                format!(
                    "failed to extract the extension's exchange plan content from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context.output.write_xml(
                &path,
                format_exchange_plan_content_xml_with_extension(&items, &extension),
                context.source_version,
            )?;
        }
        SourceAssetKind::AdditionalIndexes { owner } => {
            let inflated = inflate_raw_deflate(bytes).with_context(|| {
                format!(
                    "failed to inflate source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let indexes = super::additional_indexes::parse_additional_indexes(
                &inflated,
                owner,
                context.object_refs,
            )
            .with_context(|| {
                format!(
                    "failed to extract additional indexes from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context.output.write_xml(
                &path,
                super::additional_indexes::format_additional_indexes_xml(&indexes),
                context.source_version,
            )?;
        }
        SourceAssetKind::BusinessProcessFlowchart => {
            let mut flowchart = parse_business_process_flowchart_blob(
                bytes,
                context.object_refs,
                context.metadata_object_refs,
                context.type_index,
                context.type_index_collisions,
                context.source_version,
            )
            .with_context(|| {
                format!(
                    "failed to extract business process flowchart from source asset {}",
                    asset.primary_path.display()
                )
            })?;
            super::order_flowchart_addressing_attributes(
                &mut flowchart,
                context.object_refs,
                context.metadata_texts_by_file_name,
            );
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context.output.write_xml(
                &path,
                format_business_process_flowchart_xml(&flowchart),
                context.source_version,
            )?;
            write_graphical_scheme_pictures(context.output, &path, &flowchart)?;
        }
        SourceAssetKind::TemplateGeographicalSchema => {
            let inflated = inflate_raw_deflate(bytes).with_context(|| {
                format!(
                    "failed to inflate source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            let raw_text = std::str::from_utf8(&inflated).with_context(|| {
                format!(
                    "GeographicalSchema template {} is not valid UTF-8",
                    asset.primary_path.display()
                )
            })?;
            let xml =
                ibcmd_xml::decode_geographical_schema_blob_text(raw_text).with_context(|| {
                    format!(
                        "failed to decode GeographicalSchema template {}",
                        asset.primary_path.display()
                    )
                })?;
            context
                .output
                .write_xml(&path, xml, context.source_version)?;
        }
        SourceAssetKind::TemplateGraphicalScheme => {
            // A standalone `GraphicalSchema` Template body comes in one of
            // two representations: some are already pre-serialized XML
            // after raw-deflate (the `8.3/xcf/scheme` marker `refs::
            // infer_template_type_from_body` checks first), which just
            // needs the same passthrough `InflatedBinary` uses. Others are
            // the platform's brace-tuple grammar -- the exact same one
            // `BusinessProcess.Flowchart`'s `Ext/Flowchart.xml` decodes via
            // `parse_business_process_flowchart_blob` above; see `mod::
            // flowchart_grammar_fields`'s doc comment for how the two
            // classes were told apart on real ERP UH bytes. There is no
            // third option: a body that is neither is a typed failure here,
            // not a silent default -- the defect this asset kind exists to
            // fix (`output-path-collisions-and-module-text-fallback-
            // 20260825.md` section 4) was exactly a silent default in the
            // other direction (misclassified as `TextDocument`).
            let inflated = inflate_raw_deflate(bytes).with_context(|| {
                format!(
                    "failed to inflate source asset {}",
                    asset.primary_path.display()
                )
            })?;
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            let text = std::str::from_utf8(&inflated)
                .ok()
                .map(|text| text.trim_start_matches('\u{feff}').trim_start())
                .filter(|text| looks_like_graphical_scheme_blob_text(text));
            if let Some(text) = text {
                // The 8.5 colour and font tuples a scheme may be stored in
                // (`parse_business_process_flowchart_blob`, same grammar).
                let converted =
                    super::form::layout_8_5_1::down_convert_primitives_8_5_1_text(text).ok();
                let text = converted.as_deref().unwrap_or(text);
                let flowchart = parse_business_process_flowchart_text_with_types(
                    text,
                    context.object_refs,
                    context.metadata_object_refs,
                    context.type_index,
                    context.type_index_collisions,
                )
                .with_context(|| {
                    format!(
                        "failed to extract graphical scheme from source asset {}",
                        asset.primary_path.display()
                    )
                })?;
                context.output.write_xml(
                    &path,
                    format_business_process_flowchart_xml(&flowchart),
                    context.source_version,
                )?;
                write_graphical_scheme_pictures(context.output, &path, &flowchart)?;
            } else {
                context
                    .output
                    .write_xml(&path, inflated, context.source_version)?;
            }
        }
        SourceAssetKind::MoxelSpreadsheet => {
            let xml = extract_moxel_source_asset_xml(
                bytes,
                context.object_refs,
                context.moxel_generated_types,
                context.chart_series_names,
                context.template_font_scale,
                context.source_version,
                &asset.primary_path,
            )?;
            let xml = if context.source_version == InfobaseConfigSourceVersion::V2_20 {
                super::moxel_entry::with_moxel_2_20_color_defaults(
                    super::moxel_entry::with_v85_style_fonts_by_code(xml, context.object_refs),
                )
            } else {
                xml
            };
            let path = output_dir.join(&asset.primary_path);
            if let Some(parent) = path.parent() {
                context
                    .output
                    .create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            context
                .output
                .write_xml(&path, xml, context.source_version)?;
        }
    }

    if let Some(warning) = references.warning(&asset.primary_path) {
        eprintln!("{warning}");
    }
    if opaque_not_emitted {
        Ok(WrittenSourceAsset::OpaqueNotEmitted {
            primary_path: asset.primary_path.clone(),
            diagnostics,
        })
    } else {
        Ok(WrittenSourceAsset::Emitted {
            primary_path: asset.primary_path.clone(),
            diagnostics,
        })
    }
}

/// Publishes the pictures a graphical scheme carries inline. The platform
/// puts each beside the scheme file, under the scheme's own stem:
/// `<stem>/Items/<item name>/Picture.<ext>`. Evidence: ERP УХ
/// `DataProcessors/ВыполнениеМаршрутныхЛистов/Templates/МетодикаББВ/Ext/
/// Template/Items/Декорация11/Picture.png` and the 69 other inline pictures
/// of that corpus.
fn write_graphical_scheme_pictures(
    output: &OutputWriter,
    scheme_path: &Path,
    flowchart: &BusinessProcessFlowchart,
) -> Result<()> {
    let pictures = flowchart.picture_files();
    if pictures.is_empty() {
        return Ok(());
    }
    let stem = scheme_path.with_extension("");
    for (item_name, file_name, data) in pictures {
        if item_name.is_empty() || item_name.contains(['/', '\\']) {
            bail!(
                "graphical scheme item name {item_name:?} cannot name a picture directory beside {}",
                scheme_path.display()
            );
        }
        let directory = stem.join("Items").join(&item_name);
        output
            .create_dir_all(&directory)
            .with_context(|| format!("failed to create {}", directory.display()))?;
        let file = directory.join(&file_name);
        output
            .write(&file, &data)
            .with_context(|| format!("failed to write {}", file.display()))?;
    }
    Ok(())
}

fn extract_moxel_source_asset_xml(
    bytes: &[u8],
    object_refs: &BTreeMap<String, String>,
    generated_types: &BTreeMap<String, String>,
    chart_series_names: MoxelChartSeriesAutomaticName,
    font_scale: AbsoluteFontScale,
    source_version: InfobaseConfigSourceVersion,
    source_path: &Path,
) -> Result<String> {
    super::moxel_entry::extract_for_source_layout(
        bytes,
        object_refs,
        generated_types,
        chart_series_names,
        font_scale,
        source_version == InfobaseConfigSourceVersion::V2_22,
    )
    .with_context(|| {
        format!(
            "failed to extract spreadsheet template from source asset {}",
            source_path.display()
        )
    })
}

#[cfg(test)]
mod mxl_source_asset_tests {
    use super::*;

    #[test]
    fn gantt_step_follows_template_version_independently_of_font_scale() {
        use InfobaseConfigSourceVersion::{V2_20, V2_21, V2_22};
        use ibcmd_compiler_families::compiler::families::native::deflate_bytes;

        let drawing = include_str!(
            "../../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-ganttchart-remainder/raw/dlitelnost-otlozhennogo-obnovleniya-full-drawing-field.txt"
        );
        let header = concat!(
            r#"{8,1,12,{"ru","ru",0,1,"ru","Русский","Русский",0},{128,72},{0},"#,
            r#"1,2,1,0,0,1,0,{16,1,{1,1,{"","Name"}},0},"#,
            "{1,0,00000000-0000-0000-0000-000000000000,1,0,1},2,{512,48},{1,0},"
        );
        let plain = format!("MOXCEL\0\u{8}\0\u{1}\0\u{c}\0\u{feff}{header}{drawing}}}");
        let blob = deflate_bytes(plain.as_bytes()).unwrap();
        for version in [V2_20, V2_21, V2_22] {
            for scale in [
                AbsoluteFontScale::Stored,
                AbsoluteFontScale::PreserveMask,
                AbsoluteFontScale::OmitDefault,
            ] {
                let xml = extract_moxel_source_asset_xml(
                    &blob,
                    &BTreeMap::new(),
                    &BTreeMap::new(),
                    MoxelChartSeriesAutomaticName::Stored,
                    scale,
                    version,
                    Path::new("Templates/Example/Ext/Template.xml"),
                )
                .unwrap();
                assert!(xml.contains("GanttChart"));
                if version == V2_22 {
                    assert!(xml.contains("<d3p1:intervalEditStep>Auto</d3p1:intervalEditStep>"));
                } else {
                    assert!(!xml.contains("intervalEditStep"));
                }
            }
        }
    }

    #[test]
    fn absolute_template_font_scale_follows_origin_and_configuration_mode() {
        use super::super::SourceOrigin::{FullCf, FullInfobase, Infobase, Standalone};
        use super::super::template_font_scale;
        use super::super::tests::configuration_properties_row;
        use InfobaseConfigSourceVersion::{V2_20, V2_21, V2_22};
        use ibcmd_compiler::compiler::bodies::mxl_native::write_native_moxel_body;
        use ibcmd_compiler_families::compiler::families::native::deflate_bytes;

        let source = r#"<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet">
            <columns><size>1</size></columns>
            <rowsItem><index>0</index><row><c><c><f>1</f></c></c></row></rowsItem>
            <font faceName="Arial" height="9" bold="false" italic="false" underline="false" strikeout="false" kind="Absolute"/>
            <format><font>0</font></format>
        </document>"#;
        let body = write_native_moxel_body(source.as_bytes(), None).unwrap();
        let record = r#"{7,0,63,90,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1,100}"#;
        assert!(body.contains(record), "{body}");
        for mask in [63, 127, 575] {
            for scale in [100, 110] {
                let replacement =
                    format!(r#"{{7,0,{mask},90,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1,{scale}}}"#);
                let body = body.replace(record, &replacement);
                let plain = format!("MOXCEL\0\u{8}\0\u{1}\0\u{c}\0\u{feff}{body}");
                let blob = deflate_bytes(plain.as_bytes()).unwrap();
                for (origin, version, stored, omit) in [
                    (FullInfobase, V2_22, "80306", scale == 100),
                    (FullCf, V2_22, "80306", mask == 63),
                    (Infobase, V2_20, "1", scale == 100),
                    (Infobase, V2_21, "1", scale == 100),
                    (Infobase, V2_22, "80306", scale == 100),
                    (Standalone, V2_20, "1", mask == 63),
                    (Standalone, V2_21, "1", mask == 63),
                    (Standalone, V2_22, "80306", mask == 63),
                    (Infobase, V2_20, "80307", false),
                    (Infobase, V2_21, "80307", false),
                    (Infobase, V2_22, "80307", false),
                    (Standalone, V2_20, "80307", false),
                    (Infobase, V2_20, "80316", false),
                    // Base descriptor sentinels 0 and 2 denote the two
                    // measured compatibility modes before 8.3.7.
                    (Infobase, V2_20, "0", scale == 100),
                    (Standalone, V2_20, "0", mask == 63),
                    (Infobase, V2_20, "2", scale == 100),
                    (Standalone, V2_20, "2", mask == 63),
                ] {
                    let root = configuration_properties_row(68, 61, &[(26, stored)]);
                    let xml = extract_moxel_source_asset_xml(
                        &blob,
                        &BTreeMap::new(),
                        &BTreeMap::new(),
                        MoxelChartSeriesAutomaticName::Stored,
                        template_font_scale(origin, &[root], version),
                        version,
                        Path::new("Templates/Example/Ext/Template.xml"),
                    )
                    .unwrap();
                    let suffix = if omit {
                        String::new()
                    } else {
                        format!(r#" scale="{scale}""#)
                    };
                    assert!(
                        xml.contains(&format!(r#"kind="Absolute"{suffix}/>"#)),
                        "mode {stored} mask {mask} scale {scale}: {xml}"
                    );
                }
            }
        }
    }

    #[test]
    fn template_scale_preserves_mixed_font_order_and_format_references() {
        use ibcmd_compiler::compiler::bodies::mxl_native::write_native_moxel_body;
        use ibcmd_compiler_families::compiler::families::native::deflate_bytes;

        let source = r#"<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet">
            <columns><size>4</size></columns>
            <rowsItem><index>0</index><row>
                <c><c><f>1</f></c></c><c><c><f>2</f></c></c>
                <c><c><f>3</f></c></c><c><c><f>4</f></c></c>
            </row></rowsItem>
            <font faceName="Arial" height="9" bold="false" italic="false" underline="false" strikeout="false" kind="Absolute" scale="100"/>
            <font faceName="Tahoma" height="9" bold="false" italic="false" underline="false" strikeout="false" kind="Absolute" scale="100"/>
            <font faceName="Verdana" height="9" bold="false" italic="false" underline="false" strikeout="false" kind="Absolute"/>
            <font ref="style:TextFont" kind="StyleItem"/>
            <format><font>0</font></format><format><font>1</font></format>
            <format><font>2</font></format><format><font>3</font></format>
        </document>"#;
        let body = write_native_moxel_body(source.as_bytes(), None).unwrap();
        assert_eq!(body.matches("{7,0,575,").count(), 2);
        assert_eq!(body.matches("{7,0,63,").count(), 1);
        let plain = format!("MOXCEL\0\u{8}\0\u{1}\0\u{c}\0\u{feff}{body}");
        let blob = deflate_bytes(plain.as_bytes()).unwrap();
        let export = |policy| {
            extract_moxel_source_asset_xml(
                &blob,
                &BTreeMap::new(),
                &BTreeMap::new(),
                MoxelChartSeriesAutomaticName::Stored,
                policy,
                InfobaseConfigSourceVersion::V2_20,
                Path::new("Templates/Example/Ext/Template.xml"),
            )
            .unwrap()
        };
        let original = export(AbsoluteFontScale::PreserveMask);
        for name in ["Arial", "Tahoma", "Verdana", "style:TextFont"] {
            assert!(original.contains(name), "{original}");
        }
        let implicit = original.replace(r#" scale="100""#, "");
        assert_eq!(export(AbsoluteFontScale::OmitDefault), implicit);
        assert_eq!(
            export(AbsoluteFontScale::Stored),
            implicit.replace(r#"kind="Absolute""#, r#"kind="Absolute" scale="100""#)
        );
    }

    #[test]
    fn typed_mxl_diagnostic_survives_source_asset_context() {
        let error = extract_moxel_source_asset_xml(
            &[0],
            &BTreeMap::new(),
            &BTreeMap::new(),
            MoxelChartSeriesAutomaticName::Stored,
            AbsoluteFontScale::Stored,
            InfobaseConfigSourceVersion::V2_20,
            Path::new("Templates/Example/Ext/Template.xml"),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("failed to extract spreadsheet template from source asset")
        );
        let diagnostic = error
            .chain()
            .find_map(|source| source.downcast_ref::<MxlDiagnostic>())
            .expect("typed MXL diagnostic must remain in the anyhow error chain");
        assert_eq!(diagnostic.stage(), MxlDiagnosticStage::Decoder);
        assert_eq!(diagnostic.code(), "mxl.decoder.binary-container");
    }
}

pub(super) struct HelpPage {
    pub(super) page: String,
    pub(super) file_name: String,
    pub(super) content: Vec<u8>,
}

pub(super) struct HelpFile {
    stored_name: String,
    pub(super) file_name: String,
    pub(super) content: Vec<u8>,
}

pub(super) struct HelpContent {
    pub(super) pages: Vec<HelpPage>,
    pub(super) files: Vec<HelpFile>,
}

#[derive(Clone)]
pub(super) struct PredefinedItem {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) code: PredefinedItemCode,
    pub(super) description: String,
    pub(super) data: PredefinedItemData,
    pub(super) children: Vec<PredefinedItem>,
}

#[derive(Clone)]
pub(super) enum PredefinedItemCode {
    Text(String),
    Decimal(String),
}

#[derive(Clone)]
pub(super) enum PredefinedItemData {
    Generic {
        value_types: Vec<ConstantValueType>,
        is_folder: bool,
    },
    Account {
        account_type: PredefinedAccountType,
        off_balance: bool,
        order: String,
        accounting_flags: Vec<PredefinedFlag>,
        ext_dimension_types: Option<Vec<PredefinedExtDimensionType>>,
    },
    Calculation {
        action_period_is_base: bool,
        displaced: Vec<String>,
        base: Vec<String>,
        leading: Vec<String>,
    },
}

#[derive(Clone, Copy)]
pub(super) enum PredefinedAccountType {
    Active,
    Passive,
    ActivePassive,
}

#[derive(Clone)]
pub(super) struct PredefinedFlag {
    pub(super) reference_uuid: String,
    pub(super) value: bool,
}

#[derive(Clone)]
pub(super) struct PredefinedExtDimensionType {
    pub(super) item_uuid: String,
    pub(super) turnover: bool,
    pub(super) accounting_flags: Vec<PredefinedFlag>,
}

pub(super) struct AccumulationRegisterAggregate {
    pub(super) id: String,
    pub(super) use_code: i64,
    pub(super) periodicity_code: i64,
    pub(super) dimensions: Vec<(String, bool)>,
}

enum AggregateColumnKind {
    Id,
    Number,
    Dimension(String),
}

fn unquote_1c_token(token: &str) -> String {
    let token = token.trim();
    if token.len() >= 2 && token.starts_with('"') && token.ends_with('"') {
        token[1..token.len() - 1].replace("\"\"", "\"")
    } else {
        token.to_string()
    }
}

fn aggregate_dimension_uuid_from_column_name(name: &str) -> Option<String> {
    let inner = unquote_1c_token(name);
    let fields = split_1c_braced_fields(inner.trim(), 0)?;
    let dimension_ref = split_1c_braced_fields(fields.last()?.trim(), 0)?;
    let uuid = dimension_ref.get(1)?.trim();
    if is_uuid_text(uuid) {
        Some(uuid.to_string())
    } else {
        None
    }
}

fn parse_aggregate_column_kind(field: &str) -> Option<AggregateColumnKind> {
    let parts = split_1c_braced_fields(field.trim(), 0)?;
    let name = parts.get(1)?;
    let type_block = split_1c_braced_fields(parts.get(2)?.trim(), 0)?;
    let type_spec = split_1c_braced_fields(type_block.get(1)?.trim(), 0)?;
    match unquote_1c_token(type_spec.first()?).as_str() {
        "#" => Some(AggregateColumnKind::Id),
        "N" => Some(AggregateColumnKind::Number),
        "B" => Some(AggregateColumnKind::Dimension(
            aggregate_dimension_uuid_from_column_name(name)?,
        )),
        _ => None,
    }
}

fn aggregate_ref_cell_uuid(cell: &str) -> Option<String> {
    let fields = split_1c_braced_fields(cell.trim(), 0)?;
    let inner = split_1c_braced_fields(fields.last()?.trim(), 0)?;
    let uuid = inner.get(1)?.trim();
    if is_uuid_text(uuid) {
        Some(uuid.to_string())
    } else {
        None
    }
}

fn aggregate_number_cell(cell: &str) -> Option<i64> {
    let fields = split_1c_braced_fields(cell.trim(), 0)?;
    fields.get(1)?.trim().parse::<i64>().ok()
}

fn aggregate_bool_cell(cell: &str) -> Option<bool> {
    let fields = split_1c_braced_fields(cell.trim(), 0)?;
    Some(fields.get(1)?.trim() == "1")
}

pub(super) fn parse_accumulation_register_aggregates_blob(
    bytes: &[u8],
) -> Option<Vec<AccumulationRegisterAggregate>> {
    let inflated = inflate_raw_deflate(bytes).ok()?;
    let text = String::from_utf8(inflated).ok()?;
    let top = split_1c_braced_fields(text.trim_start_matches('\u{feff}').trim(), 0)?;
    if top.first()?.trim() != "0" {
        return None;
    }
    let inner = split_1c_braced_fields(top.get(1)?.trim(), 0)?;
    if inner.first()?.trim() != "9" {
        return None;
    }

    let column_descriptors = split_1c_braced_fields(inner.get(1)?.trim(), 0)?;
    let (count, descriptors) = column_descriptors.split_first()?;
    if count.trim().parse::<usize>().ok()? != descriptors.len() {
        return None;
    }
    let mut columns = Vec::with_capacity(descriptors.len());
    for descriptor in descriptors {
        columns.push(parse_aggregate_column_kind(descriptor)?);
    }

    let data = split_1c_braced_fields(inner.get(2)?.trim(), 0)?;
    let data_column_count = data.get(1)?.trim().parse::<usize>().ok()?;
    let offset = data_column_count.checked_mul(2)?.checked_add(2)?;
    let row_set = split_1c_braced_fields(data.get(offset)?.trim(), 0)?;
    let [_, count, rows @ ..] = row_set.as_slice() else {
        return None;
    };
    // Truncated data must not be accepted as a native zero-row omission.
    if count.trim().parse::<usize>().ok()? != rows.len() {
        return None;
    }
    let mut aggregates = Vec::with_capacity(rows.len());
    for row_field in rows {
        let row = split_1c_braced_fields(row_field.trim(), 0)?;
        let row_column_count = row.get(2)?.trim().parse::<usize>().ok()?;
        let cells = row.get(3..)?.get(..row_column_count)?;
        if cells.len() != columns.len() {
            return None;
        }

        let mut id = None;
        let mut numbers = Vec::new();
        let mut dimensions = Vec::new();
        for (column, cell) in columns.iter().zip(cells) {
            match column {
                AggregateColumnKind::Id => id = Some(aggregate_ref_cell_uuid(cell)?),
                AggregateColumnKind::Number => numbers.push(aggregate_number_cell(cell)?),
                AggregateColumnKind::Dimension(uuid) => {
                    dimensions.push((uuid.clone(), aggregate_bool_cell(cell)?));
                }
            }
        }

        if numbers.len() != 2 {
            return None;
        }
        aggregates.push(AccumulationRegisterAggregate {
            id: id?,
            use_code: numbers[0],
            periodicity_code: numbers[1],
            dimensions,
        });
    }

    Some(aggregates)
}

pub(super) fn format_accumulation_register_aggregates_xml(
    aggregates: &[AccumulationRegisterAggregate],
    register_name: &str,
    field_refs: &BTreeMap<String, String>,
) -> Result<String> {
    let specs: Vec<_> = aggregates
        .iter()
        .map(
            |aggregate| ibcmd_xml::aggregates::AccumulationRegisterAggregateSpec {
                id: &aggregate.id,
                use_code: aggregate.use_code,
                periodicity_code: aggregate.periodicity_code,
                dimensions: &aggregate.dimensions,
            },
        )
        .collect();
    ibcmd_xml::aggregates::format_accumulation_register_aggregates_xml(
        &specs,
        register_name,
        field_refs,
    )
    .map_err(anyhow::Error::msg)
}

pub(super) fn parse_help_blob_pages(bytes: &[u8]) -> Option<Vec<HelpPage>> {
    parse_help_blob(bytes).map(|help| help.pages)
}

pub(super) fn parse_help_blob(bytes: &[u8]) -> Option<HelpContent> {
    parse_help_blob_inner(bytes, false)
}

fn parse_help_blob_inner(bytes: &[u8], allow_empty_template: bool) -> Option<HelpContent> {
    let inflated = inflate_raw_deflate(bytes).ok()?;
    let text = String::from_utf8(inflated).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "5" {
        return None;
    }
    let page_count = fields.get(1)?.trim().parse::<usize>().ok()?;
    if page_count == 0 {
        // Native keeps the empty HTMLDocument body row in ConfigDumpInfo
        // but emits neither Template.xml nor page or attachment files.
        return (allow_empty_template
            && matches!(fields.as_slice(), [_, _, count] if count.trim().parse::<usize>() == Ok(0))
            && scan_1c_braced_value(text, 0).is_some_and(|end| text[end..].trim().is_empty()))
        .then(|| HelpContent {
            pages: Vec::new(),
            files: Vec::new(),
        });
    }
    let mut index = 2usize;
    let mut pages = Vec::with_capacity(page_count);
    for _ in 0..page_count {
        let (language, _) = parse_1c_quoted_string_with_len(fields.get(index)?.trim())?;
        index += 1;
        let payload = extract_base64_payload(fields.get(index)?.trim())?;
        index += 1;
        let content = decode_base64_mime(payload)?;
        let page = sanitize_source_path_segment(&language);
        pages.push(HelpPage {
            file_name: format!("{page}.html"),
            page,
            content,
        });
    }

    let mut files = Vec::new();
    if let Some(count) = fields
        .get(index)
        .and_then(|field| field.trim().parse::<usize>().ok())
    {
        index += 1;
        for _ in 0..count {
            let (file_name, _) = parse_1c_quoted_string_with_len(fields.get(index)?.trim())?;
            index += 1;
            if fields
                .get(index)
                .is_some_and(|field| field.trim().chars().all(|ch| ch.is_ascii_digit()))
            {
                index += 1;
            }
            let payload = extract_base64_payload(fields.get(index)?.trim())?;
            index += 1;
            let sanitized = sanitize_source_path_segment(&file_name);
            let trimmed = sanitized.trim_end_matches(['.', ' ']);
            let output_name = if trimmed.is_empty() {
                "Unnamed"
            } else {
                trimmed
            }
            .to_owned();
            if files
                .iter()
                .any(|file: &HelpFile| file.file_name.eq_ignore_ascii_case(&output_name))
            {
                return None;
            }
            files.push(HelpFile {
                stored_name: file_name,
                file_name: output_name,
                content: decode_base64_mime(payload)?,
            });
        }
    }

    // Native normalizes attachment filenames while retaining the HTML's own
    // URL spelling, including trailing dots. Do not rewrite the stored pages.
    Some(HelpContent { pages, files })
}

/// The document id an HTML template's page is stored under; a help link to
/// the template names it after the template's uuid.
const HTML_TEMPLATE_DOCUMENT_UUID: &str = "8eb4fad1-1fa6-403e-970f-2c12dbb43e23";

pub(super) fn render_help_page(
    content: &[u8],
    refs: &BTreeMap<String, String>,
    files: &[HelpFile],
    normalize_html: bool,
) -> Vec<u8> {
    let linked = rewrite_help_links(content, refs);
    if !normalize_html {
        return linked;
    }
    normalize_help_html(linked, |name| {
        files.iter().any(|entry| entry.stored_name == name)
    })
}

/// Normalizes supported complete Help pages after requalifying references.
#[doc(hidden)]
pub fn normalize_help_html(content: Vec<u8>, has_attachment: impl Fn(&str) -> bool) -> Vec<u8> {
    help_html::canonicalize(content, has_attachment)
}

/// Requalifies references in stored help and HTML template pages.
#[doc(hidden)]
pub fn rewrite_help_links(content: &[u8], refs: &BTreeMap<String, String>) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(content) else {
        return content.to_vec();
    };
    let text = rewrite_help_picture_refs(text, refs);
    let text = rewrite_help_attachment_folder_refs(&text);
    let pattern = "../id";
    let mut output = String::with_capacity(text.len());
    let mut offset = 0usize;

    while let Some(relative_start) = text[offset..].find(pattern) {
        let start = offset + relative_start;
        let uuid_start = start + pattern.len();
        let uuid_end = uuid_start + 36;
        // A `../id…` that is not followed by a uuid is not the end of the
        // document, it is just not a link this rewrite owns. The 36-byte
        // window can also land inside a multi-byte character -- `../idn0"`
        // followed by Cyrillic link text does exactly that, and Документооборот
        // КОРП 3.0.21.3's `CommonForms/ВводПароляСОписаниями` help page has
        // one before two real links, which the old `break` then left
        // unrewritten along with the whole rest of the page.
        let uuid = text.get(uuid_start..uuid_end);
        if uuid.is_none_or(|uuid| parse_non_zero_uuid(uuid).is_none())
            || text.as_bytes().get(uuid_end).copied() != Some(b'/')
        {
            output.push_str(&text[offset..uuid_start]);
            offset = uuid_start;
            continue;
        }
        let Some(uuid) = uuid else {
            output.push_str(&text[offset..uuid_start]);
            offset = uuid_start;
            continue;
        };
        let Some(reference) = refs.get(uuid).filter(|_| {
            !text[..start].ends_with("about:") && help_link_marker_is_anchor(&text, start)
        }) else {
            output.push_str(&text[offset..uuid_end]);
            offset = uuid_end;
            continue;
        };
        let Some(relative_quote_end) = text[uuid_end..].find('"') else {
            break;
        };
        let quote_end = uuid_end + relative_quote_end;
        output.push_str(&text[offset..start]);
        output.push_str(reference);
        // The stored link names the target's document after the uuid: its
        // help page, or -- for a link to an HTML template -- the template's own
        // document (`8eb4fad1-…`), which the platform spells `/Template`. A
        // real configuration's help pages hold 27 such links; the platform
        // writes `<Reference>/Template` on every one.
        if text[uuid_end + 1..quote_end].starts_with(HTML_TEMPLATE_DOCUMENT_UUID) {
            output.push_str("/Template");
        } else {
            output.push_str("/Help");
        }
        // A stored help link may address an anchor inside the target page
        // (`../id<uuid>/<page>#<anchor>`). The platform keeps that fragment on
        // the rewritten `<Reference>/Help` link; only the storage path in front
        // of it is replaced.
        if let Some(relative_fragment) = text[uuid_end..quote_end].find('#') {
            output.push_str(&text[uuid_end + relative_fragment..quote_end]);
        }
        offset = quote_end;
    }
    output.push_str(&text[offset..]);
    output.replace("\r\n", "\n").into_bytes()
}

/// Whether a stored `../id…` marker sits inside an `<a …>` start tag.
///
/// The platform requalifies a stored help link to `<Reference>/Help` only on an
/// anchor. Census of the whole stand (ERP УХ, UT, Документооборот, БСП demo and
/// base): of 20 322 requalified `…/Help` links every single one is on an `<a>`,
/// and of the 442 markers the platform left raw, 316 are on an `<area>` inside
/// an image map -- not one `<area>` anywhere carries a requalified link. Our
/// rewriter was attribute-blind and requalified whichever markers it could
/// resolve, so an image map with a resolvable target lost its raw link: 27 pages
/// of ERP УХ 3.2.12.6 (`DataProcessors/СхемыСправки` and its forms,
/// `DataProcessors/УправлениеОтклонениями`, two
/// `Documents/ВерсияСоглашения*`) differ for that reason alone.
///
/// The loader asks the same question of a readable `<Reference>/Help` before it
/// stores it back as a link.
#[doc(hidden)]
pub fn help_link_marker_is_anchor(text: &str, marker_start: usize) -> bool {
    let Some(tag_start) = text[..marker_start].rfind('<') else {
        return false;
    };
    // A `>` between the tag's own `<` and the marker means the marker is in
    // element content, not in that start tag's attributes.
    if text[tag_start..marker_start].contains('>') {
        return false;
    }
    let mut name = text[tag_start + 1..marker_start].chars();
    name.next()
        .is_some_and(|first| first.eq_ignore_ascii_case(&'a'))
        && name
            .next()
            .is_some_and(|second| second.is_whitespace() || second == '>' || second == '/')
}

pub(super) fn rewrite_help_picture_refs(text: &str, refs: &BTreeMap<String, String>) -> String {
    let pattern = "../../mdpicture/";
    let mut output = String::with_capacity(text.len());
    let mut offset = 0usize;

    while let Some(relative_start) = text[offset..].find(pattern) {
        let start = offset + relative_start;
        let Some(relative_quote_end) = text[start..].find('"') else {
            break;
        };
        let value_end = start + relative_quote_end;
        let token = &text[start + pattern.len()..value_end];
        output.push_str(&text[offset..start]);
        match resolve_help_picture_reference(token, refs) {
            Some(reference) => output.push_str(&reference),
            None => output.push_str(&text[start..value_end]),
        }
        offset = value_end;
    }
    output.push_str(&text[offset..]);
    output
}

/// Help and HTML-document attachments are exported into a single `_files`
/// directory beside the page, which this exporter already writes. Inside the
/// stored HTML the platform still addresses that directory through the storage
/// identifier of the owning document (`src="<uuid>_files/name.png"`); the
/// exported page addresses it relatively (`src="_files/name.png"`). Only an
/// attribute value that starts with a non-nil UUID immediately followed by
/// `_files/` is requalified; every other occurrence is copied through.
pub(super) fn rewrite_help_attachment_folder_refs(text: &str) -> String {
    const MARKER: &str = "_files/";
    const ATTRIBUTE_PREFIX: &str = "=\"";
    const UUID_LEN: usize = 36;
    const QUALIFIER_LEN: usize = ATTRIBUTE_PREFIX.len() + UUID_LEN;

    let mut output = String::with_capacity(text.len());
    let mut offset = 0usize;

    while let Some(relative_start) = text[offset..].find(MARKER) {
        let marker_start = offset + relative_start;
        let qualified = marker_start >= offset + QUALIFIER_LEN
            && text.get(marker_start - QUALIFIER_LEN..marker_start - UUID_LEN)
                == Some(ATTRIBUTE_PREFIX)
            && text
                .get(marker_start - UUID_LEN..marker_start)
                .and_then(parse_non_zero_uuid)
                .is_some();
        let copy_end = if qualified {
            marker_start - UUID_LEN
        } else {
            marker_start
        };
        output.push_str(&text[offset..copy_end]);
        output.push_str(MARKER);
        offset = marker_start + MARKER.len();
    }
    output.push_str(&text[offset..]);
    output
}

fn resolve_help_picture_reference(token: &str, refs: &BTreeMap<String, String>) -> Option<String> {
    if let Some(index) = token.strip_prefix("idn-") {
        return help_standard_picture_by_negative_index(index).map(str::to_string);
    }
    let uuid = token.strip_prefix("id")?.split('/').next()?;
    resolve_picture_reference(uuid, refs)
}

/// Help pages and graphical schemes both store standard and common pictures by UUID.
pub(super) fn resolve_picture_reference(
    uuid: &str,
    refs: &BTreeMap<String, String>,
) -> Option<String> {
    parse_non_zero_uuid(uuid)?;
    if let Some(reference) = refs.get(uuid)
        && reference.starts_with(ibcmd_format_schema::pictures::COMMON_PICTURE_PREFIX)
    {
        return Some(reference.clone());
    }
    standard_picture_name(uuid).map(str::to_string)
}

/// The standard pictures a help page stores by negative index,
/// `../../mdpicture/idn-<index>`; every other one is stored by its uuid. One
/// table for both directions: the exporter names the index, the loader stores
/// the name back as it.
const HELP_STANDARD_PICTURE_INDEXES: &[(&str, &str)] = &[
    ("1", "StdPicture.InputFieldSelect"),
    ("2", "StdPicture.InputFieldClear"),
    ("3", "StdPicture.MoveUp"),
    ("4", "StdPicture.MoveDown"),
    ("5", "StdPicture.InputFieldCalendar"),
    ("7", "StdPicture.InputFieldOpen"),
    ("8", "StdPicture.MoveLeft"),
    ("9", "StdPicture.MoveRight"),
    ("10", "StdPicture.CheckAll"),
    ("11", "StdPicture.UncheckAll"),
    ("13", "StdPicture.Print"),
];

fn help_standard_picture_by_negative_index(index: &str) -> Option<&'static str> {
    HELP_STANDARD_PICTURE_INDEXES
        .iter()
        .find_map(|(candidate, name)| (*candidate == index).then_some(*name))
}

/// The negative index a help page stores `StdPicture.<Name>` by, when it
/// stores it by one.
#[doc(hidden)]
pub fn help_standard_picture_negative_index(reference: &str) -> Option<&'static str> {
    HELP_STANDARD_PICTURE_INDEXES
        .iter()
        .find_map(|(index, name)| (*name == reference).then_some(*index))
}

const PREDEFINED_DATA_SOURCE_MODELS: &[(&str, PredefinedDataSourceModel)] = &[
    (
        "Catalog",
        PredefinedDataSourceModel {
            xsi_type: "CatalogPredefinedItems",
            root_tag: "0",
            rowset_layout: PredefinedDataRowsetLayout::NestedTable,
            unwrap_single_root: true,
            item_layout: PredefinedItemLayout::Generic,
        },
    ),
    (
        "ChartOfCharacteristicTypes",
        PredefinedDataSourceModel {
            xsi_type: "PlanOfCharacteristicKindPredefinedItems",
            root_tag: "1",
            rowset_layout: PredefinedDataRowsetLayout::NestedTable,
            unwrap_single_root: true,
            item_layout: PredefinedItemLayout::Characteristic,
        },
    ),
    (
        "ChartOfAccounts",
        PredefinedDataSourceModel {
            xsi_type: "ChartOfAccountsPredefinedItems",
            root_tag: "2",
            rowset_layout: PredefinedDataRowsetLayout::NestedTable,
            unwrap_single_root: true,
            item_layout: PredefinedItemLayout::Account,
        },
    ),
    (
        "ChartOfCalculationTypes",
        PredefinedDataSourceModel {
            xsi_type: "CalculationTypePredefinedItems",
            root_tag: "9",
            rowset_layout: PredefinedDataRowsetLayout::Root,
            unwrap_single_root: false,
            item_layout: PredefinedItemLayout::Calculation,
        },
    ),
];

pub(super) fn predefined_data_source_model(kind: &str) -> Option<PredefinedDataSourceModel> {
    PREDEFINED_DATA_SOURCE_MODELS
        .iter()
        .find_map(|(candidate, model)| (*candidate == kind).then_some(*model))
}

fn predefined_data_route(
    kind: &str,
) -> Option<&'static ibcmd_compiler_families::compiler::families::assets::SourceAssetRoute> {
    ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry.route(
        kind,
        ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::Predefined,
    )
}

fn predefined_data_suffix(kind: &str) -> Option<&'static str> {
    predefined_data_route(kind)?.suffix().strip_prefix('.')
}

pub(super) fn predefined_data_needs_item_references(
    file_names: &BTreeSet<String>,
    body_owners: &BTreeMap<String, BodyOwnerSourceReference>,
) -> bool {
    body_owners.iter().any(|(owner_uuid, owner)| {
        let Some(model) = predefined_data_source_model(&owner.kind) else {
            return false;
        };
        matches!(
            model.item_layout,
            PredefinedItemLayout::Account | PredefinedItemLayout::Calculation
        ) && predefined_data_suffix(&owner.kind)
            .is_some_and(|suffix| file_names.contains(&format!("{owner_uuid}.{suffix}")))
    })
}

pub(super) fn predefined_data_body_file_names(
    body_owners: &BTreeMap<String, BodyOwnerSourceReference>,
) -> BTreeSet<String> {
    body_owners
        .iter()
        .filter_map(|(owner_uuid, owner)| {
            predefined_data_source_model(&owner.kind)?;
            predefined_data_suffix(&owner.kind).map(|suffix| format!("{owner_uuid}.{suffix}"))
        })
        .collect()
}

pub(super) fn build_predefined_item_reference_index(
    rows: &[ConfigRow],
    body_owners: &BTreeMap<String, BodyOwnerSourceReference>,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    let rows_by_file_name = rows
        .iter()
        .filter(|row| !row.binary_is_empty())
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let mut index = BTreeMap::new();
    let mut ambiguous_item_ids = BTreeSet::new();

    for (owner_uuid, owner) in body_owners {
        let Some(model) = predefined_data_source_model(&owner.kind) else {
            continue;
        };
        let Some(suffix) = predefined_data_suffix(&owner.kind) else {
            continue;
        };
        let file_name = format!("{owner_uuid}.{suffix}");
        let Some(row) = rows_by_file_name.get(file_name.as_str()) else {
            continue;
        };
        let bytes = row
            .binary_bytes()
            .with_context(|| format!("failed to decode predefined data row {file_name}"))?;
        let Some(items) = parse_predefined_data_blob_with_model(&bytes, type_index, model) else {
            continue;
        };
        let owner_reference = object_refs.get(owner_uuid).with_context(|| {
            format!("missing metadata reference for predefined data owner {owner_uuid}")
        })?;
        insert_predefined_item_references(
            &mut index,
            &mut ambiguous_item_ids,
            owner_reference,
            &items,
        )?;
    }

    Ok(index)
}

/// Predefined-item references for every owner that stores predefined data.
///
/// [`build_predefined_item_reference_index`] is built for the owners whose own
/// XML needs the names; a form names a predefined item of *any* object, so this
/// one walks every owner that has a predefined-data body.  An owner the
/// reference index does not name, a body the blob reader does not read and a
/// collision inside one owner are all skipped rather than fatal: a form that
/// cannot resolve its reference keeps the raw identifiers the platform itself
/// keeps for an unresolvable one.
pub(super) fn build_form_predefined_item_reference_index(
    rows: &[ConfigRow],
    body_owners: &BTreeMap<String, BodyOwnerSourceReference>,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let rows_by_file_name = rows
        .iter()
        .filter(|row| !row.binary_is_empty())
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let mut index = BTreeMap::new();
    for (owner_uuid, owner) in body_owners {
        let Some(model) = predefined_data_source_model(&owner.kind) else {
            continue;
        };
        let Some(suffix) = predefined_data_suffix(&owner.kind) else {
            continue;
        };
        let Some(row) = rows_by_file_name.get(format!("{owner_uuid}.{suffix}").as_str()) else {
            continue;
        };
        let Ok(bytes) = row.binary_bytes() else {
            continue;
        };
        let Some(items) = parse_predefined_data_blob_with_model(&bytes, type_index, model) else {
            continue;
        };
        let Some(owner_reference) = object_refs.get(owner_uuid) else {
            continue;
        };
        let mut ambiguous_item_ids = BTreeSet::new();
        let mut owner_index = BTreeMap::new();
        if insert_predefined_item_references(
            &mut owner_index,
            &mut ambiguous_item_ids,
            owner_reference,
            &items,
        )
        .is_err()
        {
            continue;
        }
        for (key, reference) in owner_index {
            if metadata_owner_value_reference_key_parts(&key).is_some() {
                index.insert(key, reference);
            }
        }
    }
    index
}

pub(super) fn insert_predefined_item_references(
    index: &mut BTreeMap<String, String>,
    ambiguous_item_ids: &mut BTreeSet<String>,
    owner_reference: &str,
    items: &[PredefinedItem],
) -> Result<()> {
    for item in items {
        let reference = format!("{owner_reference}.{}", item.name);
        let qualified_key = metadata_owner_value_reference_key(owner_reference, &item.id);
        if let Some(previous) = index.insert(qualified_key, reference.clone())
            && previous != reference
        {
            bail!(
                "predefined item {} resolves to both {previous} and {reference} for owner {owner_reference}",
                item.id,
            );
        }
        if !ambiguous_item_ids.contains(&item.id)
            && let Some(previous) = index.insert(item.id.clone(), reference.clone())
            && previous != reference
        {
            index.remove(&item.id);
            ambiguous_item_ids.insert(item.id.clone());
        }
        insert_predefined_item_references(
            index,
            ambiguous_item_ids,
            owner_reference,
            &item.children,
        )?;
    }
    Ok(())
}

#[allow(dead_code)]
pub(super) fn parse_predefined_data_blob(
    bytes: &[u8],
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<PredefinedItem>> {
    parse_predefined_data_blob_inner(bytes, type_index, None)
}

fn parse_predefined_data_blob_with_model(
    bytes: &[u8],
    type_index: &BTreeMap<String, String>,
    model: PredefinedDataSourceModel,
) -> Option<Vec<PredefinedItem>> {
    parse_predefined_data_blob_inner(bytes, type_index, Some(model))
}

fn parse_predefined_data_blob_inner(
    bytes: &[u8],
    type_index: &BTreeMap<String, String>,
    expected_model: Option<PredefinedDataSourceModel>,
) -> Option<Vec<PredefinedItem>> {
    let inflated = inflate_raw_deflate(bytes).ok()?;
    let text = String::from_utf8(inflated).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    let fields = split_1c_braced_fields(text, 0)?;
    let root_tag = fields.first()?.trim();
    let model = expected_model.or_else(|| {
        PREDEFINED_DATA_SOURCE_MODELS
            .iter()
            .find_map(|(_, model)| (model.root_tag == root_tag).then_some(*model))
    })?;
    if root_tag != model.root_tag {
        return None;
    }

    let (schema_value, rowset_value) = match model.rowset_layout {
        PredefinedDataRowsetLayout::NestedTable => {
            let table_fields = split_1c_braced_fields(fields.get(1)?, 0)?;
            (*table_fields.get(1)?, *table_fields.get(2)?)
        }
        PredefinedDataRowsetLayout::Root => (*fields.get(1)?, *fields.get(2)?),
    };

    match model.item_layout {
        PredefinedItemLayout::Generic | PredefinedItemLayout::Characteristic => {
            let root_items = parse_predefined_rowset_roots(rowset_value, type_index)?;
            if model.unwrap_single_root {
                let [root_item] = root_items.as_slice() else {
                    return None;
                };
                Some(root_item.children.clone())
            } else {
                Some(root_items)
            }
        }
        PredefinedItemLayout::Account => {
            parse_account_predefined_rowset(schema_value, rowset_value)
        }
        PredefinedItemLayout::Calculation => {
            parse_calculation_predefined_rowset(schema_value, rowset_value)
        }
    }
}

struct PredefinedRowsetColumn {
    id: i64,
    reference_uuid: Option<String>,
    is_boolean: bool,
}

struct PredefinedRowsetSchema {
    columns: Vec<PredefinedRowsetColumn>,
    value_offsets: BTreeMap<i64, usize>,
}

fn parse_predefined_rowset_schema<'a>(
    schema_value: &str,
    rowset_value: &'a str,
) -> Option<(PredefinedRowsetSchema, &'a str)> {
    let schema_fields = split_1c_braced_fields(schema_value, 0)?;
    let column_count = schema_fields.first()?.trim().parse::<usize>().ok()?;
    if schema_fields.len() != column_count.checked_add(1)? {
        return None;
    }

    let mut columns = Vec::with_capacity(column_count);
    for descriptor in schema_fields.iter().skip(1) {
        let fields = split_1c_braced_fields(descriptor, 0)?;
        let id = fields.first()?.trim().parse::<i64>().ok()?;
        let raw_reference = unquote_1c_token(fields.get(1)?.trim());
        let reference_uuid = if raw_reference.is_empty() {
            None
        } else {
            Some(parse_uuid_field(&raw_reference)?)
        };
        columns.push(PredefinedRowsetColumn {
            id,
            reference_uuid,
            is_boolean: fields
                .get(2)
                .is_some_and(|value| predefined_column_is_boolean(value)),
        });
    }

    let rowset_fields = split_1c_braced_fields(rowset_value, 0)?;
    if rowset_fields.first()?.trim() != "2"
        || rowset_fields.get(1)?.trim().parse::<usize>().ok()? != column_count
    {
        return None;
    }
    let mappings_end = 2usize.checked_add(column_count.checked_mul(2)?)?;
    let mut value_offsets = BTreeMap::new();
    for mapping in rowset_fields.get(2..mappings_end)?.chunks_exact(2) {
        let value_offset = mapping[0].trim().parse::<usize>().ok()?;
        let column_id = mapping[1].trim().parse::<i64>().ok()?;
        if value_offsets.insert(column_id, value_offset).is_some() {
            return None;
        }
    }
    if value_offsets.len() != column_count {
        return None;
    }
    let item_list = *rowset_fields.get(mappings_end)?;
    let item_list_fields = split_1c_braced_fields(item_list, 0)?;
    if item_list_fields.first()?.trim() != "1" {
        return None;
    }

    Some((
        PredefinedRowsetSchema {
            columns,
            value_offsets,
        },
        item_list,
    ))
}

#[cfg(test)]
mod predefined_rowset_schema_tests {
    use super::parse_predefined_rowset_schema;

    #[test]
    fn column_count_overflow_fails_closed() {
        let schema = format!("{{{}}}", usize::MAX);

        assert!(parse_predefined_rowset_schema(&schema, "{2,0,{0}}").is_none());
    }
}

fn predefined_column_is_boolean(value: &str) -> bool {
    let Some(pattern) = split_1c_braced_fields(value, 0) else {
        return false;
    };
    if pattern.first().map(|value| unquote_1c_token(value)) != Some("Pattern".to_string()) {
        return false;
    }
    pattern
        .get(1)
        .and_then(|value| split_1c_braced_fields(value, 0))
        .and_then(|fields| fields.first().map(|value| unquote_1c_token(value)))
        .as_deref()
        == Some("B")
}

fn parse_predefined_item_fields(value: &str) -> Option<(Vec<&str>, Option<&str>)> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "2" {
        return None;
    }
    let value_count = fields.get(2)?.trim().parse::<usize>().ok()?;
    let after_values = 3usize.checked_add(value_count)?;
    let child_list = match fields.get(after_values)?.trim() {
        "0" => None,
        "1" => Some(*fields.get(after_values + 1)?),
        _ => return None,
    };
    Some((fields, child_list))
}

fn predefined_rowset_item_value<'a>(
    fields: &[&'a str],
    schema: &PredefinedRowsetSchema,
    column_id: i64,
) -> Option<&'a str> {
    let value_offset = *schema.value_offsets.get(&column_id)?;
    fields.get(3usize.checked_add(value_offset)?).copied()
}

/// The value a row stores for `column_id`, distinguishing "the row declares no
/// value that far" from "there is no such column".
///
/// A row carries its own value count in field 2 and may stop short of the
/// schema: the seed `accflag-seed1` -- three declared accounting flags, a
/// twelve-column schema -- stores eleven values, and the platform exports the
/// twelfth column's flag as `false`. Every synthetic `Счета` root row of the
/// stand is truncated the same way.
///
/// * `None` -- the schema has no such column;
/// * `Some(None)` -- the column exists and the row's declared count stops
///   before it;
/// * `Some(Some(value))` -- the stored value.
fn predefined_rowset_stored_value<'a>(
    fields: &[&'a str],
    schema: &PredefinedRowsetSchema,
    column_id: i64,
) -> Option<Option<&'a str>> {
    let value_offset = *schema.value_offsets.get(&column_id)?;
    let declared_values = fields.get(2)?.trim().parse::<usize>().ok()?;
    if value_offset >= declared_values {
        return Some(None);
    }
    Some(Some(*fields.get(3usize.checked_add(value_offset)?)?))
}

fn parse_predefined_item_list(
    value: &str,
    mut parse_item: impl FnMut(&str) -> Option<PredefinedItem>,
) -> Option<Vec<PredefinedItem>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "1" {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    let items = fields
        .iter()
        .skip(2)
        .take(count)
        .map(|field| parse_item(field))
        .collect::<Option<Vec<_>>>()?;
    (items.len() == count).then_some(items)
}

fn parse_account_predefined_rowset(
    schema_value: &str,
    rowset_value: &str,
) -> Option<Vec<PredefinedItem>> {
    let (schema, root_list) = parse_predefined_rowset_schema(schema_value, rowset_value)?;
    let root_fields = split_1c_braced_fields(root_list, 0)?;
    if root_fields.first()?.trim() != "1" || root_fields.get(1)?.trim() != "1" {
        return None;
    }
    let (_, child_list) = parse_predefined_item_fields(root_fields.get(2)?)?;
    parse_account_predefined_children(child_list?, &schema)
}

fn parse_account_predefined_children(
    value: &str,
    schema: &PredefinedRowsetSchema,
) -> Option<Vec<PredefinedItem>> {
    parse_predefined_item_list(value, |item| parse_account_predefined_item(item, schema))
}

fn parse_account_predefined_item(
    value: &str,
    schema: &PredefinedRowsetSchema,
) -> Option<PredefinedItem> {
    const FIXED_COLUMNS: &[i64] = &[0, 1, 2, 3, 4, 5, 6, 10_000, 20_000];

    let (fields, child_list) = parse_predefined_item_fields(value)?;
    let id = parse_predefined_uuid_value(predefined_rowset_item_value(&fields, schema, 0)?)?;
    let name = parse_predefined_string_value(predefined_rowset_item_value(&fields, schema, 1)?)?;
    let code = parse_predefined_code_value(predefined_rowset_item_value(&fields, schema, 2)?)?;
    let description =
        parse_predefined_string_value(predefined_rowset_item_value(&fields, schema, 3)?)?;
    let account_type =
        match parse_predefined_number_value(predefined_rowset_item_value(&fields, schema, 4)?)? {
            0 => PredefinedAccountType::Active,
            1 => PredefinedAccountType::Passive,
            2 => PredefinedAccountType::ActivePassive,
            _ => return None,
        };
    let off_balance =
        parse_predefined_bool_value(predefined_rowset_item_value(&fields, schema, 5)?)?;
    let ext_dimension_types =
        parse_predefined_ext_dimension_types(predefined_rowset_item_value(&fields, schema, 6)?)?;
    let order =
        parse_predefined_string_value(predefined_rowset_item_value(&fields, schema, 10_000)?)?;
    // Column 20000 carries no exported property and is `0` wherever it is
    // stored. `uh` `МСФО` and `Международный` declare no such column at all,
    // and their `Ext/Predefined.xml` is the same shape as the charts that do:
    // its absence is not a missing property, so it is not a refusal.
    match predefined_rowset_stored_value(&fields, schema, 20_000) {
        None | Some(None) => {}
        Some(Some(value)) if parse_predefined_number_value(value)? == 0 => {}
        Some(Some(_)) => return None,
    }

    let accounting_flags = parse_predefined_dynamic_flags(&fields, schema, FIXED_COLUMNS)?;
    let children = match child_list {
        Some(value) => parse_account_predefined_children(value, schema)?,
        None => Vec::new(),
    };

    Some(PredefinedItem {
        id,
        name,
        code,
        description,
        data: PredefinedItemData::Account {
            account_type,
            off_balance,
            order,
            accounting_flags,
            ext_dimension_types,
        },
        children,
    })
}

fn parse_predefined_dynamic_flags(
    fields: &[&str],
    schema: &PredefinedRowsetSchema,
    fixed_columns: &[i64],
) -> Option<Vec<PredefinedFlag>> {
    schema
        .columns
        .iter()
        .filter(|column| !fixed_columns.contains(&column.id))
        .map(|column| {
            if !column.is_boolean {
                return None;
            }
            let value = match predefined_rowset_stored_value(fields, schema, column.id)? {
                Some(value) => parse_predefined_bool_value(value)?,
                // The row's own declared value count stops before this
                // column. Measured on `accflag-seed1`: the platform writes
                // `false` for exactly that flag.
                None => false,
            };
            Some(PredefinedFlag {
                reference_uuid: column.reference_uuid.clone()?,
                value,
            })
        })
        .collect()
}

fn parse_predefined_ext_dimension_types(
    value: &str,
) -> Option<Option<Vec<PredefinedExtDimensionType>>> {
    use ibcmd_schema::source_asset_storage_facts::PredefinedExtDimensionStorage;

    let outer = split_1c_braced_fields(value, 0)?;
    match PredefinedExtDimensionStorage::parse_tag(outer.first()?.trim())? {
        PredefinedExtDimensionStorage::Undefined => (outer.len() == 1).then_some(None),
        PredefinedExtDimensionStorage::TypedValue => {
            let payload = split_1c_braced_fields(outer.get(2)?, 0)?;
            if payload.first()?.trim() != "9" {
                return None;
            }
            let (schema, item_list) =
                parse_predefined_rowset_schema(payload.get(1)?, payload.get(2)?)?;
            let list_fields = split_1c_braced_fields(item_list, 0)?;
            let count = list_fields.get(1)?.trim().parse::<usize>().ok()?;
            let items = list_fields
                .iter()
                .skip(2)
                .take(count)
                .map(|item| {
                    let (fields, child_list) = parse_predefined_item_fields(item)?;
                    if child_list.is_some() {
                        return None;
                    }
                    Some(PredefinedExtDimensionType {
                        item_uuid: parse_predefined_uuid_value(predefined_rowset_item_value(
                            &fields, &schema, 0,
                        )?)?,
                        turnover: parse_predefined_bool_value(predefined_rowset_item_value(
                            &fields, &schema, 1,
                        )?)?,
                        accounting_flags: parse_predefined_dynamic_flags(
                            &fields,
                            &schema,
                            &[0, 1],
                        )?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            (items.len() == count).then_some(Some(items))
        }
    }
}

fn parse_calculation_predefined_rowset(
    schema_value: &str,
    rowset_value: &str,
) -> Option<Vec<PredefinedItem>> {
    let (schema, item_list) = parse_predefined_rowset_schema(schema_value, rowset_value)?;
    parse_predefined_item_list(item_list, |item| {
        parse_calculation_predefined_item(item, &schema)
    })
}

fn parse_calculation_predefined_item(
    value: &str,
    schema: &PredefinedRowsetSchema,
) -> Option<PredefinedItem> {
    let (fields, child_list) = parse_predefined_item_fields(value)?;
    if child_list.is_some()
        || schema
            .columns
            .iter()
            .any(|column| column.reference_uuid.is_some())
    {
        return None;
    }
    let id = parse_predefined_uuid_value(predefined_rowset_item_value(&fields, schema, 1)?)?;
    let name = parse_predefined_string_value(predefined_rowset_item_value(&fields, schema, 2)?)?;
    let code = parse_predefined_code_value(predefined_rowset_item_value(&fields, schema, 3)?)?;
    let description =
        parse_predefined_string_value(predefined_rowset_item_value(&fields, schema, 4)?)?;
    let action_period_is_base =
        parse_predefined_bool_value(predefined_rowset_item_value(&fields, schema, 5)?)?;
    let displaced =
        parse_predefined_item_reference_list(predefined_rowset_item_value(&fields, schema, 6)?)?;
    let base =
        parse_predefined_item_reference_list(predefined_rowset_item_value(&fields, schema, 7)?)?;
    let leading =
        parse_predefined_item_reference_list(predefined_rowset_item_value(&fields, schema, 8)?)?;
    if parse_predefined_number_value(predefined_rowset_item_value(&fields, schema, 9)?)? != 0 {
        return None;
    }

    Some(PredefinedItem {
        id,
        name,
        code,
        description,
        data: PredefinedItemData::Calculation {
            action_period_is_base,
            displaced,
            base,
            leading,
        },
        children: Vec::new(),
    })
}

fn parse_predefined_item_reference_list(value: &str) -> Option<Vec<String>> {
    let outer = split_1c_braced_fields(value, 0)?;
    if outer.first()?.trim() != r##""#""## {
        return None;
    }
    let payload = split_1c_braced_fields(outer.get(2)?, 0)?;
    if payload.first()?.trim() != "9" {
        return None;
    }
    let (schema, item_list) = parse_predefined_rowset_schema(payload.get(1)?, payload.get(2)?)?;
    if schema
        .columns
        .iter()
        .any(|column| column.id != 1 || column.reference_uuid.is_some() || column.is_boolean)
    {
        return None;
    }
    let list_fields = split_1c_braced_fields(item_list, 0)?;
    let count = list_fields.get(1)?.trim().parse::<usize>().ok()?;
    let items = list_fields
        .iter()
        .skip(2)
        .take(count)
        .map(|item| {
            let (fields, child_list) = parse_predefined_item_fields(item)?;
            if child_list.is_some() {
                return None;
            }
            parse_predefined_uuid_value(predefined_rowset_item_value(&fields, &schema, 1)?)
        })
        .collect::<Option<Vec<_>>>()?;
    (items.len() == count).then_some(items)
}

pub(super) fn parse_predefined_rowset_roots(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<PredefinedItem>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "2" {
        return None;
    }
    fields
        .iter()
        .find_map(|field| parse_predefined_children(field, type_index))
}

pub(super) fn parse_predefined_item(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<PredefinedItem> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "2" {
        return None;
    }
    let value_count = fields.get(2)?.trim().parse::<usize>().ok()?;
    let value_start = 3usize;
    let after_values = value_start.checked_add(value_count)?;
    if fields.len() < after_values {
        return None;
    }

    let id = parse_predefined_uuid_value(fields.get(value_start)?)?;
    let is_folder = fields
        .get(value_start + 1)
        .and_then(|field| parse_predefined_bool_value(field))
        .unwrap_or(false);
    let has_parent_ref = fields
        .get(value_start + 2)
        .and_then(|field| split_1c_braced_fields(field, 0))
        .and_then(|field| field.first().map(|value| value.trim() == r##""#""##))
        .unwrap_or(false);
    let name_offset = if has_parent_ref {
        value_start + 3
    } else {
        value_start + 2
    };
    let name = fields
        .get(name_offset)
        .and_then(|field| parse_predefined_string_value(field))?;
    let code = fields
        .get(name_offset + 1)
        .and_then(|field| parse_predefined_code_value(field))
        .unwrap_or_else(|| PredefinedItemCode::Text(String::new()));
    let description = fields
        .get(name_offset + 2)
        .and_then(|field| parse_predefined_string_value(field))
        .unwrap_or_default();
    let value_types = fields
        .get(name_offset + 3)
        .and_then(|field| parse_predefined_type_value(field, type_index))
        .unwrap_or_default();
    let children = if fields
        .get(after_values)
        .is_some_and(|field| field.trim() == "1")
    {
        fields
            .get(after_values + 1)
            .and_then(|field| parse_predefined_children(field, type_index))
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    Some(PredefinedItem {
        id,
        name,
        code,
        description,
        data: PredefinedItemData::Generic {
            value_types,
            is_folder,
        },
        children,
    })
}

pub(super) fn parse_predefined_children(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<PredefinedItem>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "1" {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    let children = fields
        .iter()
        .skip(2)
        .take(count)
        .filter_map(|field| parse_predefined_item(field, type_index))
        .collect::<Vec<_>>();
    if children.len() == count {
        Some(children)
    } else {
        None
    }
}

pub(super) fn parse_predefined_type_value(
    value: &str,
    type_index: &BTreeMap<String, String>,
) -> Option<Vec<ConstantValueType>> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != r##""#""## {
        return None;
    }
    parse_metadata_type_pattern(fields.get(2)?, type_index)
}

pub(super) fn parse_predefined_uuid_value(value: &str) -> Option<String> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != r##""#""## {
        return None;
    }
    let ref_fields = split_1c_braced_fields(fields.get(2)?, 0)?;
    let uuid = ref_fields.get(1)?.trim();
    parse_uuid_field(uuid)
}

pub(super) fn parse_predefined_bool_value(value: &str) -> Option<bool> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != r#""B""# {
        return None;
    }
    parse_1c_bool_flag(fields.get(1)?.trim())
}

pub(super) fn parse_predefined_number_value(value: &str) -> Option<i64> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != r#""N""# {
        return None;
    }
    fields.get(1)?.trim().parse().ok()
}

fn parse_predefined_code_value(value: &str) -> Option<PredefinedItemCode> {
    if let Some(value) = parse_predefined_string_value(value) {
        return Some(PredefinedItemCode::Text(value));
    }

    let fields = split_1c_braced_fields(value, 0)?;
    if fields.len() != 2 || fields.first()?.trim() != r#""N""# {
        return None;
    }
    let value = fields.get(1)?.trim();
    is_xml_schema_decimal(value).then(|| PredefinedItemCode::Decimal(value.to_string()))
}

fn is_xml_schema_decimal(value: &str) -> bool {
    let value = value
        .strip_prefix('+')
        .or_else(|| value.strip_prefix('-'))
        .unwrap_or(value);
    let Some((integer, fraction)) = value.split_once('.') else {
        return !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
    };
    (!integer.is_empty() || !fraction.is_empty())
        && integer.bytes().all(|byte| byte.is_ascii_digit())
        && fraction.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod predefined_code_tests {
    use super::*;

    #[test]
    fn predefined_characteristic_preserves_absent_type_id() -> Result<()> {
        use ibcmd_metadata_model::metadata_model::{
            DescriptorContext, bodies_predefined, export::NamePass, xml::parse_element_tree,
        };

        let id = "30000000-0000-4000-8000-000000000009";
        let pattern = format!(r##"{{"Pattern",{{"#",{id}}}}}"##);
        let kind = "ChartOfCharacteristicTypes";
        let item = PredefinedItem {
            id: "20000000-0000-4000-8000-000000000004".into(),
            name: "State".into(),
            code: PredefinedItemCode::Text(String::new()),
            description: String::new(),
            data: PredefinedItemData::Generic {
                value_types: parse_metadata_type_pattern(&pattern, &BTreeMap::new()).unwrap(),
                is_folder: false,
            },
            children: Vec::new(),
        };
        let render = |names: Option<&NameIndex>| {
            format_predefined_data_xml(
                predefined_data_source_model(kind).unwrap(),
                std::slice::from_ref(&item),
                names,
                &BTreeMap::new(),
                None,
            )
        };
        let mut names = NameIndex::default();
        assert!(render(None).is_err());
        assert!(render(Some(&names)).is_err());
        names.set_absent_targets(
            Default::default(),
            NamePass::Incomplete {
                first_kind: kind,
                first_uuid: id.to_owned(),
                count: 1,
            },
        );
        assert!(render(Some(&names)).is_err());
        names.set_absent_targets(
            [id.to_owned()].into(),
            NamePass::Complete(Default::default()),
        );
        let error = render(Some(&names)).unwrap_err();
        assert!(error.to_string().contains(id));
        names.set_absent_targets(Default::default(), NamePass::Complete(Default::default()));
        let xml = render(Some(&names))?;
        let document = parse_element_tree(xml.as_bytes())?;
        let ty = document.path(&["Item", "Type"]).unwrap();
        assert_eq!(ty.children.len(), 1);
        let leaf = ty.child("TypeId").unwrap();
        assert_eq!(leaf.prefix, "v8");
        assert_eq!(leaf.text, id);
        let dir = crate::test_scratch::TestScratch::new("predefined-type-id");
        let path = dir.join("Example.xml");
        let body = bodies_predefined::predefined_path(&path);
        std::fs::create_dir_all(body.parent().unwrap())?;
        std::fs::write(body, xml)?;
        let owner = parse_element_tree(b"<ChartOfCharacteristicTypes><Properties><Name>Example</Name></Properties></ChartOfCharacteristicTypes>")?;
        let row = bodies_predefined::predefined_row(
            kind,
            &owner,
            &path,
            &DescriptorContext::standalone("2.20"),
        )?
        .unwrap();
        let stored = bodies_predefined::verified_characteristics(&owner, &row)?;
        let [leaf] = stored.as_slice() else {
            panic!("expected the single predefined characteristic");
        };
        assert_eq!(leaf.id, item.id);
        assert_eq!(
            leaf.pattern,
            ibcmd_metadata_model::metadata_model::brace::parse_row(pattern.as_bytes())?
        );
        Ok(())
    }

    fn format_item_code(kind: &str, code: PredefinedItemCode) -> String {
        let data = match kind {
            "Catalog" => PredefinedItemData::Generic {
                value_types: Vec::new(),
                is_folder: false,
            },
            "ChartOfAccounts" => PredefinedItemData::Account {
                account_type: PredefinedAccountType::Active,
                off_balance: false,
                order: String::new(),
                accounting_flags: Vec::new(),
                ext_dimension_types: Some(Vec::new()),
            },
            "ChartOfCalculationTypes" => PredefinedItemData::Calculation {
                action_period_is_base: false,
                displaced: Vec::new(),
                base: Vec::new(),
                leading: Vec::new(),
            },
            _ => unreachable!(),
        };
        let item = PredefinedItem {
            id: "cccccccc-cccc-4ccc-8ccc-cccccccccccc".to_string(),
            name: "Item".to_string(),
            code,
            description: String::new(),
            data,
            children: Vec::new(),
        };
        let chart_names = ChartOfAccountsPredefinedNames {
            ext_dimension_types_owner: Some("ChartOfCharacteristicTypes.Субконто".to_string()),
            accounting_flags: Vec::new(),
            ext_dimension_accounting_flags: Vec::new(),
        };
        format_predefined_data_xml(
            predefined_data_source_model(kind).unwrap(),
            &[item],
            None,
            &BTreeMap::new(),
            Some(&chart_names),
        )
        .unwrap()
    }

    #[test]
    fn numeric_catalog_code_is_emitted_as_xs_decimal() {
        let type_uuid = "ae135932-4f94-44df-92c1-c91f15a92848";
        let item_uuid = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
        let value = format!(
            "{{2,1,7,{{\"#\",{type_uuid},{{1,{item_uuid}}}}},{{\"B\",0}},\
             {{\"#\",{type_uuid},{{1,00000000-0000-0000-0000-000000000000}}}},\
             {{\"S\",\"Item\"}},{{\"N\",17}},{{\"S\",\"Description\"}},{{\"N\",0}},0}}"
        );
        let item = parse_predefined_item(&value, &BTreeMap::new()).unwrap();
        let xml = format_predefined_data_xml(
            predefined_data_source_model("Catalog").unwrap(),
            &[item],
            None,
            &BTreeMap::new(),
            None,
        )
        .unwrap();

        assert!(xml.contains(r#"<Code xsi:type="xs:decimal">17</Code>"#));
    }

    #[test]
    fn all_predefined_layouts_preserve_numeric_and_text_code_representation() {
        for kind in ["Catalog", "ChartOfAccounts", "ChartOfCalculationTypes"] {
            let numeric =
                format_item_code(kind, parse_predefined_code_value(r#"{"N",0}"#).unwrap());
            assert!(
                numeric.contains(r#"<Code xsi:type="xs:decimal">0</Code>"#),
                "{kind}: {numeric}"
            );

            let text =
                format_item_code(kind, parse_predefined_code_value(r#"{"S","A01"}"#).unwrap());
            assert!(text.contains("<Code>A01</Code>"), "{kind}: {text}");
            assert!(!text.contains(r#"<Code xsi:type="#), "{kind}: {text}");
        }
    }

    #[test]
    fn rejects_non_decimal_numeric_catalog_code() {
        for value in [
            r#"{"N",""}"#,
            r#"{"N",1e2}"#,
            r#"{"N",1.2.3}"#,
            r#"{"N",1,0}"#,
        ] {
            assert!(parse_predefined_code_value(value).is_none(), "{value}");
        }
    }
}

pub(super) fn parse_predefined_string_value(value: &str) -> Option<String> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != r#""S""# {
        return None;
    }
    fields
        .get(1)
        .and_then(|field| parse_1c_quoted_string_with_len(field.trim()))
        .map(|(value, _)| value)
}

pub(super) struct ExtPictureAsset {
    pub(super) content: Vec<u8>,
    pub(super) transparent_pixel: Option<(i32, i32)>,
}

pub(super) fn extract_ext_picture(bytes: &[u8]) -> Result<ExtPictureAsset> {
    let inflated = inflate_raw_deflate(bytes)?;
    if let Ok(text) = std::str::from_utf8(&inflated) {
        let transparent_pixel = extract_ext_picture_transparent_pixel(text);
        if let Some(payload) = extract_base64_payload(text) {
            let content = decode_base64_mime(payload).context("failed to decode picture base64")?;
            return Ok(ExtPictureAsset {
                content,
                transparent_pixel,
            });
        }
    }
    Ok(ExtPictureAsset {
        content: inflated,
        transparent_pixel: None,
    })
}

pub(super) fn extract_ext_picture_transparent_pixel(text: &str) -> Option<(i32, i32)> {
    let mut offset = skip_ascii_ws_at(text.trim_start_matches('\u{feff}'), 0);
    let text = text.trim_start_matches('\u{feff}');
    if text.as_bytes().get(offset) != Some(&b'{') {
        return None;
    }
    offset += 1;
    let first_comma = text[offset..].find(',')? + offset;
    offset = skip_ascii_ws_at(text, first_comma + 1);
    let transparent_end = scan_1c_braced_value(text, offset)?;
    let transparent_fields = split_1c_braced_fields(&text[offset..transparent_end], 0)?;
    if !parse_1c_bool_flag(transparent_fields.first()?.trim())? {
        return None;
    }
    let x = transparent_fields.get(2)?.trim().parse().ok()?;
    let y = transparent_fields.get(3)?.trim().parse().ok()?;
    Some((x, y))
}

pub(super) fn format_ext_picture_xml(
    file_name: &str,
    transparent_pixel: Option<(i32, i32)>,
    source_version: InfobaseConfigSourceVersion,
) -> String {
    let mut xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<ExtPicture xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{}\">\r\n\
\t<Picture>\r\n\
\t\t<xr:Abs>{file_name}</xr:Abs>\r\n\
\t\t<xr:LoadTransparent>{}</xr:LoadTransparent>\r\n",
        source_version.as_str(),
        xml_bool(transparent_pixel.is_some())
    );
    // `-1,-1` is the absence of a pixel; the load-transparent flag stays.
    if let Some((x, y)) = transparent_pixel
        && x >= 0
        && y >= 0
    {
        xml.push_str(&format!(
            "\t\t<xr:TransparentPixel x=\"{x}\" y=\"{y}\"/>\r\n"
        ));
    }
    xml.push_str(
        "\t</Picture>\r\n\
</ExtPicture>",
    );
    xml
}

pub(super) fn format_help_xml(pages: &[HelpPage]) -> String {
    let mut xml = String::from(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<Help xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.21\">\r\n",
    );
    for page in pages {
        xml.push_str("\t<Page>");
        xml.push_str(&escape_xml_text(&page.page));
        xml.push_str("</Page>\r\n");
    }
    xml.push_str("</Help>");
    xml
}

/// What a chart of accounts' own record says about the names its predefined
/// data has to spell out: the two flag collections in declaration order, and
/// the chart of characteristic types its ext dimensions come from.
pub(super) struct ChartOfAccountsPredefinedNames {
    ext_dimension_types_owner: Option<String>,
    accounting_flags: Vec<(String, String)>,
    ext_dimension_accounting_flags: Vec<(String, String)>,
}

pub(super) fn chart_of_accounts_predefined_names(
    text: &str,
    owner_uuid: &str,
    object_refs: &BTreeMap<String, String>,
) -> Result<ChartOfAccountsPredefinedNames> {
    let ext_dimension_types_owner =
        crate::mssql_dump::refs::chart_of_accounts_ext_dimension_types_reference(text, object_refs)
            .with_context(|| {
                format!("chart of accounts {owner_uuid} does not name its ext dimension types")
            })?;
    let named = |family: crate::mssql_dump::refs::ChartOfAccountsFlagFamily| {
        crate::mssql_dump::refs::chart_of_accounts_declared_flag_uuids(text, owner_uuid, family)
            .into_iter()
            .map(|uuid| {
                let reference = object_refs.get(&uuid).with_context(|| {
                    format!("missing metadata reference for declared {family:?} flag {uuid}")
                })?;
                Ok((uuid, reference.clone()))
            })
            .collect::<Result<Vec<_>>>()
    };
    Ok(ChartOfAccountsPredefinedNames {
        ext_dimension_types_owner,
        accounting_flags: named(crate::mssql_dump::refs::ChartOfAccountsFlagFamily::Accounting)?,
        ext_dimension_accounting_flags: named(
            crate::mssql_dump::refs::ChartOfAccountsFlagFamily::ExtDimensionAccounting,
        )?,
    })
}

fn truncate_predefined_text_codes(items: &mut [PredefinedItem], length: usize) {
    for item in items {
        if let PredefinedItemCode::Text(code) = &mut item.code
            && code.chars().count() > length
        {
            *code = code.chars().take(length).collect();
        }
        truncate_predefined_text_codes(&mut item.children, length);
    }
}

pub(super) fn format_predefined_data_xml(
    model: PredefinedDataSourceModel,
    items: &[PredefinedItem],
    names: Option<&NameIndex>,
    predefined_item_refs: &BTreeMap<String, String>,
    chart_names: Option<&ChartOfAccountsPredefinedNames>,
) -> Result<String> {
    let mut xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<PredefinedData xmlns=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"{}\" version=\"2.20\">\r\n",
        escape_xml_text(model.xsi_type)
    );
    if matches!(model.item_layout, PredefinedItemLayout::Account) && chart_names.is_none() {
        bail!("chart of accounts predefined data without its owner's declared names");
    }
    for item in items {
        push_predefined_item_xml(
            &mut xml,
            item,
            model.item_layout,
            names,
            predefined_item_refs,
            chart_names,
            1,
        )?;
    }
    xml.push_str("</PredefinedData>");
    Ok(xml)
}

pub(super) fn push_predefined_item_xml(
    xml: &mut String,
    item: &PredefinedItem,
    layout: PredefinedItemLayout,
    names: Option<&NameIndex>,
    predefined_item_refs: &BTreeMap<String, String>,
    chart_names: Option<&ChartOfAccountsPredefinedNames>,
    indent: usize,
) -> Result<()> {
    let tab = "\t".repeat(indent);
    xml.push_str(&format!(
        "{tab}<Item id=\"{}\">\r\n\
{tab}\t<Name>{}</Name>\r\n",
        escape_xml_text(&item.id),
        escape_xml_element_text(&item.name),
    ));
    match &item.code {
        PredefinedItemCode::Text(value) => {
            push_predefined_text_element(xml, &tab, "Code", value);
        }
        PredefinedItemCode::Decimal(value) => {
            xml.push_str(&format!(
                "{tab}\t<Code xsi:type=\"xs:decimal\">{}</Code>\r\n",
                escape_xml_element_text(value)
            ));
        }
    }
    push_predefined_text_element(xml, &tab, "Description", &item.description);

    match (&item.data, layout) {
        (
            PredefinedItemData::Generic {
                value_types,
                is_folder,
            },
            PredefinedItemLayout::Generic | PredefinedItemLayout::Characteristic,
        ) => {
            let type_xml = format_predefined_type_xml(value_types, indent + 1, names)?;
            if type_xml.is_empty() && matches!(layout, PredefinedItemLayout::Characteristic) {
                xml.push_str(&format!("{tab}\t<Type/>\r\n"));
            } else {
                xml.push_str(&type_xml);
            }
            xml.push_str(&format!(
                "{tab}\t<IsFolder>{}</IsFolder>\r\n",
                xml_bool(*is_folder)
            ));
        }
        (
            PredefinedItemData::Account {
                account_type,
                off_balance,
                order,
                accounting_flags,
                ext_dimension_types,
            },
            PredefinedItemLayout::Account,
        ) => {
            let account_type = match account_type {
                PredefinedAccountType::Active => "Active",
                PredefinedAccountType::Passive => "Passive",
                PredefinedAccountType::ActivePassive => "ActivePassive",
            };
            push_predefined_text_element(xml, &tab, "AccountType", account_type);
            push_predefined_text_element(xml, &tab, "OffBalance", xml_bool(*off_balance));
            push_predefined_text_element(xml, &tab, "Order", order);
            let chart_names = chart_names.with_context(|| {
                format!(
                    "predefined account {} without its chart's declared names",
                    item.id
                )
            })?;
            push_predefined_flags_xml(
                xml,
                "AccountingFlags",
                &chart_names.accounting_flags,
                accounting_flags,
                indent + 1,
            )?;
            if let Some(ext_dimension_types) = ext_dimension_types {
                push_predefined_ext_dimension_types_xml(
                    xml,
                    ext_dimension_types,
                    chart_names,
                    predefined_item_refs,
                    indent + 1,
                )?;
            }
        }
        (
            PredefinedItemData::Calculation {
                action_period_is_base,
                displaced,
                base,
                leading,
            },
            PredefinedItemLayout::Calculation,
        ) => {
            xml.push_str(&format!(
                "{tab}\t<ActionPeriodIsBase>{}</ActionPeriodIsBase>\r\n",
                xml_bool(*action_period_is_base)
            ));
            push_predefined_calculation_type_refs_xml(
                xml,
                "Displaced",
                displaced,
                predefined_item_refs,
                indent + 1,
            )?;
            push_predefined_calculation_type_refs_xml(
                xml,
                "Base",
                base,
                predefined_item_refs,
                indent + 1,
            )?;
            push_predefined_calculation_type_refs_xml(
                xml,
                "Leading",
                leading,
                predefined_item_refs,
                indent + 1,
            )?;
        }
        _ => bail!(
            "predefined item {} does not match its source model",
            item.id
        ),
    }

    if !item.children.is_empty() {
        xml.push_str(&format!("{tab}\t<ChildItems>\r\n"));
        for child in &item.children {
            push_predefined_item_xml(
                xml,
                child,
                layout,
                names,
                predefined_item_refs,
                chart_names,
                indent + 2,
            )?;
        }
        xml.push_str(&format!("{tab}\t</ChildItems>\r\n"));
    }
    xml.push_str(&format!("{tab}</Item>\r\n"));
    Ok(())
}

fn push_predefined_text_element(xml: &mut String, tab: &str, name: &str, value: &str) {
    if value.is_empty() {
        xml.push_str(&format!("{tab}\t<{name}/>\r\n"));
    } else {
        xml.push_str(&format!(
            "{tab}\t<{name}>{}</{name}>\r\n",
            escape_xml_element_text(value)
        ));
    }
}

/// Writes one `<AccountingFlags>` block against the owner's *declared* flags.
///
/// The stored rowset is not the authority for which flags exist, only for
/// their values: `uh` `МСФО` declares four accounting flags and stores columns
/// for two, `Международный` declares four and stores three, and both export
/// all four -- the ones with no column as `false`, each at its declaration
/// position. `Хозрасчетный` and `ssl` `_ДемоОсновной` store a column for every
/// declared flag and export them in the same order. A stored column the owner
/// no longer declares is unobserved on the stand and refuses the file rather
/// than being named or dropped.
fn push_predefined_flags_xml(
    xml: &mut String,
    element_name: &str,
    declared: &[(String, String)],
    stored: &[PredefinedFlag],
    indent: usize,
) -> Result<()> {
    let mut declared_positions = BTreeMap::new();
    for (position, (uuid, _)) in declared.iter().enumerate() {
        declared_positions.insert(uuid.as_str(), position);
    }
    let mut previous = None;
    let mut values = BTreeMap::new();
    for flag in stored {
        let position = declared_positions
            .get(flag.reference_uuid.as_str())
            .copied()
            .with_context(|| {
                format!(
                    "stored predefined flag {} is not declared by its owner",
                    flag.reference_uuid
                )
            })?;
        // Every stored column list of the stand runs in declaration order, and
        // a re-imported seed rebuilds it that way. A rowset that disagrees
        // would leave the emitted order unmeasured, so it refuses.
        if previous.is_some_and(|previous| previous >= position) {
            bail!(
                "stored predefined flag {} is out of its owner's declaration order",
                flag.reference_uuid
            );
        }
        previous = Some(position);
        values.insert(flag.reference_uuid.as_str(), flag.value);
    }

    if declared.is_empty() {
        xml.push_str(
            &ibcmd_schema::source_asset_storage_facts::empty_xml_element_line(indent, element_name),
        );
        return Ok(());
    }
    let tab = "\t".repeat(indent);
    xml.push_str(&format!("{tab}<{element_name}>\r\n"));
    for (uuid, reference) in declared {
        xml.push_str(&format!(
            "{tab}\t<Flag ref=\"{}\">{}</Flag>\r\n",
            escape_xml_text(reference),
            xml_bool(values.get(uuid.as_str()).copied().unwrap_or(false)),
        ));
    }
    xml.push_str(&format!("{tab}</{element_name}>\r\n"));
    Ok(())
}

fn push_predefined_ext_dimension_types_xml(
    xml: &mut String,
    ext_dimension_types: &[PredefinedExtDimensionType],
    chart_names: &ChartOfAccountsPredefinedNames,
    predefined_item_refs: &BTreeMap<String, String>,
    indent: usize,
) -> Result<()> {
    let tab = "\t".repeat(indent);
    if ext_dimension_types.is_empty() {
        xml.push_str(&format!("{tab}<ExtDimensionTypes/>\r\n"));
        return Ok(());
    }

    xml.push_str(&format!("{tab}<ExtDimensionTypes>\r\n"));
    for ext_dimension_type in ext_dimension_types {
        let owner = chart_names
            .ext_dimension_types_owner
            .as_deref()
            .with_context(|| {
                format!(
                    "predefined ext dimension type {} without its chart's ext dimension types owner",
                    ext_dimension_type.item_uuid
                )
            })?;
        // Scoped to the chart's own `<ExtDimensionTypes>` owner: a predefined
        // item uuid is unique only inside its owner, and `uh` stores
        // `23114858-dd43-4912-aa6c-cf52cfa4b660` under two charts of
        // characteristic types at once.
        let key = metadata_owner_value_reference_key(owner, &ext_dimension_type.item_uuid);
        let reference = predefined_item_refs.get(&key).with_context(|| {
            format!(
                "missing predefined item reference for ext dimension type {} of {owner}",
                ext_dimension_type.item_uuid
            )
        })?;
        xml.push_str(&format!(
            "{tab}\t<ExtDimensionType name=\"{}\">\r\n\
{tab}\t\t<Turnover>{}</Turnover>\r\n",
            escape_xml_text(reference),
            xml_bool(ext_dimension_type.turnover),
        ));
        push_predefined_flags_xml(
            xml,
            "AccountingFlags",
            &chart_names.ext_dimension_accounting_flags,
            &ext_dimension_type.accounting_flags,
            indent + 2,
        )?;
        xml.push_str(&format!("{tab}\t</ExtDimensionType>\r\n"));
    }
    xml.push_str(&format!("{tab}</ExtDimensionTypes>\r\n"));
    Ok(())
}

#[cfg(test)]
mod chart_of_accounts_predefined_tests {
    use super::*;

    const ITEM_TYPE: &str = "ae135932-4f94-44df-92c1-c91f15a92848";
    const EXT_DIMENSION_TYPE: &str = "acf6192e-81ca-46ef-93a6-5a6968b78663";
    const FLAG_ONE: &str = "11111111-1111-4111-8111-111111111111";
    const FLAG_TWO: &str = "22222222-2222-4222-8222-222222222222";
    const FLAG_THREE: &str = "33333333-3333-4333-8333-333333333333";
    const ACCOUNT: &str = "44444444-4444-4444-8444-444444444444";

    /// A rowset shaped like the stand's: seven fixed columns, `column_ids`
    /// worth of accounting flags, and the order column. The account row
    /// declares `declared_values` values, so a caller can stop it short of the
    /// schema exactly as the platform's own records do.
    ///
    /// Written with `%`-placeholders rather than `format!`: the layout is
    /// almost all braces.
    fn account_rowset(column_ids: &[(&str, &str)], declared_values: usize) -> (String, String) {
        let mut schema = String::new();
        schema.push_str(&(column_ids.len() + 8).to_string());
        schema.push_str(
            ",\r\n{0,\"\",{\"Pattern\",{\"#\",%I}},\"\",0},\
\r\n{1,\"\",{\"Pattern\",{\"S\"}},\"\",0},\
\r\n{2,\"\",{\"Pattern\",{\"S\",5,1}},\"\",0},\
\r\n{3,\"\",{\"Pattern\",{\"S\",120,1}},\"\",0},\
\r\n{4,\"\",{\"Pattern\",{\"N\"}},\"\",0},\
\r\n{5,\"\",{\"Pattern\",{\"B\"}},\"\",0},\
\r\n{6,\"\",{\"Pattern\"},\"\",0},\r\n",
        );
        for (id, uuid) in column_ids {
            schema.push_str(
                &"{%D,\"%U\",{\"Pattern\",{\"B\"}},\"\",0},\r\n"
                    .replace("%D", id)
                    .replace("%U", uuid),
            );
        }
        schema.push_str("{10000,\"\",{\"Pattern\",{\"S\",5,1}},\"\",0}\r\n");
        let schema = format!("{{{schema}}}").replace("%I", ITEM_TYPE);

        // Values 0..6 are the fixed columns, value 7 is the order column and
        // the flag values follow it -- the same permutation `uh` writes.
        let mut mappings = String::new();
        for index in 0..7 {
            mappings.push_str(&format!("{index},{index},"));
        }
        for (offset, (id, _)) in column_ids.iter().enumerate() {
            mappings.push_str(&format!("{},{id},", offset + 8));
        }
        mappings.push_str("7,10000,");

        // Seven values: reference, name, code, description, account type, off
        // balance, and an ext dimension rowset with no rows.
        let head = "{\"#\",%I,{1,%U}},{\"S\",\"%N\"},{\"S\",\"%C\"},{\"S\",\"%N\"},\
{\"N\",0},{\"B\",0},\
{\"#\",%E,{9,{2,{0,\"\",{\"Pattern\",{\"#\",%I}},\"\",0},\
{1,\"\",{\"Pattern\",{\"B\"}},\"\",0}},{2,2,0,0,1,1,{1,0},1,-1},{0,0}}}";
        let head = |uuid: &str, name: &str, code: &str| {
            head.replace("%I", ITEM_TYPE)
                .replace("%E", EXT_DIMENSION_TYPE)
                .replace("%U", uuid)
                .replace("%N", name)
                .replace("%C", code)
        };

        let mut account = format!("{{2,1,{declared_values},{}", head(ACCOUNT, "Счет", "01"));
        account.push_str(",{\"S\",\"01\"}");
        for _ in 8..declared_values {
            account.push_str(",{\"B\",1}");
        }
        account.push_str(",0}");
        let root = format!(
            "{{2,0,7,{},1,{{1,1,{account}}}}}",
            head("00000000-0000-0000-0000-000000000000", "Счета", "")
        );
        let rowset = format!("{{2,{},{mappings}{{1,1,{root}}}}}", column_ids.len() + 8);
        (schema, rowset)
    }

    fn names(declared: &[(&str, &str)]) -> ChartOfAccountsPredefinedNames {
        ChartOfAccountsPredefinedNames {
            ext_dimension_types_owner: Some("ChartOfCharacteristicTypes.Субконто".to_string()),
            accounting_flags: declared
                .iter()
                .map(|(uuid, name)| {
                    (
                        (*uuid).to_string(),
                        format!("ChartOfAccounts.План.AccountingFlag.{name}"),
                    )
                })
                .collect(),
            ext_dimension_accounting_flags: Vec::new(),
        }
    }

    fn emit(
        column_ids: &[(&str, &str)],
        declared_values: usize,
        declared: &[(&str, &str)],
    ) -> Result<String> {
        let (schema, rowset) = account_rowset(column_ids, declared_values);
        let items = parse_account_predefined_rowset(&schema, &rowset)
            .expect("the account rowset must read");
        format_predefined_data_xml(
            predefined_data_source_model("ChartOfAccounts").unwrap(),
            &items,
            None,
            &BTreeMap::new(),
            Some(&names(declared)),
        )
    }

    #[test]
    fn row_shorter_than_its_schema_writes_false_for_the_columns_it_omits() {
        // Nine values cover offsets 0..8: the seven fixed columns, the order
        // column and the first flag. The second flag's column exists and the
        // row stops before it. `accflag-seed1` is this shape, and the platform
        // writes `false` for exactly that flag.
        let xml = emit(
            &[("7", FLAG_ONE), ("8", FLAG_TWO)],
            9,
            &[(FLAG_ONE, "Первый"), (FLAG_TWO, "Второй")],
        )
        .unwrap();

        assert!(
            xml.contains(
                "<Flag ref=\"ChartOfAccounts.План.AccountingFlag.Первый\">true</Flag>\r\n"
            ),
            "{xml}"
        );
        assert!(
            xml.contains(
                "<Flag ref=\"ChartOfAccounts.План.AccountingFlag.Второй\">false</Flag>\r\n"
            ),
            "{xml}"
        );
    }

    #[test]
    fn declared_flag_without_a_stored_column_is_written_false_in_place() {
        // `uh` `МСФО` declares four accounting flags and stores two;
        // `Международный` declares four and stores three. Both export all
        // four, the unstored ones `false`, each at its declaration position.
        // On both the unstored flags trail the stored ones; the gap in the
        // middle used here is those two measured facts composed -- the value
        // of a flag with no column, and the position every flag takes.
        let xml = emit(
            &[("7", FLAG_ONE), ("8", FLAG_THREE)],
            10,
            &[
                (FLAG_ONE, "Первый"),
                (FLAG_TWO, "Второй"),
                (FLAG_THREE, "Третий"),
            ],
        )
        .unwrap();

        let flags = xml
            .lines()
            .filter(|line| line.contains("<Flag "))
            .map(str::trim)
            .collect::<Vec<_>>();
        assert_eq!(
            flags,
            [
                "<Flag ref=\"ChartOfAccounts.План.AccountingFlag.Первый\">true</Flag>",
                "<Flag ref=\"ChartOfAccounts.План.AccountingFlag.Второй\">false</Flag>",
                "<Flag ref=\"ChartOfAccounts.План.AccountingFlag.Третий\">true</Flag>",
            ],
            "{xml}"
        );
    }

    #[test]
    fn stored_flag_the_owner_no_longer_declares_refuses_the_file() {
        let error = emit(
            &[("7", FLAG_ONE), ("8", FLAG_TWO)],
            10,
            &[(FLAG_ONE, "Первый")],
        )
        .unwrap_err()
        .to_string();

        assert!(error.contains("is not declared by its owner"), "{error}");
    }

    #[test]
    fn stored_flags_out_of_declaration_order_refuse_the_file() {
        let error = emit(
            &[("7", FLAG_TWO), ("8", FLAG_ONE)],
            10,
            &[(FLAG_ONE, "Первый"), (FLAG_TWO, "Второй")],
        )
        .unwrap_err()
        .to_string();

        assert!(
            error.contains("out of its owner's declaration order"),
            "{error}"
        );
    }

    #[test]
    fn undefined_ext_dimension_types_omits_element_and_self_closes_empty_order_and_flags() {
        let schema = format!(
            "{{9,\
{{0,\"\",{{\"Pattern\",{{\"#\",{ITEM_TYPE}}}}},\"\",0}},\
{{1,\"\",{{\"Pattern\",{{\"S\"}}}},\"\",0}},\
{{2,\"\",{{\"Pattern\",{{\"S\",9,1}}}},\"\",0}},\
{{3,\"\",{{\"Pattern\",{{\"S\",25,1}}}},\"\",0}},\
{{4,\"\",{{\"Pattern\",{{\"N\"}}}},\"\",0}},\
{{5,\"\",{{\"Pattern\",{{\"B\"}}}},\"\",0}},\
{{6,\"\",{{\"Pattern\"}},\"\",0}},\
{{10000,\"\",{{\"Pattern\",{{\"S\"}}}},\"\",0}},\
{{20000,\"\",{{\"Pattern\",{{\"N\"}}}},\"\",0}}}}"
        );
        let rowset = format!(
            "{{2,9,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,10000,8,20000,\
{{1,1,{{2,0,8,{{\"#\",{ITEM_TYPE},{{1,00000000-0000-0000-0000-000000000000}}}},{{\"S\",\"Счета\"}},{{\"S\",\"\"}},{{\"S\",\"\"}},{{\"N\",0}},{{\"B\",0}},{{\"U\"}},{{\"S\",\"\"}},1,\
{{1,1,{{2,1,9,{{\"#\",{ITEM_TYPE},{{1,{ACCOUNT}}}}},{{\"S\",\"CovAccount\"}},{{\"S\",\"01\"}},{{\"S\",\"CovAccount\"}},{{\"N\",0}},{{\"B\",0}},{{\"U\"}},{{\"S\",\"\"}},{{\"N\",0}},0}}}}}}}},-1,1}}"
        );
        let items = parse_account_predefined_rowset(&schema, &rowset)
            .expect("rowset with undefined col 6 must decode");
        let chart_names = ChartOfAccountsPredefinedNames {
            ext_dimension_types_owner: None,
            accounting_flags: Vec::new(),
            ext_dimension_accounting_flags: Vec::new(),
        };
        let xml = format_predefined_data_xml(
            predefined_data_source_model("ChartOfAccounts").unwrap(),
            &items,
            None,
            &BTreeMap::new(),
            Some(&chart_names),
        )
        .unwrap();

        assert!(xml.contains("\t\t<Order/>\r\n"), "{xml}");
        assert!(xml.contains("\t\t<AccountingFlags/>\r\n"), "{xml}");
        assert!(!xml.contains("ExtDimensionTypes"), "{xml}");
    }

    #[test]
    fn non_empty_ext_dimension_types_without_owner_refuses_export() {
        let item = PredefinedItem {
            id: ACCOUNT.to_string(),
            name: "Account".to_string(),
            code: PredefinedItemCode::Text("01".to_string()),
            description: "Account".to_string(),
            data: PredefinedItemData::Account {
                account_type: PredefinedAccountType::Active,
                off_balance: false,
                order: String::new(),
                accounting_flags: Vec::new(),
                ext_dimension_types: Some(vec![PredefinedExtDimensionType {
                    item_uuid: FLAG_ONE.to_string(),
                    turnover: false,
                    accounting_flags: Vec::new(),
                }]),
            },
            children: Vec::new(),
        };
        let chart_names = ChartOfAccountsPredefinedNames {
            ext_dimension_types_owner: None,
            accounting_flags: Vec::new(),
            ext_dimension_accounting_flags: Vec::new(),
        };
        let error = format_predefined_data_xml(
            predefined_data_source_model("ChartOfAccounts").unwrap(),
            &[item],
            None,
            &BTreeMap::new(),
            Some(&chart_names),
        )
        .unwrap_err()
        .to_string();

        assert!(
            error.contains("without its chart's ext dimension types owner"),
            "{error}"
        );
    }
}

fn push_predefined_calculation_type_refs_xml(
    xml: &mut String,
    element_name: &str,
    item_uuids: &[String],
    predefined_item_refs: &BTreeMap<String, String>,
    indent: usize,
) -> Result<()> {
    if item_uuids.is_empty() {
        return Ok(());
    }
    let tab = "\t".repeat(indent);
    xml.push_str(&format!("{tab}<{element_name}>\r\n"));
    for item_uuid in item_uuids {
        let reference = predefined_item_refs.get(item_uuid).with_context(|| {
            format!("missing predefined calculation type reference {item_uuid}")
        })?;
        xml.push_str(&format!(
            "{tab}\t<CalculationType>{}</CalculationType>\r\n",
            escape_xml_text(reference),
        ));
    }
    xml.push_str(&format!("{tab}</{element_name}>\r\n"));
    Ok(())
}

pub(super) fn format_predefined_type_xml(
    value_types: &[ConstantValueType],
    indent: usize,
    names: Option<&NameIndex>,
) -> Result<String> {
    if value_types.is_empty() {
        return Ok(String::new());
    }
    let tab = "\t".repeat(indent);
    // The current-config prefix is numbered by the absolute element depth of the
    // `v8:Type` element it sits on, not by a constant: `PredefinedData` is 1, the
    // outermost `Item` is 2, its `Type` is 3 and the `v8:Type` inside it is 4,
    // and every `ChildItems`/`Item` pair below adds 2. All 466 occurrences in
    // 1C:УТ 11.5.27.75 follow it - 367 at depth 4, 68 at 6, 29 at 8 and 2 at 10.
    let prefix = format!("d{}p1", indent + 2);
    let mut xml = format!("{tab}<Type>\r\n");
    for value_type in value_types {
        match value_type {
            ConstantValueType::TypeId { type_id } => {
                if !names.is_some_and(|index| index.absent_type(type_id)) {
                    bail!("Predefined.xml contains an unresolved type id {type_id}");
                }
                xml.push_str(&ibcmd_1c_vocab::format_type_description_value_types_xml(
                    std::slice::from_ref(value_type),
                    &format!("{tab}\t"),
                ));
            }
            ConstantValueType::Reference { reference } if reference.starts_with("cfg:") => {
                xml.push_str(&format!(
                    "{tab}\t<v8:Type xmlns:{prefix}=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">{prefix}:{}</v8:Type>\r\n",
                    escape_xml_text(reference.trim_start_matches("cfg:"))
                ));
            }
            _ => {
                xml.push_str(&format!(
                    "{tab}\t<v8:Type>{}</v8:Type>\r\n",
                    metadata_type_xml_name(value_type)
                ));
            }
        }
    }
    // A predefined item's type carries the same qualifier blocks every other
    // `<Type>` in the tree does, written in the same order the shared metadata
    // emitter uses (`format_form_metadata_types_xml_with_indent`): number,
    // string, date. Only the string block had a writer here, so a predefined
    // item typed `xs:decimal` or `xs:dateTime` lost its qualifiers whole --
    // ERP УХ 3.2.12.6 `ChartsOfCharacteristicTypes/ПараметрыЗакупки` and
    // `.../РеквизитыЭлементовФинансовыхОтчетов` (number) and
    // `.../ТипыРеквизитовКомментариев` (date). No `<Type>` anywhere on the
    // stand carries two of the three blocks at once, so the order between them
    // is inherited from the shared emitter rather than observed here.
    if let Some((digits, fraction_digits, allowed_sign_flag)) =
        value_types.iter().find_map(|value_type| {
            if let ConstantValueType::Number {
                digits,
                fraction_digits,
                allowed_sign_flag,
            } = value_type
            {
                Some((*digits, *fraction_digits, *allowed_sign_flag))
            } else {
                None
            }
        })
    {
        xml.push_str(&format!("{tab}\t<v8:NumberQualifiers>\r\n"));
        xml.push_str(&format!("{tab}\t\t<v8:Digits>{digits}</v8:Digits>\r\n"));
        xml.push_str(&format!(
            "{tab}\t\t<v8:FractionDigits>{fraction_digits}</v8:FractionDigits>\r\n"
        ));
        xml.push_str(&format!(
            "{tab}\t\t<v8:AllowedSign>{}</v8:AllowedSign>\r\n",
            number_allowed_sign_xml(allowed_sign_flag)
        ));
        xml.push_str(&format!("{tab}\t</v8:NumberQualifiers>\r\n"));
    }
    if let Some((length, allowed_length_flag)) = value_types.iter().find_map(|value_type| {
        if let ConstantValueType::String {
            length: Some(length),
            allowed_length_flag,
        } = value_type
        {
            Some((*length, *allowed_length_flag))
        } else {
            None
        }
    }) {
        xml.push_str(&format!("{tab}\t<v8:StringQualifiers>\r\n"));
        xml.push_str(&format!("{tab}\t\t<v8:Length>{length}</v8:Length>\r\n"));
        xml.push_str(&format!(
            "{tab}\t\t<v8:AllowedLength>{}</v8:AllowedLength>\r\n",
            predefined_string_allowed_length_xml(allowed_length_flag)
        ));
        xml.push_str(&format!("{tab}\t</v8:StringQualifiers>\r\n"));
    }
    if let Some(date_fractions) = value_types.iter().find_map(|value_type| {
        if let ConstantValueType::DateTime { date_fractions } = value_type {
            Some(*date_fractions)
        } else {
            None
        }
    }) {
        xml.push_str(&format!("{tab}\t<v8:DateQualifiers>\r\n"));
        xml.push_str(&format!(
            "{tab}\t\t<v8:DateFractions>{date_fractions}</v8:DateFractions>\r\n"
        ));
        xml.push_str(&format!("{tab}\t</v8:DateQualifiers>\r\n"));
    }
    xml.push_str(&format!("{tab}</Type>\r\n"));
    Ok(xml)
}

pub(super) fn predefined_string_allowed_length_xml(value: u8) -> &'static str {
    match value {
        0 => "Fixed",
        _ => "Variable",
    }
}

pub(super) struct JobSchedule {
    begin_date: String,
    end_date: String,
    begin_time: String,
    end_time: String,
    completion_time: String,
    completion_interval: String,
    repeat_period_in_day: String,
    repeat_pause: String,
    week_day_in_month: String,
    day_in_month: String,
    week_days: Vec<String>,
    months: Vec<String>,
    weeks_period: String,
    days_repeat_period: String,
    detailed_daily_schedules: Vec<JobSchedule>,
}

pub(super) fn extract_schedule_xml(bytes: &[u8]) -> Result<String> {
    let inflated = inflate_raw_deflate(bytes)?;
    let text = String::from_utf8(inflated).context("schedule blob is not UTF-8")?;
    let schedule = parse_job_schedule_text(text.trim_start_matches('\u{feff}'))
        .context("failed to parse compact schedule")?;
    Ok(format_job_schedule_xml(&schedule))
}

/// Resolves one standalone-content item, or reports that the platform writes
/// no item for it.
///
/// A uuid this configuration stores must be nameable: failing to name it is a
/// gap in the reference index, so it stays fail-closed. A uuid that owns no
/// storage record at all is a stale entry of the list itself, and the platform
/// drops it from its own export.
fn standalone_content_item_reference<'a>(
    references: &'a StandaloneContentReferences,
    uuid: &str,
) -> Result<Option<&'a String>> {
    if let Some(reference) = references.object_refs.get(uuid) {
        return Ok(Some(reference));
    }
    if !references.storage_record_uuids.is_empty()
        && !references.storage_record_uuids.contains(uuid)
    {
        return Ok(None);
    }
    Err(anyhow::Error::new(SourceAssetRefusal::new(
        "standalone-content.reference-unresolved",
        MetadataSourceFailureClass::Unresolved,
        format!("standalone content reference not found: {uuid}"),
    )))
}

pub(super) fn extract_standalone_content_xml(
    bytes: &[u8],
    references: &StandaloneContentReferences,
) -> Result<Vec<u8>> {
    let inflated = inflate_raw_deflate(bytes).context("failed to inflate standalone content")?;
    let text = String::from_utf8(inflated).context("standalone content is not valid UTF-8")?;
    let fields = split_1c_braced_fields(text.trim_start_matches('\u{feff}'), 0)
        .ok_or_else(|| anyhow!("standalone content is not a 1C braced value"))?;
    if fields.first().map(|field| field.trim()) != Some("2") {
        bail!("standalone content has unsupported marker");
    }
    let count = fields
        .get(1)
        .and_then(|field| field.trim().parse::<usize>().ok())
        .ok_or_else(|| anyhow!("standalone content has invalid item count"))?;
    if fields.len() < 2 + count {
        bail!("standalone content item count exceeds field count");
    }

    let mut xml = String::from(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<StandaloneContent xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
    );
    let mut selected_uuids = fields
        .iter()
        .skip(2)
        .take(count)
        .map(|uuid| uuid.trim())
        .collect::<Vec<_>>();
    selected_uuids.sort_unstable();
    for uuid in selected_uuids {
        let Some(reference) = standalone_content_item_reference(references, uuid)? else {
            continue;
        };
        push_standalone_metadata_item_xml(&mut xml, "UsedItem", reference);
    }
    let mut index = 2 + count;
    let mut has_extended_sections = false;
    if let Some(child_count) = fields
        .get(index)
        .and_then(|field| field.trim().parse::<usize>().ok())
    {
        has_extended_sections = true;
        index += 1;
        if fields.len() < index + child_count {
            bail!("standalone content child item count exceeds field count");
        }
        let mut child_uuids = fields
            .iter()
            .skip(index)
            .take(child_count)
            .map(|uuid| uuid.trim())
            .collect::<Vec<_>>();
        child_uuids.sort_unstable();
        for uuid in child_uuids {
            let Some(reference) = standalone_content_item_reference(references, uuid)? else {
                continue;
            };
            push_standalone_metadata_item_xml(&mut xml, "UnusedItem", reference);
        }
        let mut trailing_uuids = fields
            .iter()
            .skip(index + child_count)
            .filter_map(|uuid| parse_non_zero_uuid(uuid.trim()))
            .collect::<Vec<_>>();
        trailing_uuids.sort_unstable();
        for uuid in trailing_uuids {
            let Some(reference) = standalone_content_item_reference(references, &uuid)? else {
                continue;
            };
            push_standalone_priority_item_xml(&mut xml, reference);
        }
        if child_count > 0 {
            xml.push_str(
                "\t<DataExchangeSettings>\r\n\
\t\t<ExchangeOnChangeData>true</ExchangeOnChangeData>\r\n\
\t\t<ExchangePeriod>300</ExchangePeriod>\r\n\
\t\t<TransactionCount>1000</TransactionCount>\r\n\
\t\t<InactiveNodesCleanupTimeout>0</InactiveNodesCleanupTimeout>\r\n\
\t</DataExchangeSettings>\r\n",
            );
        }
    }
    if has_extended_sections {
        xml.push_str("</StandaloneContent>");
    } else {
        xml.push_str("</StandaloneContent>\r\n");
    }
    Ok(xml.into_bytes())
}

pub(super) fn push_standalone_metadata_item_xml(xml: &mut String, tag: &str, reference: &str) {
    xml.push_str(&format!("\t<{tag}>\r\n"));
    xml.push_str(&format!(
        "\t\t<Metadata>{}</Metadata>\r\n",
        escape_xml_text(reference)
    ));
    xml.push_str(&format!("\t</{tag}>\r\n"));
}

pub(super) fn push_standalone_priority_item_xml(xml: &mut String, reference: &str) {
    xml.push_str("\t<PriorityItem>\r\n");
    xml.push_str(&format!(
        "\t\t<Metadata>{}</Metadata>\r\n",
        escape_xml_text(reference)
    ));
    xml.push_str("\t\t<Priority>LocalServer</Priority>\r\n");
    xml.push_str("\t</PriorityItem>\r\n");
}

pub(super) fn parse_job_schedule_text(text: &str) -> Option<JobSchedule> {
    let fields = split_1c_braced_fields(text, 0)?;
    parse_job_schedule_fields(&fields, true)
}

pub(super) fn parse_job_schedule_fields(
    fields: &[&str],
    include_details: bool,
) -> Option<JobSchedule> {
    let mut index = 0usize;
    let begin_date = format_1c_date(fields.get(index)?.trim())?;
    index += 1;
    let end_date = format_1c_date(fields.get(index)?.trim())?;
    index += 1;
    let begin_time = format_1c_time(fields.get(index)?.trim())?;
    index += 1;
    let end_time = format_1c_time(fields.get(index)?.trim())?;
    index += 1;
    let completion_time = format_1c_time(fields.get(index)?.trim())?;
    index += 1;
    let completion_interval = parse_schedule_number(fields.get(index)?)?;
    index += 1;
    let repeat_period_in_day = parse_schedule_number(fields.get(index)?)?;
    index += 1;
    let repeat_pause = parse_schedule_number(fields.get(index)?)?;
    index += 1;

    let week_days_count = fields.get(index)?.trim().parse::<usize>().ok()?;
    index += 1;
    let week_days = parse_schedule_number_list(fields, &mut index, week_days_count)?;

    let week_day_in_month = parse_schedule_number(fields.get(index)?)?;
    index += 1;
    let day_in_month = parse_schedule_number(fields.get(index)?)?;
    index += 1;

    let months_count = fields.get(index)?.trim().parse::<usize>().ok()?;
    index += 1;
    let months = parse_schedule_number_list(fields, &mut index, months_count)?;

    let weeks_period = parse_schedule_number(fields.get(index)?)?;
    index += 1;
    let days_repeat_period = parse_schedule_number(fields.get(index)?)?;
    index += 1;

    let detailed_daily_schedules = if include_details {
        let count = fields
            .get(index)
            .and_then(|field| field.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let mut schedules = Vec::with_capacity(count);
        index += usize::from(fields.get(index).is_some());
        for field in fields.iter().skip(index).take(count) {
            let detail_fields = split_1c_braced_fields(field, 0)?;
            schedules.push(parse_job_schedule_fields(&detail_fields, false)?);
        }
        schedules
    } else {
        Vec::new()
    };

    Some(JobSchedule {
        begin_date,
        end_date,
        begin_time,
        end_time,
        completion_time,
        completion_interval,
        repeat_period_in_day,
        repeat_pause,
        week_day_in_month,
        day_in_month,
        week_days,
        months,
        weeks_period,
        days_repeat_period,
        detailed_daily_schedules,
    })
}

pub(super) fn parse_schedule_number_list(
    fields: &[&str],
    index: &mut usize,
    count: usize,
) -> Option<Vec<String>> {
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        values.push(parse_schedule_number(fields.get(*index)?)?);
        *index += 1;
    }
    Some(values)
}

/// A compact-schedule slot holds a signed integer, not a digit string.
///
/// Census over the `Schedule.xml` files of the eight stand configurations:
/// `DayInMonth` is written 1441 times as `0`, 14 times as `1`, 6 times as `5`
/// and once as `-1` (`uh`'s `ScheduledJobs/ОтправкаРасхожденийВГО`). Refusing
/// the leading minus refused that whole schedule instead of the one slot.
pub(super) fn parse_schedule_number(value: &str) -> Option<String> {
    let value = value.trim();
    let digits = value.strip_prefix('-');
    if digits.is_some_and(str::is_empty) {
        return None;
    }
    if digits
        .unwrap_or(value)
        .chars()
        .all(|ch| ch.is_ascii_digit())
    {
        Some(value.to_string())
    } else {
        None
    }
}

pub(super) fn format_1c_date(value: &str) -> Option<String> {
    if value.len() != 14 || !value.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{}",
        &value[0..4],
        &value[4..6],
        &value[6..8]
    ))
}

pub(super) fn format_1c_time(value: &str) -> Option<String> {
    if value.len() != 14 || !value.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}:{}:{}",
        &value[8..10],
        &value[10..12],
        &value[12..14]
    ))
}

pub(super) fn format_job_schedule_xml(schedule: &JobSchedule) -> String {
    let mut xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<JobSchedule xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n\
\t<Schedule{}>\r\n",
        format_job_schedule_attrs(schedule)
    );
    push_job_schedule_lists_xml(&mut xml, "\t\t", schedule);
    for detail in &schedule.detailed_daily_schedules {
        xml.push_str(&format!(
            "\t\t<ent:DetailedDailySchedules{}>\r\n",
            format_job_schedule_attrs(detail)
        ));
        push_job_schedule_lists_xml(&mut xml, "\t\t\t", detail);
        xml.push_str("\t\t</ent:DetailedDailySchedules>\r\n");
    }
    xml.push_str("\t</Schedule>\r\n</JobSchedule>");
    xml
}

pub(super) fn format_job_schedule_attrs(schedule: &JobSchedule) -> String {
    format!(
        " BeginDate=\"{}\" EndDate=\"{}\" BeginTime=\"{}\" EndTime=\"{}\" CompletionTime=\"{}\" CompletionInterval=\"{}\" RepeatPeriodInDay=\"{}\" RepeatPause=\"{}\" WeekDayInMonth=\"{}\" DayInMonth=\"{}\" WeeksPeriod=\"{}\" DaysRepeatPeriod=\"{}\"",
        schedule.begin_date,
        schedule.end_date,
        schedule.begin_time,
        schedule.end_time,
        schedule.completion_time,
        schedule.completion_interval,
        schedule.repeat_period_in_day,
        schedule.repeat_pause,
        schedule.week_day_in_month,
        schedule.day_in_month,
        schedule.weeks_period,
        schedule.days_repeat_period
    )
}

pub(super) fn push_job_schedule_lists_xml(xml: &mut String, indent: &str, schedule: &JobSchedule) {
    push_job_schedule_list_xml(xml, indent, "WeekDays", &schedule.week_days);
    push_job_schedule_list_xml(xml, indent, "Months", &schedule.months);
}

pub(super) fn push_job_schedule_list_xml(
    xml: &mut String,
    indent: &str,
    name: &str,
    values: &[String],
) {
    if values.is_empty() {
        xml.push_str(&format!("{indent}<ent:{name}/>\r\n"));
    } else {
        xml.push_str(&format!(
            "{indent}<ent:{name}>{}</ent:{name}>\r\n",
            values.join(" ")
        ));
    }
}

#[cfg(test)]
mod help_attachment_tests {
    use super::*;
    use flate2::{Compression, write::DeflateEncoder};
    use std::io::Write;

    #[test]
    fn review_help_attachment_filename_sanitization_preserves_stored_html() {
        use std::io::Write;
        let html = r#"<img src="_files/Картинка1."><a href='_files/Картинка1.'>x</a><img src="_files/Картинка1.?v=1"><a href='_files/Картинка1.#anchor'>a</a><img src="_files/img.png">"#;
        let raw = format!(
            r#"{{5,1,"ru",{{#base64:{}}},2,"Картинка1.",0,{{#base64:iVBORw0K}},"img.png",0,{{#base64:iVBORw0K}}}}"#,
            ibcmd_1c_text::encode_base64(html.as_bytes())
        );
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(raw.as_bytes()).unwrap();
        let help = parse_help_blob(&encoder.finish().unwrap()).unwrap();
        assert_eq!(
            help.files
                .iter()
                .map(|f| f.file_name.as_str())
                .collect::<Vec<_>>(),
            ["Картинка1", "img.png"]
        );
        assert_eq!(
            String::from_utf8(help.pages[0].content.clone()).unwrap(),
            html
        );
    }

    #[test]
    fn review_help_attachment_names_preserve_native_urls_and_unrelated_text() {
        let html = concat!(
            "<img src=\"_files/Pic1.\"><a href='_files/Pic1.?v=1#part'>local</a>",
            "<a href=\"https://example.test/_files/Pic1.\">external</a>",
            "<img src=\"other_files/Pic1.\"><img src=\"notauuid_files/Pic1.\">",
            "<p>_files/Pic1. src=\"_files/Pic1.\"</p>",
            "<!-- <img src=\"_files/Pic1.\"> -->",
            "<script>const text='<img src=\"_files/Pic1.\">';</script>",
        );
        let raw = format!(
            r#"{{5,1,"ru",{{#base64:{}}},1,"Pic1.",0,{{#base64:iVBORw0K}}}}"#,
            ibcmd_1c_text::encode_base64(html.as_bytes())
        );
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(raw.as_bytes()).unwrap();
        let help = parse_help_blob(&encoder.finish().unwrap()).unwrap();
        assert_eq!(help.files[0].file_name, "Pic1");
        assert_eq!(help.pages[0].content, html.as_bytes());
    }

    #[test]
    fn parse_help_blob_strips_trailing_dot_from_extensionless_attachment_names() {
        let raw = r#"{5,1,"ru",{#base64:PGh0bWw+PC9odG1sPg==},2,"Картинка1.",0,{#base64:iVBORw0K},"img.png",0,{#base64:iVBORw0K}}"#;
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(raw.as_bytes()).unwrap();
        let compressed = encoder.finish().unwrap();

        let help = parse_help_blob(&compressed).expect("help blob parses");
        assert_eq!(help.files.len(), 2);
        assert_eq!(help.files[0].file_name, "Картинка1");
        assert_eq!(help.files[1].file_name, "img.png");
    }
}
