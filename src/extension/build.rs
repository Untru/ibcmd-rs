//! Source-only configuration-extension compilation.
//!
//! An extension uses the ordinary typed descriptor and body encoders, then
//! records which properties of each adopted object its XML controls. Its CFE
//! manifest is generated from the compiled packed rows, without a base image.
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::metadata_model::brace::{Brace, serialize_row};
use crate::metadata_model::xml::{Element, MetadataXml};
use crate::metadata_model::{DescriptorContext, ObjectXml};
use crate::mssql_dump::extension::InheritedHeader;
use anyhow::{Context, Result, anyhow, bail};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_core::storage::{
    MultipartIdentity, StorageKey, StoragePatch, StoragePatchEntry, StoragePatchOutcome,
    StoragePatchTarget, StorageProvenance,
};
use ibcmd_format_schema::extension_properties::{
    Meaning, allows_uncontrolled_property, checked_block, checked_common_form_link,
    control_for_xml, is_form_element, is_manual_check_property, meaning_for_state,
};
use ibcmd_format_schema::md_object::{
    ActionOnConfigurationExtensionChangeError, ActionOnConfigurationObjectMissing,
};
use std::collections::{BTreeMap, btree_map::Entry};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adopted_type_witness::{self, DescriptorOverrides};
use super::inherited_form_body::ProjectedForms;
use super::reference_cfe::ReferenceCfe;

pub(crate) mod source_equivalence;

#[derive(Debug)]
pub(crate) struct BuildIssue {
    pub code: &'static str,
    pub element: String,
    pub message: String,
}

#[derive(Debug)]
pub(crate) struct BuildFailures {
    pub issues: Vec<BuildIssue>,
    retained_export: Option<PathBuf>,
}

impl BuildFailures {
    pub fn summary(&self) -> String {
        let mut message = format!("extension build found {} errors", self.issues.len());
        if let Some(path) = &self.retained_export {
            message.push_str(&format!("; round-trip XML retained at {}", path.display()));
        }
        message
    }
}

impl fmt::Display for BuildFailures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.summary())?;
        for issue in &self.issues {
            write!(f, "\n{}: {}", issue.element, issue.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for BuildFailures {}

pub(crate) struct Compilation {
    pub patch: StoragePatch,
    pub retained: usize,
    pub source_files: usize,
    pub metadata_files: usize,
    pub asset_files: usize,
    pub non_source_files: usize,
    pub materialized_form_assets: Vec<String>,
    pub warnings: Vec<BuildIssue>,
}
#[cfg(test)]
fn patch(root: &Path, version: InfobaseConfigSourceVersion) -> Result<Compilation> {
    patch_with_context(root, version, None, None, None, None)
}

pub(crate) fn patch_with_context(
    root: &Path,
    version: InfobaseConfigSourceVersion,
    base_source: Option<&Path>,
    extension_source: Option<&Path>,
    source_cfe: Option<&Path>,
    edt_empty_subsystem_interfaces: Option<&BTreeMap<String, ObjectUuid>>,
) -> Result<Compilation> {
    patch_with_source_origin(
        root,
        version,
        base_source,
        extension_source,
        source_cfe,
        None,
        edt_empty_subsystem_interfaces,
    )
}

pub(crate) fn patch_with_context_in(
    root: &Path,
    version: InfobaseConfigSourceVersion,
    base_source: Option<&Path>,
    extension_source: Option<&Path>,
    scratch_parent: Option<&Path>,
) -> Result<Compilation> {
    patch_with_source_origin(
        root,
        version,
        base_source,
        extension_source,
        None,
        scratch_parent,
        None,
    )
}

fn patch_with_source_origin(
    root: &Path,
    version: InfobaseConfigSourceVersion,
    base_source: Option<&Path>,
    extension_source: Option<&Path>,
    source_cfe: Option<&Path>,
    scratch_parent: Option<&Path>,
    edt_empty_subsystem_interfaces: Option<&BTreeMap<String, ObjectUuid>>,
) -> Result<Compilation> {
    let base = base_source
        .map(|root| super::base_context::read(root, version))
        .transpose()?;
    let reference_cfe = source_cfe
        .map(|path| ReferenceCfe::load(path, root, version, base.as_ref()))
        .transpose()?
        .map(Arc::new);
    let prepared = adopted_type_witness::prepare(root, extension_source, base.as_ref(), version)?;
    let overrides = prepared.overrides;
    let mut issues = prepared
        .failures
        .iter()
        .map(|(path, error)| BuildIssue {
            code: if extension_source.is_some() {
                "extension_reference_invalid"
            } else {
                "extension_register_types_invalid"
            },
            element: path.clone(),
            message: error.clone(),
        })
        .collect::<Vec<_>>();
    let stage = match crate::mssql::empty_stage::prepare_empty_stage_with_source_origin(
        root,
        Some(version.as_str()),
        base.as_ref(),
        Some(&overrides),
        reference_cfe,
        edt_empty_subsystem_interfaces.is_some(),
    ) {
        Ok(stage) => stage,
        Err(error) if issues.is_empty() => return Err(error),
        Err(error) => {
            issues.push(BuildIssue {
                code: "extension_compile_context_invalid",
                element: "Configuration.xml".into(),
                message: format!("{error:#}"),
            });
            return Err(BuildFailures {
                issues,
                retained_export: None,
            }
            .into());
        }
    };
    if !stage.context.extension {
        bail!("CFE compilation requires an extension source package");
    }
    issues.extend(stage.failures().filter_map(|failure| {
        // Preparation already diagnosed the cause of the missing types.
        if prepared.failures.contains_key(&failure.source)
            && failure.family == "descriptor"
            && failure.error.contains("has no generated type ")
        {
            return None;
        }
        Some(BuildIssue {
            code: "extension_row_compile_failed",
            element: failure.source.clone(),
            message: format!("{}: {}", failure.family, failure.error),
        })
    }));
    let mut entries = BTreeMap::<String, Vec<u8>>::new();
    for row in stage.rows().filter(|row| row.family != "service") {
        match entries.entry(row.file_name.clone()) {
            Entry::Vacant(entry) => {
                entry.insert(row.blob.clone());
            }
            Entry::Occupied(entry) if *entry.get() != row.blob => issues.push(BuildIssue {
                code: "extension_row_conflict",
                element: row.source.clone(),
                message: format!("conflicting compiled extension row {}", row.file_name),
            }),
            Entry::Occupied(_) => {}
        }
    }
    if !issues.is_empty() {
        return Err(BuildFailures {
            issues,
            retained_export: None,
        }
        .into());
    }
    if let Some(interfaces) = edt_empty_subsystem_interfaces {
        append_empty_subsystem_interfaces(&mut entries, interfaces)?;
    }
    let identity = crate::mssql_extension_stage::ConfigInfoIdentity {
        storage_format: stage.context.facts.compatibility,
        configuration_id: uuid::Uuid::parse_str(&stage.context.facts.uuid)?,
        // Native XML import creates an unsigned descriptor, not an opaque
        // identity borrowed from another extension container.
        descriptor: Vec::new(),
        features: Vec::new(),
    };
    let rows = entries
        .iter()
        .map(|(n, b)| crate::mssql_extension_stage::ExtensionStageRow::new(n, b.clone()))
        .collect::<Vec<_>>();
    let manifest =
        crate::mssql_extension_stage::generate_container_configinfo_manifest(&identity, &rows)?;
    entries.insert(
        "configinfo".into(),
        crate::module_blob::deflate_raw(&manifest)?,
    );
    verify_source(
        root,
        &entries,
        version,
        base.as_ref(),
        &stage.context.descriptors,
        &overrides,
        &stage.projected_forms,
        scratch_parent,
    )?;
    let retained: usize = entries.values().map(Vec::len).sum();
    let patch = entries
        .into_iter()
        .map(|(name, bytes)| {
            Ok(StoragePatchEntry::new(
                StoragePatchTarget::new(
                    StorageKey::new(&name)?,
                    MultipartIdentity::single(),
                    StorageProvenance::new(&format!("bootstrap:cfe:{name}"))?,
                ),
                StoragePatchOutcome::compiled(bytes)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let metadata_files = stage.objects.len();
    let non_source_files = stage
        .tree_files
        .iter()
        .filter(|p| {
            p.file_name().is_some_and(|p| p == "ConfigDumpInfo.xml")
                || p.components().any(|c| c.as_os_str() == ".ibcmd")
        })
        .count();
    let source_files = stage.tree_files.len() - non_source_files;
    let materialized_form_assets = stage
        .projected_forms
        .keys()
        .map(|path| {
            path.strip_prefix(root)
                .map(|path| path.to_string_lossy().replace('\\', "/"))
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut warnings = stage
        .warnings()
        .map(|warning| BuildIssue {
            code: warning.code,
            element: warning.element.clone(),
            message: warning.message.clone(),
        })
        .collect::<Vec<_>>();
    warnings.sort_by(|left, right| {
        (left.element.as_str(), left.code, left.message.as_str()).cmp(&(
            right.element.as_str(),
            right.code,
            right.message.as_str(),
        ))
    });
    Ok(Compilation {
        patch: StoragePatch::with_retained_byte_limit(patch, retained.saturating_mul(2))?,
        retained,
        source_files,
        metadata_files,
        asset_files: source_files.saturating_sub(metadata_files),
        non_source_files,
        materialized_form_assets,
        warnings,
    })
}

/// Native Designer XML omits the file for a stored command interface with no sections.
fn append_empty_subsystem_interfaces(
    entries: &mut BTreeMap<String, Vec<u8>>,
    interfaces: &BTreeMap<String, ObjectUuid>,
) -> Result<()> {
    use crate::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
    use ibcmd_compiler_families::compiler::bodies::command_interface::{
        CommandInterfaceModel, command_interface_plaintext,
    };

    let route = SourceAssetRegistry
        .route("Subsystem", SourceAssetRole::CommandInterface)
        .context("missing Subsystem command-interface route")?;
    for (source, id) in interfaces {
        let owner = id.to_string();
        if !entries.contains_key(&owner) {
            bail!("missing compiled Subsystem descriptor for {source}");
        }
        let Entry::Vacant(row) = entries.entry(format!("{owner}{}", route.suffix())) else {
            bail!("conflicting Subsystem command-interface body for {source}");
        };
        row.insert(crate::module_blob::deflate_raw(
            &command_interface_plaintext(&CommandInterfaceModel::default())?,
        )?);
    }
    Ok(())
}

/// Compile an extension descriptor without a reference archive.
#[cfg(test)]
pub(crate) fn compile_descriptor(
    kind: &str,
    path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Vec<u8>> {
    compile_descriptor_with_reference(kind, path, xml, context, None, "").map(|(bytes, _)| bytes)
}

/// Extension descriptor compilation with optional reference `.cfe` preservation
/// of uncontrolled adopted-object properties and explicit limitation warnings
/// whenever missing adopted properties had to be synthesized from defaults.
pub(crate) fn compile_descriptor_with_reference(
    kind: &str,
    path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
    reference_cfe: Option<&ReferenceCfe>,
    relative: &str,
) -> Result<(Vec<u8>, Vec<BuildIssue>)> {
    crate::metadata_model::validate_orphan_characteristics_source(kind, xml, context)?;
    let doc = MetadataXml::parse(xml)?;
    let original = doc.object()?;
    let mut element = original.clone();
    normalize_values(&mut element);

    let uuid = original
        .attr("uuid")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let name = original
        .path(&["Properties", "Name"])
        .map(|e| e.text.clone())
        .unwrap_or_default();
    let mut warnings = Vec::new();
    let mut inherited = BTreeMap::new();

    if kind != "Configuration" && has_adopted_nodes(&element) {
        let mut found_in_reference = false;
        if let Some(ref_cfe) = reference_cfe {
            let extended_uuid = original
                .path(&["Properties", "ExtendedConfigurationObject"])
                .map(|e| e.text.as_str());
            if let Some(reference) =
                ref_cfe.decode_adopted_object(kind, &uuid, is_adopted(&element), extended_uuid)?
            {
                found_in_reference = true;
                merge_uncontrolled_properties(
                    &mut element,
                    &reference.element,
                    &reference.inherited,
                    &mut inherited,
                )?;
            }
        }
        let mut synthesized = fill_uncontrolled(&mut element);
        if matches!(kind, "CommonForm" | "Form")
            && is_adopted(&element)
            && element.path(&["Properties", "FormType"]).is_none()
        {
            if kind == "CommonForm"
                && let Some(main_uuid) = super::inherited_form_body::adopted_form_base_uuid(xml)?
                && let Some(form_type) = context.source.external_common_form_type(&main_uuid)
            {
                element
                    .children
                    .iter_mut()
                    .find(|field| field.name == "Properties")
                    .context("CommonForm Properties")?
                    .children
                    .push(Element {
                        name: "FormType".into(),
                        text: form_type.into(),
                        ..Default::default()
                    });
            } else {
                let inferred = if path
                    .parent()
                    .and_then(|dir| {
                        path.file_stem()
                            .map(|stem| dir.join(stem).join("Ext/Form.xml"))
                    })
                    .is_some_and(|form_xml| form_xml.is_file())
                {
                    "Managed"
                } else {
                    "Ordinary"
                };
                element
                    .children
                    .iter_mut()
                    .find(|field| field.name == "Properties")
                    .context("Form Properties")?
                    .children
                    .push(Element {
                        name: "FormType".into(),
                        text: inferred.into(),
                        ..Default::default()
                    });
                synthesized.push("FormType".to_owned());
            }
        }
        if kind == "Constant"
            && is_adopted(&element)
            && element.path(&["Properties", "Type"]).is_none()
        {
            let has_inherited = element
                .path(&["Properties", "ExtendedConfigurationObject"])
                .map(|node| node.text.trim().to_ascii_lowercase())
                .is_some_and(|base_id| {
                    context
                        .index
                        .external_constant_patterns
                        .contains_key(&base_id)
                });
            if !has_inherited {
                // Native 8.3.27/8.5.4 XML import without a matching base constant
                // stores the default String(10, Variable) pattern while keeping
                // Type out of the adoption header.
                element
                    .children
                    .iter_mut()
                    .find(|e| e.name == "Properties")
                    .context("Constant Properties")?
                    .children
                    .push(Element {
                        name: "Type".into(),
                        children: vec![
                            Element {
                                name: "Type".into(),
                                text: "xs:string".into(),
                                ..Default::default()
                            },
                            Element {
                                name: "StringQualifiers".into(),
                                children: vec![
                                    Element {
                                        name: "Length".into(),
                                        text: "10".into(),
                                        ..Default::default()
                                    },
                                    Element {
                                        name: "AllowedLength".into(),
                                        text: "Variable".into(),
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    });
                synthesized.push("Type".to_owned());
            }
        }
        if kind == "Language" && element.path(&["Properties", "LanguageCode"]).is_none() {
            element
                .children
                .iter_mut()
                .find(|e| e.name == "Properties")
                .context("Language Properties")?
                .children
                .push(Element {
                    name: "LanguageCode".into(),
                    ..Default::default()
                });
            synthesized.push("LanguageCode".to_owned());
        }
        if !synthesized.is_empty() {
            let preview = format_synthesized_properties(&synthesized);
            let reason = if reference_cfe.is_none() {
                "and no --source-cfe was provided; synthetic defaults were used. Pass --source-cfe <original.cfe> to preserve original native properties."
            } else if !found_in_reference {
                "and this object is absent from --source-cfe; synthetic defaults were used."
            } else {
                "not present in --source-cfe; synthetic defaults were used."
            };
            warnings.push(BuildIssue {
                code: "adopted_properties_synthesized",
                element: if relative.is_empty() {
                    path.to_string_lossy().replace('\\', "/")
                } else {
                    relative.to_owned()
                },
                message: format!(
                    "adopted {kind} `{name}` ({uuid}) omits uncontrolled native properties in XML ({preview}) {reason}"
                ),
            });
        }
    } else {
        let _ = fill_uncontrolled(&mut element);
        if kind == "Language" && element.path(&["Properties", "LanguageCode"]).is_none() {
            element
                .children
                .iter_mut()
                .find(|e| e.name == "Properties")
                .context("Language Properties")?
                .children
                .push(Element {
                    name: "LanguageCode".into(),
                    ..Default::default()
                });
        }
    }
    if kind == "Configuration" && !is_extension_root(original) {
        bail!("missing extension purpose or implicit patch markers");
    }
    let object = ObjectXml {
        element: &element,
        kind,
        uuid,
        name,
        path,
    };
    // Validate the original extension state before the general XML codec
    // can mask a missing controlled-property identifier.
    let mut headers = BTreeMap::new();
    collect_headers(original, context, &inherited, &mut headers)?;
    let mut row = crate::metadata_model::compile_object(&object, context)?;
    if kind == ibcmd_format_schema::functional_options_parameter::KIND {
        check_parameter_use(&mut row, is_adopted(original))?;
    }
    if kind == "Configuration" {
        let module = original
            .child("InternalInfo")
            .context("Configuration InternalInfo")?
            .children_named("ContainedObject")
            .find(|e| {
                e.child_text("ClassId") == Some(crate::metadata_model::root::MODULE_GROUP_CLASS_ID)
            })
            .and_then(|e| e.child_text("ObjectId"))
            .context("configuration module group")?;
        if let Some(header) = headers.remove(&object.uuid) {
            headers.insert(module.to_string(), header);
        }
    }
    replace_headers(&mut row, &headers)?;
    let row = crate::metadata_model::descriptor_for_dialect(row, &context.version);
    Ok((serialize_row(&row), warnings))
}

// The ordinary compact encoder emits {0} for an empty Use. Only an adopted
// parameter can omit the IDs in an extension, with an explicit zero count.
fn check_parameter_use(row: &mut Brace, adopted: bool) -> Result<()> {
    use ibcmd_format_schema::{SlotAccounting, functional_options_parameter as parameter};

    let Some([_, Brace::List(fields), _]) = row.as_list_mut().map(Vec::as_mut_slice) else {
        bail!("invalid FunctionalOptionsParameter descriptor")
    };
    let revision = parameter::BASE.revision;
    let list = revision
        .slots
        .iter()
        .zip(fields)
        .find(|(slot, _)| **slot == SlotAccounting::Field(parameter::F_USE))
        .and_then(|(_, field)| field.as_list_mut())
        .context("missing FunctionalOptionsParameter.Use list")?;
    let compact = matches!(list.as_slice(), [tag] if tag.as_atom() == Some("0"));
    let counted = matches!(list.as_slice(), [tag, count] if tag.as_atom() == Some("0") && count.as_atom() == Some("0"));
    if !adopted && (compact || counted) {
        bail!("own FunctionalOptionsParameter.Use requires a reference");
    }
    if compact {
        list.push(Brace::num(0));
    }
    Ok(())
}

fn normalize_values(e: &mut Element) {
    // An extended type without a checked value lives entirely in the
    // adoption header. Only clear its slot in the ordinary codec's copy.
    if is_adopted(e)
        && let Some(info) = e.child("InternalInfo")
    {
        let extended = info
            .children_named("PropertyState")
            .filter(|state| {
                matches!(
                    state.child_text("State"),
                    Some("MultiState" | "CheckedManual")
                )
            })
            .filter_map(|state| state.child_text("Property"))
            .filter(|name| matches!(*name, "Type" | "CommandParameterType"))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if let Some(properties) = e.children.iter_mut().find(|c| c.name == "Properties") {
            for prop in &mut properties.children {
                if extended.contains(&prop.name)
                    && matches!(prop.children.as_slice(), [value] if value.name == "ExtendValue")
                {
                    prop.children.clear();
                }
            }
        }
    }
    for child in &mut e.children {
        normalize_values(child);
    }
    if let Some(check) = e.child("CheckValue").cloned() {
        let name = e.name.clone();
        *e = check;
        e.name = name;
    }
}
fn property_control(kind: &str, name: &str) -> Result<(&'static str, u8)> {
    control_for_xml(kind, name).ok_or_else(|| {
        anyhow!("{kind} property {name} has no evidenced extension property identifier")
    })
}
fn collect_headers(
    e: &Element,
    ctx: &DescriptorContext,
    inherited: &BTreeMap<String, InheritedHeader>,
    out: &mut BTreeMap<String, (bool, Vec<Brace>)>,
) -> Result<()> {
    if let Some(p) = e.child("Properties") {
        if p.child_text("ObjectBelonging") == Some("Adopted") {
            let uuid = e
                .attr("uuid")
                .context("adopted object uuid")?
                .to_ascii_lowercase();
            let v4 = ctx.version == ibcmd_platform::XmlFormat::V2_22.as_str();
            let action_on_missing = match p.child_text("ActionOnConfigurationObjectMissing") {
                Some(_) if !v4 => bail!(
                    "adopted {} {uuid}: ActionOnConfigurationObjectMissing requires XML 2.22",
                    e.name
                ),
                Some(value) => ActionOnConfigurationObjectMissing::from_xml(value)
                    .with_context(|| {
                        format!(
                            "adopted {} {uuid}: invalid ActionOnConfigurationObjectMissing `{value}`",
                            e.name
                        )
                    })?,
                None => ActionOnConfigurationObjectMissing::Auto,
            };
            let hidden = inherited.get(&uuid);
            let mut states = BTreeMap::<String, u8>::new();
            // Explicit XML controls below replace any inherited state for the same GUID.
            if let Some(header) = hidden {
                for guid in &header.uncontrolled {
                    if !allows_uncontrolled_property(&e.name, guid) {
                        bail!(
                            "--source-cfe adopted {} {uuid}: unexpected uncontrolled property {guid}",
                            e.name
                        );
                    }
                    states.insert(guid.clone(), 0);
                }
            }
            let fixed_root = [
                "Synonym",
                "ConfigurationExtensionPurpose",
                "KeepMappingToExtendedConfigurationObjectsByIDs",
                "DefaultExtensionPropertyCheckAction",
                "TypeReductionByConfigurationExtensionMode",
                "ActionOnExtendedConfigurationObjectsMissing",
                "NamePrefix",
                "ConfigurationExtensionCompatibilityMode",
                "ScriptVariant",
                "Vendor",
                "Version",
                "Caption",
                "ShortCaption",
                "BriefInformation",
                "DetailedInformation",
                "Copyright",
                "VendorInformationAddress",
                "ConfigurationInformationAddress",
            ];
            for prop in &p.children {
                if v4
                    && prop.name == "ActionOnConfigurationExtensionChangeError"
                    && (is_form_element(&e.name) || e.name == "CommonTemplate")
                {
                    ActionOnConfigurationExtensionChangeError::from_xml(&prop.text).with_context(
                        || {
                            format!(
                                "adopted {} {uuid}: invalid {} `{}`",
                                e.name, prop.name, prop.text
                            )
                        },
                    )?;
                    continue;
                }
                if matches!(
                    prop.name.as_str(),
                    "ObjectBelonging" | "Name" | "Comment" | "ActionOnConfigurationObjectMissing"
                ) || (e.name == "Document" && prop.name == "RegisterRecords")
                    || (matches!(e.name.as_str(), "Template" | "CommonTemplate")
                        && prop.name == "TemplateType")
                    || ibcmd_format_schema::extension_properties::adopted_omitted_properties(
                        &e.name,
                    )
                    .contains(&prop.name.as_str())
                    || (e.name == "Configuration" && fixed_root.contains(&prop.name.as_str()))
                {
                    continue;
                }
                let (id, state) = property_control(&e.name, &prop.name)?;
                states.insert(id.to_owned(), state);
            }
            let mut widened = Vec::new();
            let mut manual_checks = Vec::new();
            if let Some(info) = e.child("InternalInfo") {
                for s in info.children_named("PropertyState") {
                    let name = s.child_text("Property").context("property state name")?;
                    let state = s.child_text("State").context("property state value")?;
                    let (id, _) = property_control(&e.name, name)?;
                    let code = match state {
                        "Extended" => 3,
                        "Notify"
                            if (e.name == "EventSubscription" && name == "Source")
                                || (ibcmd_schema::extension_extended_object_notify_supported(
                                    &e.name,
                                ) && name == "ExtendedConfigurationObject")
                                || meaning_for_state(&e.name, id, 4).is_some_and(|meaning| {
                                    matches!(meaning, Meaning::PropertyWithState(_))
                                        || checked_block(&e.name, meaning)
                                }) =>
                        {
                            4
                        }
                        "MultiState" => {
                            if p.child(name).and_then(|p| p.child("CheckValue")).is_some() {
                                2
                            } else {
                                3
                            }
                        }
                        "Controlled" | "Checked" => 2,
                        "CheckedManual" => {
                            if !v4 {
                                bail!(
                                    "adopted {} {uuid}: CheckedManual property state requires XML 2.22",
                                    e.name
                                );
                            }
                            let meaning = meaning_for_state(&e.name, id, 2);
                            let block = meaning.is_some_and(|m| checked_block(&e.name, m));
                            if !(block
                                || meaning.is_some_and(is_manual_check_property)
                                || meaning.is_some_and(|m| checked_common_form_link(&e.name, m)))
                            {
                                bail!(
                                    "adopted {} {uuid}: unsupported CheckedManual property {name}",
                                    e.name
                                );
                            }
                            let prop = p.child(name);
                            if !block && prop.is_none() {
                                bail!(
                                    "adopted {} {uuid}: CheckedManual property {name} has no XML value",
                                    e.name
                                );
                            }
                            if !manual_checks.iter().any(|known: &String| known == id) {
                                manual_checks.push(id.to_owned());
                            }
                            if prop.is_some_and(|prop| {
                                prop.child("ExtendValue").is_some()
                                    && prop.child("CheckValue").is_none()
                            }) {
                                3
                            } else {
                                2
                            }
                        }
                        other => bail!("unsupported extension property state {other}"),
                    };
                    if meaning_for_state(&e.name, id, code).is_none() {
                        bail!(
                            "unsupported extension property state {state} for {}.{name} ({id})",
                            e.name
                        );
                    }
                    states.insert(id.into(), code);
                    if state == "MultiState"
                        || (state == "CheckedManual"
                            && p.child(name).and_then(|p| p.child("ExtendValue")).is_some())
                    {
                        let prop = p.child(name).context("extended property")?;
                        let value = prop
                            .child("ExtendValue")
                            .context("extended property ExtendValue")?;
                        match name {
                            "Type" | "CommandParameterType" => {
                                let mut value = value.clone();
                                value.name = name.into();
                                widened.push((
                                    id,
                                    crate::brace_list![
                                        Brace::str("#"),
                                        Brace::uuid("f5c65050-3bbb-11d5-b988-0050bae0a95d"),
                                        crate::metadata_model::types::type_pattern(
                                            Some(&value),
                                            ctx
                                        )?
                                    ],
                                ));
                            }
                            _ => bail!("unsupported widened extension property {name}"),
                        }
                    }
                }
            }
            let mut tail = vec![Brace::num(1), Brace::num(states.len() as i64)];
            for (id, state) in states {
                tail.push(Brace::uuid(&id));
                tail.push(Brace::num(state as i64));
            }
            tail.push(Brace::uuid(
                p.child_text("ExtendedConfigurationObject")
                    .or_else(|| hidden.and_then(|header| header.implicit_base.as_deref()))
                    .unwrap_or(crate::metadata_model::brace::NIL_UUID),
            ));
            tail.push(Brace::num(widened.len() as i64));
            for (id, value) in widened {
                tail.extend([Brace::uuid(id), Brace::num(3), value]);
            }
            if v4 {
                tail.push(Brace::num(manual_checks.len() as i64));
                for id in &manual_checks {
                    tail.push(Brace::uuid(id));
                }
                tail.push(Brace::atom(action_on_missing.brace_code()));
            }
            out.insert(uuid, (v4, tail));
        }
    }
    for c in &e.children {
        if c.name == "ChildObjects" {
            for child in &c.children {
                collect_headers(child, ctx, inherited, out)?;
            }
        }
    }
    Ok(())
}
fn replace_headers(row: &mut Brace, headers: &BTreeMap<String, (bool, Vec<Brace>)>) -> Result<()> {
    let Some(fields) = row.as_list_mut() else {
        return Ok(());
    };
    if matches!(fields.first().and_then(Brace::as_atom), Some("3" | "4"))
        && fields
            .get(1)
            .and_then(|n| n.at(&[0]))
            .and_then(Brace::as_atom)
            == Some("1")
    {
        if let Some(uuid) = fields
            .get(1)
            .and_then(|n| n.at(&[2]))
            .and_then(Brace::as_atom)
        {
            if let Some((v4, tail)) = headers.get(uuid) {
                fields.truncate(5);
                if *v4 {
                    fields[0] = Brace::atom("4");
                }
                fields.extend(tail.clone());
                return Ok(());
            }
        }
    }
    for f in fields {
        replace_headers(f, headers)?;
    }
    Ok(())
}

/// Trees produced from sparse EDT extensions before the default was emitted
/// can lack the purpose. Require the extension markers together. An explicit
/// but invalid purpose must still reach the regular validation.
fn implicit_patch_root(object: &Element) -> bool {
    object.name == "Configuration"
        && is_adopted(object)
        && object.child("Properties").is_some_and(|p| {
            p.child("ConfigurationExtensionPurpose").is_none()
                && p.child_text("ConfigurationExtensionCompatibilityMode")
                    .is_some_and(|mode| !mode.trim().is_empty())
        })
}

pub(crate) fn is_extension_root(object: &Element) -> bool {
    object
        .path(&["Properties", "ConfigurationExtensionPurpose"])
        .is_some()
        || implicit_patch_root(object)
}

pub(crate) fn is_adopted(object: &Element) -> bool {
    object
        .path(&["Properties", "ObjectBelonging"])
        .is_some_and(|property| property.text.trim() == "Adopted")
}

fn has_adopted_nodes(object: &Element) -> bool {
    if is_adopted(object) {
        return true;
    }
    object
        .children
        .iter()
        .filter(|child| child.name == "ChildObjects")
        .flat_map(|group| group.children.iter())
        .any(has_adopted_nodes)
}

fn format_synthesized_properties(names: &[String]) -> String {
    const LIMIT: usize = 6;
    if names.len() <= LIMIT {
        names.join(", ")
    } else {
        format!(
            "{} (+{} more)",
            names[..LIMIT].join(", "),
            names.len() - LIMIT
        )
    }
}

/// Preserves uncontrolled native properties of adopted objects and adopted
/// child objects (matched by UUID) from a verified reference CFE element while
/// keeping every explicit XML override and every `<ChildObjects>` addition,
/// edit, or removal.
fn merge_uncontrolled_properties(
    target: &mut Element,
    reference: &Element,
    stored: &BTreeMap<String, InheritedHeader>,
    inherited: &mut BTreeMap<String, InheritedHeader>,
) -> Result<()> {
    if is_adopted(target) && target.name != "Configuration" {
        // Only carry bindings across matched nodes under the same owner.
        // Adding the UUID to Properties would also turn on property control.
        let id = target
            .attr("uuid")
            .context("adopted object uuid")?
            .to_ascii_lowercase();
        if let Some(header) = stored.get(&id) {
            if let Some(base) = header.implicit_base.as_deref()
                && let Some(explicit) = target.path(&["Properties", "ExtendedConfigurationObject"])
                && !explicit.text.trim().eq_ignore_ascii_case(base)
            {
                bail!(
                    "--source-cfe adopted {} ({id}) has a different base identity",
                    target.name
                );
            }
            inherited.insert(id, header.clone());
        }
        if let (Some(target_props), Some(ref_props)) = (
            target.children.iter_mut().find(|c| c.name == "Properties"),
            reference.child("Properties"),
        ) {
            let skip_style_value = target.name == "StyleItem"
                && target_props
                    .child_text("Type")
                    .zip(ref_props.child_text("Type"))
                    .is_some_and(|(lhs, rhs)| lhs.trim() != rhs.trim());
            for ref_prop in &ref_props.children {
                if matches!(
                    ref_prop.name.as_str(),
                    "ObjectBelonging" | "Name" | "Comment" | "ExtendedConfigurationObject"
                ) {
                    continue;
                }
                if skip_style_value && ref_prop.name == "Value" {
                    continue;
                }
                if target_props.child(&ref_prop.name).is_none() {
                    target_props.children.push(ref_prop.clone());
                }
            }
        }
    }

    let Some(ref_children_group) = reference.child("ChildObjects") else {
        return Ok(());
    };
    let ref_children: BTreeMap<(String, String), &Element> = ref_children_group
        .children
        .iter()
        .filter_map(|child| {
            let uuid = child.attr("uuid")?.to_ascii_lowercase();
            Some(((child.name.clone(), uuid), child))
        })
        .collect();

    if let Some(target_children_group) = target
        .children
        .iter_mut()
        .find(|c| c.name == "ChildObjects")
    {
        for child in &mut target_children_group.children {
            if !has_adopted_nodes(child) {
                continue;
            }
            let Some(child_uuid) = child.attr("uuid").map(str::to_ascii_lowercase) else {
                continue;
            };
            if let Some(ref_child) = ref_children.get(&(child.name.clone(), child_uuid)) {
                merge_uncontrolled_properties(child, ref_child, stored, inherited)?;
            }
        }
    }
    Ok(())
}

/// The absent fields of an adopted object are not checks on its base object.
/// Fill those private encoder inputs from the kind's typed slot definitions;
/// only the original XML determines which properties the header controls.
/// Returns the names of properties synthesized on adopted nodes.
fn fill_uncontrolled(e: &mut Element) -> Vec<String> {
    let mut synthesized = Vec::new();
    fill_uncontrolled_into(e, "", &mut synthesized);
    synthesized
}

fn fill_uncontrolled_into(e: &mut Element, prefix: &str, synthesized: &mut Vec<String>) {
    if is_adopted(e) {
        let mut record = |name: &str| {
            if prefix.is_empty() {
                synthesized.push(name.to_owned());
            } else {
                synthesized.push(format!("{prefix}.{name}"));
            }
        };
        if let Some(p) = e.children.iter_mut().find(|p| p.name == "Properties") {
            // The native XML importer writes initial numbering values for
            // these unchecked slots. They are independent of the values in
            // the main configuration and must stay out of the adoption header.
            let defaults: &[(&str, &str)] = match e.name.as_str() {
                "Catalog" => &[
                    ("CodeLength", "9"),
                    ("DescriptionLength", "25"),
                    ("CodeType", "String"),
                    ("CodeAllowedLength", "Variable"),
                ],
                "Document" => &[
                    ("NumberType", "String"),
                    ("NumberLength", "9"),
                    ("NumberAllowedLength", "Variable"),
                    ("CheckUnique", "true"),
                ],
                "ExchangePlan" => &[
                    ("CodeLength", "9"),
                    ("DescriptionLength", "25"),
                    ("CodeAllowedLength", "Variable"),
                ],
                // Missing inherited values still occupy physical slots. The
                // adoption header is built from the original sparse element.
                "WebService" => &[
                    ("Namespace", ""),
                    ("XDTOPackages", ""),
                    ("DescriptorFileName", ""),
                    // docs/evidence/service-web-service-8.3.27.md
                    ("ReuseSessions", "DontUse"),
                    ("SessionMaxAge", "20"),
                ],
                "CommandGroup" => &[("ToolTip", ""), ("Picture", "")],
                "CommonAttribute" => &[
                    ("FullTextSearch", "Use"),
                    ("DataSeparation", "DontUse"),
                    ("AutoUse", "DontUse"),
                    ("UsersSeparation", "DontUse"),
                    ("AuthenticationSeparation", "DontUse"),
                    ("SeparatedDataUse", "Independently"),
                    ("ConfigurationExtensionsSeparation", "DontUse"),
                ],
                _ => &[],
            };
            let adopted_defaults =
                ibcmd_format_schema::extension_properties::adopted_default_properties(&e.name);
            use ibcmd_format_schema::{common_module, common_picture};
            let fields = match e.name.as_str() {
                common_module::KIND => common_module::COMMON_MODULE.fields,
                common_picture::KIND => common_picture::COMMON_PICTURE.fields,
                _ => &[],
            };
            let schema_defaults = fields
                .iter()
                .filter_map(|field| Some((field.xml.tag, field.xml.default_xml?)));
            for (name, value) in defaults
                .iter()
                .chain(adopted_defaults)
                .copied()
                .chain(schema_defaults)
            {
                if p.child(name).is_none() {
                    p.children.push(Element {
                        name: name.into(),
                        text: value.into(),
                        ..Default::default()
                    });
                    record(name);
                }
            }
            if e.name == "StyleItem" && p.child("Type").is_none() && p.child("Value").is_none() {
                // An unmodified adopted style item stores the platform's black
                // colour placeholder; these fields remain uncontrolled.
                p.children.push(Element {
                    name: "Type".into(),
                    text: "Color".into(),
                    ..Default::default()
                });
                record("Type");
            }
            if matches!(
                e.name.as_str(),
                "ExchangePlan" | "ChartOfCharacteristicTypes"
            ) && p.child("InputByString").is_none()
                && let Some(name) = p.child_text("Name")
            {
                let input_fields = ["Description", "Code"]
                    .into_iter()
                    .map(|field| Element {
                        name: "Field".into(),
                        text: format!("{}.{name}.StandardAttribute.{field}", e.name),
                        ..Default::default()
                    })
                    .collect();
                p.children.push(Element {
                    name: "InputByString".into(),
                    children: input_fields,
                    ..Default::default()
                });
                record("InputByString");
            }
            if e.name == "StyleItem" && p.child("Value").is_none() {
                let value = match p.child_text("Type") {
                    Some("Color") => Element {
                        name: "Value".into(),
                        text: "#000000".into(),
                        ..Default::default()
                    },
                    Some("Font") => Element {
                        name: "Value".into(),
                        attrs: vec![
                            ("ref".into(), "style:TextFont".into()),
                            ("kind".into(), "StyleItem".into()),
                        ],
                        ..Default::default()
                    },
                    _ => Element {
                        name: "Value".into(),
                        ..Default::default()
                    },
                };
                p.children.push(value);
                record("Value");
            }
        }
        if let Some(layout) = ibcmd_restructure::descriptor::layout(&e.name) {
            if let Some(p) = e.children.iter_mut().find(|p| p.name == "Properties") {
                for slot in layout.slots {
                    fill_slot(p, slot, prefix, synthesized);
                }
            }
        }
    }
    for c in &mut e.children {
        if c.name == "ChildObjects" {
            for child in &mut c.children {
                let child_name = child
                    .path(&["Properties", "Name"])
                    .map(|n| n.text.as_str())
                    .unwrap_or(child.name.as_str());
                let child_prefix = if prefix.is_empty() {
                    format!("{}.{child_name}", child.name)
                } else {
                    format!("{prefix}.{}.{child_name}", child.name)
                };
                fill_uncontrolled_into(child, &child_prefix, synthesized);
            }
        }
    }
}
fn fill_slot(
    p: &mut Element,
    slot: &ibcmd_restructure::descriptor::Slot,
    prefix: &str,
    synthesized: &mut Vec<String>,
) {
    use ibcmd_restructure::descriptor::Slot;
    let (name, value) = match slot {
        Slot::Flag(name) => (*name, "false"),
        Slot::Number(name) => (*name, "0"),
        Slot::Code(name, table) => (*name, table.first().map(|v| v.0).unwrap_or_default()),
        Slot::Modern(inner) | Slot::Since8_5_1(inner) | Slot::Since8_5_4(inner) => {
            fill_slot(p, inner, prefix, synthesized);
            return;
        }
        _ => return,
    };
    if p.child(name).is_none() {
        p.children.push(Element {
            name: name.into(),
            text: value.into(),
            ..Default::default()
        });
        if prefix.is_empty() {
            synthesized.push(name.to_owned());
        } else {
            synthesized.push(format!("{prefix}.{name}"));
        }
    }
}

struct ExportScratch(PathBuf);
impl ExportScratch {
    fn retained_path(&self) -> Option<&Path> {
        std::env::var_os("IBCMD_RS_CFE_BUILD_KEEP").map(|_| self.0.as_path())
    }
}

impl Drop for ExportScratch {
    fn drop(&mut self) {
        if self.retained_path().is_none() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
pub(crate) fn verify_source(
    root: &Path,
    entries: &BTreeMap<String, Vec<u8>>,
    version: InfobaseConfigSourceVersion,
    base: Option<&crate::mssql_dump::extension::ResolvedIndexes>,
    descriptors: &DescriptorContext,
    expected_overrides: &DescriptorOverrides,
    projected_forms: &ProjectedForms,
    scratch_parent: Option<&Path>,
) -> Result<()> {
    let out = ExportScratch(
        scratch_parent
            .map(Path::to_owned)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!(
                "ibcmd-cfe-build-{}-{}",
                std::process::id(),
                uuid::Uuid::new_v4()
            )),
    );
    let report = super::export_entries_with_base_to_source(
        "storage:cfe-bootstrap",
        entries
            .iter()
            .map(|(n, b)| (n.clone(), b.clone()))
            .collect(),
        &out.0,
        false,
        version,
        base,
    )?;
    use ibcmd_cf::export::StorageExportDisposition;
    let mut issues = report
        .storage
        .entries
        .iter()
        .filter(|entry| entry.disposition != StorageExportDisposition::Supported)
        .map(|entry| BuildIssue {
            code: match entry.disposition {
                StorageExportDisposition::Opaque => "extension_roundtrip_row_opaque",
                _ => "extension_roundtrip_row_failed",
            },
            element: entry.logical_key.clone(),
            message: entry
                .message
                .clone()
                .unwrap_or_else(|| "compiled extension row could not be exported".into()),
        })
        .collect::<Vec<_>>();
    let complete_export = issues.is_empty();
    fn files(root: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
        let mut files = BTreeMap::new();
        for p in crate::source_listing::walk(root)?.files {
            let rel = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            if rel == "ConfigDumpInfo.xml" || rel.starts_with(".ibcmd/") {
                continue;
            }
            files.insert(rel, std::fs::read(&p)?);
        }
        Ok(files)
    }
    let mut expected = files(root)?;
    for (path, bytes) in expected_overrides {
        let relative = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        let entry = expected
            .get_mut(&relative)
            .context("missing completed source descriptor")?;
        *entry = bytes.as_ref().clone();
    }
    for (path, bytes) in projected_forms {
        let relative = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        if expected
            .insert(relative.clone(), bytes.as_ref().clone())
            .is_some()
        {
            bail!(
                "a source file appeared where an inherited form layout was projected: {relative}"
            );
        }
    }
    let actual = files(&out.0)?;
    let names = expected
        .keys()
        .chain(actual.keys())
        .collect::<std::collections::BTreeSet<_>>();
    let differences = names
        .into_iter()
        .filter(|n| match (expected.get(*n), actual.get(*n)) {
            (Some(expected), Some(actual)) if expected == actual => false,
            // The managed form stores module text and exports no file for an
            // empty string. Both XML files still undergo their own comparisons.
            (Some(module), None)
                if complete_export
                    && (module.is_empty() || module.as_slice() == b"\xef\xbb\xbf") =>
            {
                !n.strip_suffix("/Ext/Form/Module.bsl").is_some_and(|owner| {
                    [format!("{owner}.xml"), format!("{owner}/Ext/Form.xml")]
                        .iter()
                        .all(|path| expected.contains_key(path) && actual.contains_key(path))
                })
            }
            // The filesystem writer publishes BSL with a BOM and CRLF. Project
            // only the source, so any other change to the returned bytes fails.
            (Some(expected), Some(actual)) if n.ends_with(".bsl") => {
                crate::mssql_dump::native_module_file_bytes(expected) != *actual
            }
            (Some(expected), Some(actual)) if n.ends_with(".xml") => {
                let role_rights = n
                    .strip_prefix("Roles/")
                    .and_then(|path| path.split_once('/'))
                    .is_some_and(|(_, path)| path == "Ext/Rights.xml");
                !((n.as_str() == "Configuration.xml"
                    && source_equivalence::implicit_patch_matches(expected, actual))
                    || source_equivalence::native_normalization(expected, actual, base, |name| {
                        descriptors.index.generated_types.contains_key(name)
                    })
                    || (n.ends_with("/Ext/Template.xml")
                        && ibcmd_xml::source_defaults::spreadsheet_source_input_equal(
                            expected, actual,
                        ))
                    || (n.ends_with("/Ext/Template.xml")
                        && ibcmd_xml::dcs_template_source_equivalent(expected, actual))
                    || (n.starts_with("DataProcessors/")
                        && !n["DataProcessors/".len()..].contains('/')
                        && ibcmd_xml::source_defaults::metadata_source_input_equal(
                            expected, actual,
                        ))
                    || (n.ends_with("/Ext/Form.xml")
                        && form_source_roundtrip_matches(root, n, expected, actual, descriptors)
                            .unwrap_or(false))
                    || (role_rights
                        && crate::compiler::bodies::role_rights_writer::source_input_matches(
                            expected,
                            actual,
                            descriptors.source.role_rights_source(),
                        )
                        .unwrap_or(false)))
            }
            (Some(expected), Some(actual))
                if n.split_once("/Ext/Help/")
                    .is_some_and(|(_, name)| name.ends_with(".html") && !name.contains('/')) =>
            {
                !crate::module_blob::help_html_source_input_equal(expected, actual)
            }
            _ => true,
        });
    for path in differences {
        let (code, message) = match (expected.contains_key(path), actual.contains_key(path)) {
            (true, true) => (
                "extension_roundtrip_file_changed",
                "source file changed after export",
            ),
            (true, false) if complete_export => (
                "extension_roundtrip_file_missing",
                "source file missing after export",
            ),
            (true, false) => (
                "extension_roundtrip_file_missing_after_partial_export",
                "source file missing after a partial export",
            ),
            _ => (
                "extension_roundtrip_file_unexpected",
                "unexpected file in the exported source",
            ),
        };
        let message = if path.ends_with("/Ext/Form.xml")
            && let (Some(expected), Some(actual)) = (expected.get(path), actual.get(path))
        {
            form_readback_diagnostic(root, path, expected, actual, descriptors)
                .map(|detail| format!("{message} ({detail})"))
                .unwrap_or_else(|| message.to_owned())
        } else {
            message.to_owned()
        };
        issues.push(BuildIssue {
            code,
            element: path.clone(),
            message,
        });
    }
    if !issues.is_empty() {
        return Err(BuildFailures {
            issues,
            retained_export: out.retained_path().map(Path::to_owned),
        }
        .into());
    }
    Ok(())
}

/// A form can be adopted without an inherited layout in Form.xml.
pub(crate) fn form_descriptor_adopted(descriptor: &[u8]) -> Result<bool> {
    descriptor_is_adopted(&MetadataXml::parse(descriptor)?)
}

fn descriptor_is_adopted(metadata: &MetadataXml) -> Result<bool> {
    let object = metadata.object()?;
    anyhow::ensure!(
        matches!(object.name.as_str(), "CommonForm" | "Form"),
        "expected a form descriptor"
    );
    let mut properties = object.children_named("Properties");
    let status = properties
        .next()
        .context("form lacks Properties")?
        .explicit_scalar("ObjectBelonging")?;
    anyhow::ensure!(properties.next().is_none(), "ambiguous form descriptor");
    match status.map(str::trim) {
        Some("Adopted") => Ok(true),
        None | Some("Own") => Ok(false),
        Some(_) => bail!("unknown form ObjectBelonging"),
    }
}

fn versioned_form<'a>(
    root: &Path,
    relative: &str,
    source: &'a [u8],
) -> Option<(std::borrow::Cow<'a, [u8]>, bool)> {
    let owner = relative.strip_suffix("/Ext/Form.xml")?;
    let descriptor = std::fs::read(root.join(format!("{owner}.xml"))).ok()?;
    let metadata = MetadataXml::parse(&descriptor).ok()?;
    let adopted = descriptor_is_adopted(&metadata).ok()?;
    let source = ibcmd_form_writer::form::load_8_5_1::form_with_descriptor_version(
        source,
        metadata.version(),
    )
    .ok()?;
    Some((source, adopted))
}

/// Only fresh forms owned by this extension can synthesize a command bar.
pub(crate) fn project_owned_table_bars(
    root: &Path,
    relative: &str,
    source: &[u8],
) -> Option<Vec<u8>> {
    let (source, false) = versioned_form(root, relative, source)? else {
        return None;
    };
    ibcmd_xml::source_defaults::project_extension_table_bars(&source, || {
        std::fs::read(root.join("Configuration.xml")).ok()
    })
}

/// A standalone archive must match the complete projected source. A descriptor
/// may supply the dialect, but adding a version alone is not a handler change.
pub(crate) fn projected_handlers_match(
    root: &Path,
    relative: &str,
    source: &[u8],
    matches: impl FnOnce(&[u8]) -> bool,
    warnings: &mut Vec<String>,
) -> bool {
    let Some((source, adopted)) = versioned_form(root, relative, source) else {
        return false;
    };
    let Some(projection) =
        ibcmd_form_writer::project_form_handler_slots_with_losses(&source, adopted)
    else {
        return false;
    };
    if !matches(&projection.xml) {
        return false;
    }
    warnings.extend(crate::mssql::handler_warning(relative, &projection.dropped));
    true
}

pub(crate) fn project_extension_handler_slots(
    root: &Path,
    relative: &str,
    source: &[u8],
) -> Option<ibcmd_xml::source_defaults::HandlerProjection> {
    let (source, adopted) = versioned_form(root, relative, source)?;
    ibcmd_form_writer::project_form_handler_slots_with_losses(&source, adopted).or_else(|| {
        match source {
            std::borrow::Cow::Owned(xml) => Some(ibcmd_xml::source_defaults::HandlerProjection {
                xml,
                dropped: Vec::new(),
            }),
            std::borrow::Cow::Borrowed(_) => None,
        }
    })
}

fn form_source_roundtrip_matches(
    root: &Path,
    relative: &str,
    expected: &[u8],
    actual: &[u8],
    descriptors: &DescriptorContext,
) -> Result<bool> {
    use ibcmd_xml::{equal_ignoring_source_formatting, source_defaults};

    if equal_ignoring_source_formatting(expected, actual) {
        return Ok(true);
    }
    let expected = project_form_readback(root, relative, expected, actual, descriptors)?;
    let exact_form = |expected: &[u8]| {
        equal_ignoring_source_formatting(expected, actual)
            || source_defaults::form_source_input_equal(expected, actual)
    };
    Ok(exact_form(&expected)
        || source_defaults::project_implicit_form_control_services(&expected)
            .is_some_and(|projected| exact_form(&projected))
        // The platform writes a handler list back in its stored shape: the
        // primary slot and then `After`, each with its own call type. Only the
        // expected side is projected, and only now, after the plain comparison
        // has failed.
        || project_extension_handler_slots(root, relative, &expected).is_some_and(|projected| {
            exact_form(&projected.xml)
                || source_defaults::project_implicit_form_control_services(&projected.xml)
                    .is_some_and(|services| exact_form(&services))
        }))
}

fn form_readback_diagnostic(
    root: &Path,
    relative: &str,
    expected: &[u8],
    actual: &[u8],
    descriptors: &DescriptorContext,
) -> Option<String> {
    let projected = project_form_readback(root, relative, expected, actual, descriptors).ok()?;
    let projected = project_extension_handler_slots(root, relative, &projected)
        .map(|projection| std::borrow::Cow::Owned(projection.xml))
        .unwrap_or(projected);
    let projected = ibcmd_xml::source_defaults::project_implicit_form_control_services(&projected)
        .map(std::borrow::Cow::Owned)
        .unwrap_or(projected);
    let expected = crate::plan::parse_indexed_xml_values(&projected).ok()?;
    let exported = crate::plan::parse_indexed_xml_values(actual).ok()?;
    let differences = crate::plan::diff_indexed_xml_values(&expected, &exported, &[]);
    // Reordered siblings leave no indexed value differences. A root namespace
    // declaration can then be the only entry, even when its prefix is unused.
    if differences
        .iter()
        .all(|diff| diff.path.starts_with("Form[1]/@"))
        && let Some(first) = ibcmd_xml::readback_difference(&projected, actual)
    {
        return Some(format!("projected form {first}"));
    }
    let describe = |value: Option<&str>| {
        value.map_or_else(
            || "absent".to_string(),
            |text| {
                let sample: String = text.chars().take(100).collect();
                format!("{sample:?}")
            },
        )
    };
    let details = differences
        .into_iter()
        .take(6)
        .map(|diff| {
            format!(
                "{}: expected {}, exported {}",
                diff.path,
                describe(diff.left.as_deref()),
                describe(diff.right.as_deref()),
            )
        })
        .collect::<Vec<_>>();
    if details.is_empty() {
        Some("XML element order or markup differs".into())
    } else {
        Some(details.join(" | "))
    }
}

fn project_form_readback<'a>(
    root: &Path,
    relative: &str,
    expected: &'a [u8],
    actual: &[u8],
    descriptors: &DescriptorContext,
) -> Result<std::borrow::Cow<'a, [u8]>> {
    use ibcmd_xml::source_defaults;
    use std::borrow::Cow;

    let mut expected = Cow::Borrowed(expected);
    if let Some(projected) = project_owned_table_bars(root, relative, &expected) {
        expected = Cow::Owned(projected);
    }
    if descriptors.source.has_external_form_sources()
        && let Some(owner) = relative.strip_suffix("/Ext/Form.xml")
    {
        let descriptor = std::fs::read(root.join(format!("{owner}.xml")))?;
        if let Some(main_uuid) = super::inherited_form_body::adopted_form_base_uuid(&descriptor)?
            && let Some(main) = descriptors.source.external_form_source(&main_uuid)?
        {
            let edt_stage = descriptors.source.uses_edt_form_projection();
            if edt_stage
                && super::inherited_form_body::is_adopted_extended_managed_form(&descriptor)?
                && let Some(projected) =
                    source_defaults::project_adopted_form_without_snapshot_readback(&expected, true)
            {
                expected = Cow::Owned(projected);
            }
            if let Some(projected) =
                source_defaults::project_adopted_form_inheritance(&expected, &main, edt_stage)
            {
                expected = Cow::Owned(projected);
            }
            if let Some(projected) =
                source_defaults::project_form_bound_write_events(&expected, actual, &main)
            {
                expected = Cow::Owned(projected);
            }
        }
    }
    for project in [
        source_defaults::project_implicit_button_command_names,
        source_defaults::project_form_structural_readback,
    ] {
        if let Some(projected) = project(&expected, actual) {
            expected = Cow::Owned(projected);
        }
    }
    if let Some(projected) =
        source_defaults::project_choice_list_readback(&expected, actual, |name| {
            ibcmd_form_writer::native_choice_list_reference(name, Some(&descriptors.source))
                .ok()
                .map(|(type_id, value_id)| format!("{type_id}.{value_id}"))
        })
    {
        expected = Cow::Owned(projected);
    }
    if let Some(projected) = source_defaults::project_excluded_table_button_command_names(
        &expected,
        actual,
        |path, command| {
            use ibcmd_form_native::table_item_standard_command_uuid;
            use ibcmd_form_schema::FormTableSchema;

            let flat =
                table_item_standard_command_uuid(FormTableSchema::XML_TAG, false, path, command)?;
            let dynamic =
                table_item_standard_command_uuid(FormTableSchema::XML_TAG, true, path, command)?;
            (flat == dynamic).then_some(flat)
        },
    ) {
        expected = Cow::Owned(projected);
    }
    Ok(expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_empty_subsystem_interface_is_a_stored_body() -> Result<()> {
        let explicit = "ee000000-0000-4000-8000-00000000012c";
        let inherited = "ee000000-0000-4000-8000-00000000012d";
        let interfaces = BTreeMap::from([(
            "Subsystems/Area/Subsystems/Nested/CommandInterface.cmi".into(),
            explicit.parse()?,
        )]);
        let mut entries = BTreeMap::from([
            (explicit.into(), Vec::new()),
            (inherited.into(), Vec::new()),
        ]);
        assert!(append_empty_subsystem_interfaces(&mut BTreeMap::new(), &interfaces).is_err());
        append_empty_subsystem_interfaces(&mut entries, &interfaces)?;
        assert_eq!(
            crate::module_blob::inflate_raw(&entries[&format!("{explicit}.1")])?,
            b"\xef\xbb\xbf{7,0,0,0,0,0,0}"
        );
        assert!(!entries.contains_key(&format!("{inherited}.1")));
        assert!(append_empty_subsystem_interfaces(&mut entries, &interfaces).is_err());
        Ok(())
    }

    #[test]
    fn cfe_readback_checks_base_predefined_choice_identity() -> Result<()> {
        use crate::mssql_dump::extension::ResolvedIndexes;
        use std::fs;

        let root = source_fixture();
        let mut context = DescriptorContext::new(&root.0, "2.20")?;
        let main = crate::test_scratch::TestScratch::new("cfe-predefined-main");
        let folder = main.join("ChartsOfCharacteristicTypes");
        fs::create_dir_all(folder.join("Dimensions/Ext"))?;
        let owner = "10000000-0000-4000-8000-000000000001";
        let type_id = "10000000-0000-4000-8000-000000000002";
        let item = "10000000-0000-4000-8000-000000000003";
        fs::write(
            folder.join("Dimensions.xml"),
            format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">
                <ChartOfCharacteristicTypes uuid="{owner}"><Properties><Name>Dimensions</Name></Properties></ChartOfCharacteristicTypes>
                </MetaDataObject>"#
            ),
        )?;
        fs::write(
            folder.join("Dimensions/Ext/Predefined.xml"),
            format!(
                r#"<PredefinedData><Item id="{item}"><Name>Bank</Name><Code/><Description/><IsFolder>false</IsFolder></Item></PredefinedData>"#
            ),
        )?;
        let base = ResolvedIndexes {
            object_refs: [(owner.into(), "ChartOfCharacteristicTypes.Dimensions".into())].into(),
            type_index: [(
                type_id.into(),
                "cfg:ChartOfCharacteristicTypesRef.Dimensions".into(),
            )]
            .into(),
            main_source_root: Some(main.to_path_buf()),
            ..Default::default()
        };
        crate::extension::base_context::install_descriptor(&mut context, &base)?;
        let form = |value: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"
                xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"
                xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
                <ChildItems><InputField name="Dimension" id="1"><ChoiceList>
                <xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState>
                <xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation/>
                <Value xsi:type="xr:DesignTimeRef">{value}</Value></xr:Value></xr:Item>
                </ChoiceList></InputField></ChildItems></Form>"#
            )
        };
        // The CFE has no local predefined row, so export retains both UUIDs.
        let compare = |name: &str, ty: &str, id: &str| {
            form_source_roundtrip_matches(
                &root.0,
                "CommonForms/Example/Ext/Form.xml",
                form(name).as_bytes(),
                form(&format!("{ty}.{id}")).as_bytes(),
                &context,
            )
        };
        let name = "ChartOfCharacteristicTypes.Dimensions.Bank";
        assert!(compare(name, type_id, item)?);
        assert!(!compare(name, owner, item)?);
        assert!(!compare(name, type_id, owner)?);
        assert!(!compare(
            "ChartOfCharacteristicTypes.Dimensions.Unknown",
            type_id,
            item
        )?);
        Ok(())
    }

    #[test]
    fn cfe_readback_locates_changed_order_behind_unused_namespace() {
        let root = source_fixture();
        let context = DescriptorContext::new(&root.0, "2.20").unwrap();
        let path = "CommonForms/Example/Ext/Form.xml";
        let expected = concat!(
            "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.20'",
            " xmlns:dcssch='http://v8.1c.ru/8.1/data-composition-system/schema'>",
            "<Width>12</Width><Height>7</Height></Form>"
        );
        let native = expected.replace(
            " xmlns:dcssch='http://v8.1c.ru/8.1/data-composition-system/schema'",
            "",
        );
        let compare = |actual: &str| {
            form_source_roundtrip_matches(
                &root.0,
                path,
                expected.as_bytes(),
                actual.as_bytes(),
                &context,
            )
            .unwrap()
        };
        assert!(compare(&native));
        let reordered = native.replace(
            "<Width>12</Width><Height>7</Height>",
            "<Height>7</Height><Width>12</Width>",
        );
        assert!(!compare(&reordered));
        let detail = form_readback_diagnostic(
            &root.0,
            path,
            expected.as_bytes(),
            reordered.as_bytes(),
            &context,
        )
        .unwrap();
        assert!(detail.contains("element node=/Form/Width[1]"), "{detail}");
        assert!(!detail.contains("dcssch"), "{detail}");
    }

    #[test]
    fn cfe_readback_checks_field_table_defaults_in_the_form_and_snapshot() {
        let root = source_fixture();
        let context = DescriptorContext::new(&root.0, "2.21").unwrap();
        let controls = r#"<ChildItems><GanttChartField name="Chart" id="1"><Table name="Grid" id="2"><DataPath>Rows</DataPath></Table></GanttChartField></ChildItems>"#;
        let source = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">{controls}<BaseForm version="2.21">{controls}</BaseForm></Form>"#
        );
        let compare = |actual: &str| {
            form_source_roundtrip_matches(
                &root.0,
                "CommonForms/Example/Ext/Form.xml",
                source.as_bytes(),
                actual.as_bytes(),
                &context,
            )
            .unwrap()
        };
        let output = source.replace("</Table>", "<ShowCommandBar>auto</ShowCommandBar></Table>");
        assert!(compare(&output));
        assert!(!compare(&output.replacen(">auto<", ">false<", 1)));
        assert!(!compare(&output.replace(">Rows<", ">Other<")));
    }

    #[test]
    fn cfe_readback_combines_proven_form_spellings_and_checks_other_properties() {
        let root = source_fixture();
        let context = DescriptorContext::new(&root.0, "2.21").unwrap();
        let form = |command: &str, event: &str| {
            format!(
                concat!(
                    "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.20'>",
                    "<Events><Event name='{}' callType='After'>HandleWrite</Event></Events>",
                    "<ChildItems><Button name='Confirm' id='1'><Type>UsualButton</Type>{}</Button></ChildItems>",
                    "</Form>"
                ),
                event, command
            )
        };
        let source = form("", "AfterWriteAtServer");
        let native = form(
            "<CommandName>0</CommandName>",
            "213d1900-dcad-4616-9f20-3f077156a40f",
        );
        let compare = |actual: &str| {
            form_source_roundtrip_matches(
                &root.0,
                "CommonForms/Example/Ext/Form.xml",
                source.as_bytes(),
                actual.as_bytes(),
                &context,
            )
            .unwrap()
        };
        assert!(compare(&native));
        assert!(!compare(&native.replace("HandleWrite", "DifferentHandler")));
        assert!(!compare(&native.replace(">0<", ">1<")));
        assert!(!compare(&native.replace("name='Confirm'", "name='Wrong'")));
    }

    #[test]
    fn cfe_readback_projects_a_command_handler_list_onto_the_exported_shape() {
        let root = source_fixture();
        let context = DescriptorContext::new(&root.0, "2.20").unwrap();
        std::fs::create_dir_all(root.0.join("CommonForms")).unwrap();
        std::fs::write(
            root.0.join("CommonForms/Example.xml"),
            "<MetaDataObject><CommonForm><Properties/></CommonForm></MetaDataObject>",
        )
        .unwrap();
        let form = |actions: &str| {
            format!(
                concat!(
                    "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.20'>",
                    "<Commands><Command name='Run' id='1000001'>{}</Command></Commands>",
                    "</Form>"
                ),
                actions
            )
        };
        // The source names the primary handler second. The platform stores it
        // in the primary slot and writes that slot first and then `After`; this
        // form belongs to the extension itself, so it spells no call type.
        let source = form(
            "<Action callType='After'>HandleRun</Action>\
             <Action callType='Override'>CheckRun</Action>",
        );
        let exported = form("<Action>CheckRun</Action><Action>HandleRun</Action>");
        let compare = |actual: &str| {
            form_source_roundtrip_matches(
                &root.0,
                "CommonForms/Example/Ext/Form.xml",
                source.as_bytes(),
                actual.as_bytes(),
                &context,
            )
            .unwrap()
        };
        assert!(compare(&exported));
        assert!(!compare(&exported.replace("HandleRun", "OtherRun")));
        // A call type this form does not spell is another document.
        assert!(!compare(&exported.replace(
            "<Action>HandleRun</Action>",
            "<Action callType='After'>HandleRun</Action>"
        )));
        assert!(!compare(
            &exported.replace("<Action>HandleRun</Action>", "")
        ));
        assert!(!compare(&exported.replace(
            "<Action>HandleRun</Action>",
            "<Action>HandleRun</Action><Action>Extra</Action>"
        )));
        assert!(!compare(&exported.replace("name='Run'", "name='Other'")));
    }

    #[test]
    fn versionless_source_projects_with_its_descriptor_dialect() -> Result<()> {
        let root = source_fixture();
        let relative = "CommonForms/Example/Ext/Form.xml";
        std::fs::create_dir_all(root.0.join("CommonForms"))?;
        std::fs::write(
            root.0.join("CommonForms/Example.xml"),
            r#"<MetaDataObject version="2.22"><CommonForm><Properties/></CommonForm></MetaDataObject>"#,
        )?;
        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"><Commands><Command name="Run" id="1"><Action>Start</Action><Action callType="After">Finish</Action></Command></Commands></Form>"#;
        let projected =
            super::project_extension_handler_slots(&root.0, relative, source.as_bytes()).unwrap();
        let projected = std::str::from_utf8(&projected.xml)?;
        assert!(projected.contains(r#"version="2.22""#));
        assert!(projected.contains("<Action>Finish</Action>"));
        assert!(!projected.contains("Start"));
        Ok(())
    }

    #[test]
    fn descriptor_adoption_keeps_both_slots_without_a_snapshot() -> Result<()> {
        let root = source_fixture();
        let context = DescriptorContext::new(&root.0, "2.22")?;
        let relative = "CommonForms/Example/Ext/Form.xml";
        std::fs::create_dir_all(root.0.join("CommonForms"))?;
        let descriptor = root.0.join("CommonForms/Example.xml");
        let form = |actions: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"><Commands><Command name="Run" id="1">{actions}</Command></Commands></Form>"#
            )
        };
        let source = form(r#"<Action callType="After">Finish</Action><Action>Start</Action>"#);
        let adopted = form(
            r#"<Action callType="Before">Start</Action><Action callType="After">Finish</Action>"#,
        );
        let own = form("<Action>Start</Action>");
        let compare = |source: &str, actual: &str| {
            form_source_roundtrip_matches(
                &root.0,
                relative,
                source.as_bytes(),
                actual.as_bytes(),
                &context,
            )
        };
        assert!(!compare(&source, &own)?);
        for status in ["Adopted", "Own"] {
            std::fs::write(
                &descriptor,
                format!(
                    "<MetaDataObject><CommonForm><Properties><ObjectBelonging>{status}</ObjectBelonging></Properties></CommonForm></MetaDataObject>"
                ),
            )?;
            assert_eq!(compare(&source, &adopted)?, status == "Adopted");
            assert_eq!(compare(&source, &own)?, status == "Own");
        }
        let with_base = |xml: &str, events: &str, actions: &str| {
            let base = format!(
                r#"<BaseForm version="2.22"><Events>{events}</Events><Commands><Command name="BaseRun" id="2">{actions}</Command></Commands></BaseForm>"#
            );
            xml.replace("</Form>", &format!("{base}</Form>"))
        };
        let source = with_base(
            &source,
            r#"<Event name="OnOpen">Old</Event><Event name="OnOpen">BaseOpen</Event>"#,
            "<Action>Old</Action><Action>Keep</Action>",
        );
        let expected = with_base(
            &adopted,
            r#"<Event name="OnOpen" callType="Before">BaseOpen</Event>"#,
            r#"<Action callType="Before">Keep</Action>"#,
        );
        assert!(compare(&source, &expected)?);
        for handler in ["BaseOpen", "Keep"] {
            assert!(!compare(&source, &expected.replace(handler, "Other"))?);
        }
        Ok(())
    }

    #[test]
    fn cfe_readback_omits_borrowed_pictures_only_for_edt_stages() -> Result<()> {
        const BASE_UUID: &str = "10000000-0000-4000-8000-000000000002";
        const RELATIVE: &str = "CommonForms/Example/Ext/Form.xml";
        let root = source_fixture();
        let mut context = DescriptorContext::new(&root.0, "2.21")?;
        std::fs::create_dir_all(root.0.join("CommonForms"))?;
        std::fs::write(
            root.0.join("CommonForms/Example.xml"),
            format!(
                r#"<MetaDataObject version="2.20"><CommonForm uuid="10000000-0000-4000-8000-000000000003"><Properties><ObjectBelonging>Adopted</ObjectBelonging><ExtendedConfigurationObject>{BASE_UUID}</ExtendedConfigurationObject><FormType>Managed</FormType></Properties><InternalInfo><PropertyState><Property>Form</Property><State>Extended</State></PropertyState></InternalInfo></CommonForm></MetaDataObject>"#
            ),
        )?;
        let form = |body: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">{body}</Form>"#
            )
        };
        let item = |picture: &str| {
            format!(
                r#"<ChildItems><PictureDecoration id="1" name="Logo">{picture}</PictureDecoration></ChildItems>"#
            )
        };
        let original = "<Picture><xr:Ref>CommonPicture.Logo</xr:Ref><xr:LoadTransparent>false</xr:LoadTransparent></Picture>";
        let edited = original.replace("CommonPicture.Logo", "StdPicture.Information");
        let main = root.0.join("main-form.xml");
        std::fs::write(&main, form(&item(original)))?;
        context
            .source
            .set_external_form_sources(BTreeMap::from([(BASE_UUID.to_owned(), main)]));
        let layout = |active, base| {
            format!(
                r#"{}<BaseForm version="2.20">{}</BaseForm>"#,
                item(active),
                item(base)
            )
        };
        let inherited = form(&layout(original, original));
        let overridden = form(&layout(&edited, original));
        let readback = form(&layout("", ""));
        let compare = |authored: &str, context: &DescriptorContext| {
            form_source_roundtrip_matches(
                &root.0,
                RELATIVE,
                authored.as_bytes(),
                readback.as_bytes(),
                context,
            )
        };
        assert!(!compare(&inherited, &context)?);
        context.source.enable_edt_form_projection();
        assert!(compare(&inherited, &context)?);
        assert!(!compare(&overridden, &context)?);
        Ok(())
    }

    #[test]
    fn adopted_owned_command_uses_only_its_own_schema_defaults() -> Result<()> {
        use crate::extension::adoption;
        use ibcmd_format_schema::extension_properties::EXTENDED_OBJECT_PROPERTY;
        use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema};

        const COMMAND: &str = "10000000-0000-4000-8000-000000000002";
        const BASE: &str = "20000000-0000-4000-8000-000000000002";
        let ctx = DescriptorContext::standalone("2.20");
        let mut errors = Vec::new();
        for owner in [
            ObjectKind::BusinessProcess,
            ObjectKind::Catalog,
            ObjectKind::DataProcessor,
            ObjectKind::Document,
            ObjectKind::DocumentJournal,
            ObjectKind::InformationRegister,
            ObjectKind::Report,
            ObjectKind::Task,
        ] {
            let kind = owner.xml_name();
            let schema = ResolvedSchema::resolve_cached(owner, ProfileId::V8_3_27);
            let types: String = schema
                .produced_types
                .iter()
                .enumerate()
                .map(|(i, ty)| {
                    format!(
                        r#"<xr:GeneratedType name="{}.Example" category="{}">
                        <xr:TypeId>30000000-0000-4000-8000-{i:012}</xr:TypeId>
                        <xr:ValueId>40000000-0000-4000-8000-{i:012}</xr:ValueId>
                    </xr:GeneratedType>"#,
                        ty.designer_type_prefix, ty.category,
                    )
                })
                .collect();
            let xml = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
                <{kind} uuid="10000000-0000-4000-8000-000000000001">
                  <InternalInfo>{types}</InternalInfo>
                  <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name><Comment/>
                    <ExtendedConfigurationObject>20000000-0000-4000-8000-000000000001</ExtendedConfigurationObject>
                  </Properties>
                  <ChildObjects><Command uuid="{COMMAND}">
                    <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Print</Name>
                      <ExtendedConfigurationObject>{BASE}</ExtendedConfigurationObject>
                    </Properties>
                  </Command></ChildObjects>
                </{kind}></MetaDataObject>"#
            );
            let path = Path::new("Example.xml");
            let bytes = match compile_descriptor(kind, path, xml.as_bytes(), &ctx) {
                Ok(bytes) => bytes,
                Err(err) => {
                    errors.push(format!("{kind}: {err:#}"));
                    continue;
                }
            };
            let row = String::from_utf8(bytes)?;
            let header = adoption::header_of(&row, COMMAND).context(kind)?;
            assert!(header.contains("\"Print\""), "{kind}");
            let binding = adoption::parse(header).context(kind)?;
            assert!(binding.adopted, "{kind}");
            assert_eq!(binding.extended_object, BASE, "{kind}");
            assert_eq!(
                binding.properties,
                [(EXTENDED_OBJECT_PROPERTY.to_owned(), 2)],
                "{kind}"
            );
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
        Ok(())
    }

    fn adopted_action_header(version: &str, kind: &str, props: &str) -> Result<Vec<Brace>> {
        const ID: &str = "e3000000-0000-4000-8000-0000000000a1";
        let xml = format!(
            r#"<MetaDataObject version="{version}"><{kind} uuid="{ID}"><Properties>
                <ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name><Comment/>{props}
            </Properties></{kind}></MetaDataObject>"#
        );
        let doc = MetadataXml::parse(xml.as_bytes())?;
        let ctx = DescriptorContext::standalone(version);
        let mut headers = BTreeMap::new();
        collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut headers)?;
        Ok(headers.remove(ID).context("adopted header")?.1)
    }

    #[test]
    fn adopted_missing_action_requires_xml_222() -> Result<()> {
        let tag = "ActionOnConfigurationObjectMissing";
        let props = format!("<{tag}>Warning</{tag}>");
        let err = adopted_action_header("2.21", "Configuration", &props).unwrap_err();
        assert!(err.to_string().contains(tag));
        let tail = adopted_action_header("2.22", "Configuration", "")?;
        assert_eq!(tail.last().and_then(Brace::as_atom), Some("3"));
        Ok(())
    }

    #[test]
    fn adopted_change_action_requires_a_supported_kind_and_value() -> Result<()> {
        let tag = "ActionOnConfigurationExtensionChangeError";
        let valid = format!("<{tag}>Warning</{tag}>");
        let invalid = format!("<{tag}>Bogus</{tag}>");
        for value in [&invalid, &valid] {
            let err = adopted_action_header("2.22", "Configuration", value).unwrap_err();
            assert!(err.to_string().contains(tag));
        }
        for kind in ["Form", "CommonForm", "CommonTemplate"] {
            adopted_action_header("2.22", kind, &valid)?;
            let err = adopted_action_header("2.22", kind, &invalid).unwrap_err();
            assert!(err.to_string().contains(tag));
            let err = adopted_action_header("2.21", kind, &valid).unwrap_err();
            assert!(err.to_string().contains(tag));
        }
        Ok(())
    }

    #[test]
    fn adopted_module_v4_recovers_the_checked_scalar_guid() -> Result<()> {
        let id = "e3000000-0000-4000-8000-0000000000a1";
        let xml = format!(
            r#"<MetaDataObject version="2.22"><CommonModule uuid="{id}">
            <InternalInfo>
                <xr:PropertyState><xr:Property>Server</xr:Property><xr:State>CheckedManual</xr:State></xr:PropertyState>
            </InternalInfo>
            <Properties>
                <ObjectBelonging>Adopted</ObjectBelonging><Name>M</Name><Comment/>
                <ExtendedConfigurationObject>e3000000-0000-4000-8000-0000000000a2</ExtendedConfigurationObject>
                <ActionOnConfigurationObjectMissing>Auto</ActionOnConfigurationObjectMissing>
                <Server>true</Server>
            </Properties>
        </CommonModule></MetaDataObject>"#
        );
        let ctx = DescriptorContext::standalone("2.22");
        let doc = MetadataXml::parse(xml.as_bytes())?;
        let mut headers = BTreeMap::new();
        collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut headers)?;
        let (v4, tail) = &headers[id];
        let (guid, _) = property_control("CommonModule", "Server")?;
        assert!(*v4);
        assert!(tail.ends_with(&[Brace::num(1), Brace::uuid(guid), Brace::num(3)]));

        let missing = xml.replace("<Server>true</Server>", "");
        let doc = MetadataXml::parse(missing.as_bytes())?;
        let err = collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut BTreeMap::new())
            .unwrap_err();
        assert!(err.to_string().contains("CheckedManual property Server"));
        Ok(())
    }

    #[test]
    fn adopted_v4_extended_type_keeps_added_value_without_a_check_value() -> Result<()> {
        let xml = br#"<MetaDataObject version="2.22">
          <DefinedType uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
            <InternalInfo>
              <xr:GeneratedType name="DefinedType.Example" category="DefinedType">
                <xr:TypeId>11111111-1111-4111-8111-111111111111</xr:TypeId>
                <xr:ValueId>22222222-2222-4222-8222-222222222222</xr:ValueId>
              </xr:GeneratedType>
              <xr:PropertyState><xr:Property>Type</xr:Property><xr:State>CheckedManual</xr:State></xr:PropertyState>
            </InternalInfo>
            <Properties>
              <ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name><Comment/>
              <ExtendedConfigurationObject>33333333-3333-4333-8333-333333333333</ExtendedConfigurationObject>
              <ActionOnConfigurationObjectMissing>Auto</ActionOnConfigurationObjectMissing>
              <Type><xr:ExtendValue xsi:type="v8:TypeDescription"><v8:Type>xs:boolean</v8:Type></xr:ExtendValue></Type>
            </Properties>
          </DefinedType></MetaDataObject>"#;
        let bytes = compile_descriptor(
            "DefinedType",
            Path::new("DefinedTypes/Example.xml"),
            xml,
            &DescriptorContext::standalone("2.22"),
        )?;
        let tree = crate::metadata_model::brace::parse_row(&bytes)?;
        let header = tree
            .at(&[1, 3])
            .and_then(Brace::as_list)
            .context("DefinedType header")?;
        let (guid, _) = property_control("DefinedType", "Type")?;
        assert_eq!(header[0].as_atom(), Some("4"));
        assert!(header.ends_with(&[Brace::num(1), Brace::uuid(guid), Brace::num(3)]));
        let extended = [Brace::uuid(guid), Brace::num(3)];
        assert_eq!(
            header[..header.len() - 3]
                .windows(2)
                .filter(|pair| *pair == extended)
                .count(),
            2
        );
        let value = &header[header.len() - 4];
        assert_eq!(value.at(&[2, 1, 0]).and_then(Brace::as_str), Some("B"));
        Ok(())
    }

    #[test]
    fn common_form_input_checks_cover_both_the_block_and_the_link() -> Result<()> {
        let id = "e3000000-0000-4000-8000-0000000000a2";
        for (version, state, code) in [("2.21", "Notify", 4), ("2.22", "CheckedManual", 2)] {
            let xml = format!(
                r#"<MetaDataObject version="{version}"><CommonForm uuid="{id}">
                <InternalInfo>
                <xr:PropertyState><xr:Property>Form</xr:Property><xr:State>{state}</xr:State></xr:PropertyState>
                <xr:PropertyState><xr:Property>ExtendedConfigurationObject</xr:Property><xr:State>{state}</xr:State></xr:PropertyState>
                </InternalInfo>
                <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>X</Name><Comment/>
                <ExtendedConfigurationObject>e3000000-0000-4000-8000-0000000000b2</ExtendedConfigurationObject>
                </Properties></CommonForm></MetaDataObject>"#
            );
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let ctx = DescriptorContext::standalone(version);
            let mut headers = BTreeMap::new();
            collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut headers)?;
            let tail = &headers[id].1;
            let form = Brace::uuid(property_control("CommonForm", "Form")?.0);
            let link =
                Brace::uuid(property_control("CommonForm", "ExtendedConfigurationObject")?.0);
            assert_eq!(
                &tail[2..6],
                &[
                    form.clone(),
                    Brace::num(code),
                    link.clone(),
                    Brace::num(code)
                ]
            );
            if state == "CheckedManual" {
                assert!(tail.ends_with(&[Brace::num(2), form, link, Brace::num(3)]));
            }
        }
        Ok(())
    }

    #[test]
    fn module_checks_have_no_scalar_value_and_are_class_scoped() -> Result<()> {
        use ibcmd_format_schema::extension_properties::guid_for;
        let id = "e3000000-0000-4000-8000-0000000000a1";
        let read = |kind: &str, version: &str, state: &str| -> Result<Vec<Brace>> {
            let xml = format!(
                r#"<MetaDataObject version="{version}"><{kind} uuid="{id}">
                <InternalInfo><xr:PropertyState><xr:Property>ManagerModule</xr:Property><xr:State>{state}</xr:State></xr:PropertyState></InternalInfo>
                <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>X</Name><Comment/></Properties>
                </{kind}></MetaDataObject>"#
            );
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let ctx = DescriptorContext::standalone(version);
            let mut headers = BTreeMap::new();
            collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut headers)?;
            Ok(headers.remove(id).unwrap().1)
        };
        let guid = Brace::uuid(guid_for("Report", "ManagerModule").unwrap());
        let notify = read("Report", "2.20", "Notify")?;
        assert_eq!(&notify[2..4], &[guid.clone(), Brace::num(4)]);
        let manual = read("Report", "2.22", "CheckedManual")?;
        assert_eq!(&manual[2..4], &[guid.clone(), Brace::num(2)]);
        assert!(manual.ends_with(&[Brace::num(1), guid, Brace::num(3)]));
        assert!(read("Report", "2.21", "CheckedManual").is_err());
        assert!(read("Enum", "2.22", "Notify").is_err());
        assert!(read("Enum", "2.22", "CheckedManual").is_err());
        Ok(())
    }

    #[test]
    fn adopted_v4_xml_records_action_and_manual_checks() -> Result<()> {
        const ID: &str = "e3000000-0000-4000-8000-0000000000a1";
        const BASE: &str = "e3000000-0000-4000-8000-0000000000a2";
        use ibcmd_format_schema::extension_properties::guid_for;
        let ctx = DescriptorContext::standalone("2.22");
        let xml = format!(
            r#"<MetaDataObject version="2.22"><Catalog uuid="{ID}">
              <InternalInfo>
                <xr:PropertyState><xr:Property>Type</xr:Property><xr:State>CheckedManual</xr:State></xr:PropertyState>
              </InternalInfo>
              <Properties>
                <ObjectBelonging>Adopted</ObjectBelonging>
                <Name>Example</Name>
                <Comment/>
                <ExtendedConfigurationObject>{BASE}</ExtendedConfigurationObject>
                <ActionOnConfigurationObjectMissing>Ignore</ActionOnConfigurationObjectMissing>
                <Type><v8:Type>xs:string</v8:Type></Type>
              </Properties>
              <ChildObjects/>
            </Catalog></MetaDataObject>"#
        );
        let doc = MetadataXml::parse(xml.as_bytes())?;
        let mut headers = BTreeMap::new();
        collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut headers)?;
        let (v4, tail) = &headers[ID];
        let type_guid = guid_for("Catalog", "Type").unwrap();
        let extended_guid = ibcmd_format_schema::extension_properties::EXTENDED_OBJECT_PROPERTY;
        assert!(*v4);
        assert_eq!(
            tail,
            &vec![
                Brace::num(1),
                Brace::num(2),
                Brace::uuid(extended_guid),
                Brace::num(2),
                Brace::uuid(type_guid),
                Brace::num(2),
                Brace::uuid(BASE),
                Brace::num(0),
                Brace::num(1),
                Brace::uuid(type_guid),
                Brace::num(2),
            ]
        );
        Ok(())
    }

    #[test]
    fn adopted_common_template_222_compiles_trailing_change_action() -> Result<()> {
        const ID: &str = "e3000000-0000-4000-8000-0000000000b1";
        const BASE: &str = "e3000000-0000-4000-8000-0000000000b2";
        let ctx = DescriptorContext::standalone("2.22");
        let xml = format!(
            r#"<MetaDataObject version="2.22"><CommonTemplate uuid="{ID}">
              <Properties>
                <ObjectBelonging>Adopted</ObjectBelonging>
                <Name>Sample</Name>
                <Comment/>
                <ExtendedConfigurationObject>{BASE}</ExtendedConfigurationObject>
                <ActionOnConfigurationObjectMissing>Warning</ActionOnConfigurationObjectMissing>
                <TemplateType>SpreadsheetDocument</TemplateType>
                <ActionOnConfigurationExtensionChangeError>Ignore</ActionOnConfigurationExtensionChangeError>
              </Properties>
            </CommonTemplate></MetaDataObject>"#
        );
        let bytes = compile_descriptor(
            "CommonTemplate",
            Path::new("CommonTemplates/Sample.xml"),
            xml.as_bytes(),
            &ctx,
        )?;
        let text = std::str::from_utf8(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes))?;
        let tree = crate::metadata_model::brace::parse_row(text.as_bytes())?;
        let payload = tree.at(&[1]).and_then(|n| n.as_list()).unwrap();
        assert_eq!(payload[0].as_atom(), Some("5"));
        assert_eq!(payload[3].as_atom(), Some("2"));
        let header = payload[1].as_list().unwrap();
        assert_eq!(header[0].as_atom(), Some("4"));
        assert_eq!(header.last().and_then(|n| n.as_atom()), Some("1"));
        assert!(
            header[5..]
                .iter()
                .any(|field| field.as_atom() == Some(BASE))
        );

        let auto_xml = xml.replace(
            "<ActionOnConfigurationExtensionChangeError>Ignore</ActionOnConfigurationExtensionChangeError>",
            "<ActionOnConfigurationExtensionChangeError>Auto</ActionOnConfigurationExtensionChangeError>",
        );
        let auto_bytes = compile_descriptor(
            "CommonTemplate",
            Path::new("CommonTemplates/Sample.xml"),
            auto_xml.as_bytes(),
            &ctx,
        )?;
        let auto_text = std::str::from_utf8(
            auto_bytes
                .strip_prefix(&[0xEF, 0xBB, 0xBF])
                .unwrap_or(&auto_bytes),
        )?;
        let auto_tree = crate::metadata_model::brace::parse_row(auto_text.as_bytes())?;
        let auto_payload = auto_tree.at(&[1]).and_then(|n| n.as_list()).unwrap();
        assert_eq!(auto_payload[0].as_atom(), Some("5"));
        assert_eq!(auto_payload[3].as_atom(), Some("3"));
        Ok(())
    }

    #[test]
    fn own_parameter_rejects_empty_use_in_an_extension() {
        for version in ["2.20", "2.21", "2.22"] {
            let xml = format!(
                r#"<MetaDataObject version="{version}"><FunctionalOptionsParameter uuid="00000000-0000-0000-0000-000000000007">
                <Properties><Name>Scope</Name><Synonym/><Comment/><Use/></Properties>
                </FunctionalOptionsParameter></MetaDataObject>"#
            );
            let err = compile_descriptor(
                "FunctionalOptionsParameter",
                Path::new("FunctionalOptionsParameters/Scope.xml"),
                xml.as_bytes(),
                &DescriptorContext::standalone(version),
            )
            .unwrap_err();
            assert!(err.to_string().contains("FunctionalOptionsParameter.Use"));
        }
    }

    #[test]
    fn adopted_parameter_writes_the_count_of_an_empty_use_list() -> Result<()> {
        for version in ["2.20", "2.21", "2.22"] {
            let xml = format!(
                r#"<MetaDataObject version="{version}"><FunctionalOptionsParameter uuid="6ef83805-3daf-5a88-ac48-abff296e3963">
                <InternalInfo/><Properties><ObjectBelonging>Adopted</ObjectBelonging>
                <Name>Scope</Name><Comment/>
                <ExtendedConfigurationObject>3f5d000b-bbaf-5b54-bfcb-a37961d90739</ExtendedConfigurationObject>
                </Properties></FunctionalOptionsParameter></MetaDataObject>"#
            );
            let bytes = compile_descriptor(
                "FunctionalOptionsParameter",
                Path::new("FunctionalOptionsParameters/Scope.xml"),
                xml.as_bytes(),
                &DescriptorContext::standalone(version),
            )?;
            assert!(bytes.ends_with(b"{0,0}\r\n},0}"), "{version}");
        }
        Ok(())
    }

    #[test]
    fn adopted_document_compiles_nil_and_linked_numerators_and_manual_checks() -> Result<()> {
        use crate::metadata_model::index::ObjectEntry;
        use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema};
        let guid = "216e0434-4ec5-4d1b-8e60-643d982d5fd9";
        let base = "c8ee53eb-ddd9-5acd-a07e-0ef94fdf6a50";
        for (profile, manual, linked) in [
            (ProfileId::V8_3_27, false, false),
            (ProfileId::V8_5_1, false, false),
            (ProfileId::V8_5_4, false, false),
            (ProfileId::V8_5_4, true, false),
            (ProfileId::V8_3_27, false, true),
            (ProfileId::V8_5_1, false, true),
            (ProfileId::V8_5_4, true, true),
        ] {
            let version = profile.xml_version();
            let mut context = DescriptorContext::standalone(version);
            let (control, value, expected) = if linked {
                let name = "DocumentNumerator.Shared";
                let id = "c81322d2-e931-5e1e-bb1d-35044b4fdc47";
                context.index.objects.insert(
                    name.into(),
                    ObjectEntry {
                        kind: "DocumentNumerator".into(),
                        name: "Shared".into(),
                        uuid: id.into(),
                        full_name: name.into(),
                        path: "DocumentNumerators/Shared.xml".into(),
                    },
                );
                context.index.objects_by_uuid.insert(id.into(), name.into());
                (
                    "",
                    format!("<Numerator>{name}</Numerator>"),
                    format!("{id},1,9"),
                )
            } else {
                (
                    "<xr:PropertyState><xr:Property>NumberLength</xr:Property><xr:State>Extended</xr:State></xr:PropertyState>",
                    "<Numerator/><NumberLength>12</NumberLength>".to_owned(),
                    "00000000-0000-0000-0000-000000000000,1,12".to_owned(),
                )
            };
            let types: String = ResolvedSchema::resolve_cached(ObjectKind::Document, profile)
                .produced_types
                .iter()
                .enumerate()
                .map(|(i, ty)| {
                    format!(
                        r#"<xr:GeneratedType name="{}.Example" category="{}">
                        <xr:TypeId>30000000-0000-4000-8000-{i:012}</xr:TypeId>
                        <xr:ValueId>40000000-0000-4000-8000-{i:012}</xr:ValueId>
                    </xr:GeneratedType>"#,
                        ty.designer_type_prefix, ty.category,
                    )
                })
                .collect();
            let state = if manual {
                "<xr:PropertyState><xr:Property>Numerator</xr:Property><xr:State>CheckedManual</xr:State></xr:PropertyState>"
            } else {
                ""
            };
            let xml = format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="{version}">
                <Document uuid="fe87cad8-b9d5-5f0e-8253-3117ee178bd8">
                <InternalInfo>{types}{state}{control}</InternalInfo>
                <Properties><ObjectBelonging>Adopted</ObjectBelonging>
                <Name>Example</Name><Comment/><ExtendedConfigurationObject>{base}</ExtendedConfigurationObject>
                {value}<RegisterRecords/>
                </Properties><ChildObjects/></Document></MetaDataObject>"#
            );
            let bytes = compile_descriptor(
                "Document",
                Path::new("Documents/Example.xml"),
                xml.as_bytes(),
                &context,
            )?;
            let row = std::str::from_utf8(&bytes)?.replace("\r\n", "");
            assert!(row.contains(&format!(",{guid},2,")), "{row}");
            let tail = if manual {
                format!("{base},0,1,{guid},3")
            } else if version == "2.22" {
                format!("{base},0,0,3")
            } else {
                format!("{base},0")
            };
            assert!(row.contains(&format!("{tail}}}}},{expected},")), "{row}");
        }
        Ok(())
    }

    #[test]
    fn adopted_notify_length_properties_compile_to_state_four() -> Result<()> {
        const ID: &str = "ec474baa-f0cd-5632-89fa-f3f111593568";
        use ibcmd_format_schema::extension_properties::guid_for;
        let ctx = DescriptorContext::standalone("2.20");
        let xml = format!(
            r#"<MetaDataObject version="2.20"><Catalog uuid="{ID}"><InternalInfo><xr:PropertyState><xr:Property>CodeLength</xr:Property><xr:State>Notify</xr:State></xr:PropertyState><xr:PropertyState><xr:Property>DescriptionLength</xr:Property><xr:State>Notify</xr:State></xr:PropertyState></InternalInfo><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name><Comment/><ExtendedConfigurationObject>68f0d800-b117-545d-8cda-078d9ad274f6</ExtendedConfigurationObject><CodeLength>15</CodeLength><DescriptionLength>50</DescriptionLength></Properties></Catalog></MetaDataObject>"#
        );
        let doc = MetadataXml::parse(xml.as_bytes())?;
        let mut headers = BTreeMap::new();
        collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut headers)?;
        let header = headers.get(ID).context("catalog header")?;
        let text = crate::metadata_model::brace::serialize(&Brace::List(header.1.clone()))
            .replace("\r\n", "");
        let code = guid_for("Catalog", "CodeLength").unwrap();
        let desc = guid_for("Catalog", "DescriptionLength").unwrap();
        assert!(text.contains(&format!("{code},4")), "{text}");
        assert!(text.contains(&format!("{desc},4")), "{text}");
        Ok(())
    }

    #[test]
    fn adopted_property_states_from_xml_restore_the_native_header() -> Result<()> {
        const ID: &str = "e3000000-0000-4000-8000-000000000012";
        use ibcmd_format_schema::extension_properties::guid_for;
        let ctx = DescriptorContext::standalone("2.20");
        for (kind, property, value, state) in [
            ("Catalog", "AuxiliaryFolderChoiceForm", "", 3),
            ("Catalog", "AuxiliaryFolderForm", "", 3),
            ("Task", "DescriptionLength", "25", 2),
            ("Task", "MainAddressingAttribute", "", 2),
            ("BusinessProcess", "Task", "", 2),
            ("Catalog", "DefaultFolderForm", "", 2),
        ] {
            let xml = format!(
                r#"<MetaDataObject version="2.20"><{kind} uuid="{ID}"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name><Comment/><{property}>{value}</{property}></Properties></{kind}></MetaDataObject>"#
            );
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let mut headers = BTreeMap::new();
            collect_headers(doc.object()?, &ctx, &BTreeMap::new(), &mut headers)?;
            assert_eq!(headers[ID].0, false);
            assert_eq!(
                headers[ID].1,
                [
                    Brace::num(1),
                    Brace::num(1),
                    Brace::uuid(guid_for(kind, property).unwrap()),
                    Brace::num(state),
                    Brace::nil_uuid(),
                    Brace::num(0)
                ],
                "{kind} {property}"
            );
        }
        let invalid = MetadataXml::parse(br#"<MetaDataObject version="2.20">
            <Task uuid="e3000000-0000-4000-8000-000000000012">
                <InternalInfo><PropertyState><Property>DescriptionLength</Property><State>Extended</State></PropertyState></InternalInfo>
                <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name><Comment/><DescriptionLength>25</DescriptionLength></Properties>
            </Task></MetaDataObject>"#)?;
        let err = collect_headers(
            invalid.object()?,
            &ctx,
            &BTreeMap::new(),
            &mut BTreeMap::new(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("Task.DescriptionLength"));
        Ok(())
    }

    #[test]
    fn adopted_property_states_reference_keeps_hidden_entries_but_respects_edits() -> Result<()> {
        const ID: &str = "e3000000-0000-4000-8000-000000000013";
        const BASE: &str = "b3000000-0000-4000-8000-000000000013";
        const AUX: &str = "98388ad1-7b6f-4049-bfdb-02b3e3789cdc";
        const LENGTH: &str = "37f2fa9d-b276-11d4-9435-004095e12fc7";
        const HIERARCHICAL: &str = "b0ec341d-eede-4bb4-b303-ed50020b4c7f";
        let row = format!(
            "{{1,{{3,{{1,0,{ID}}},\"Example\",{{0}},\"\",1,3,{AUX},0,{LENGTH},2,{HIERARCHICAL},0,{BASE},0}},0}}"
        );
        use crate::extension::adoption;
        let (normalized, stored) =
            crate::mssql_dump::extension::normalize_reference_descriptor(&row)?;
        let parse = |props| -> Result<Element> {
            let xml = format!(
                r#"<MetaDataObject version="2.20"><Catalog uuid="{ID}"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name><Comment/>{props}</Properties></Catalog></MetaDataObject>"#
            );
            Ok(MetadataXml::parse(xml.as_bytes())?.object()?.clone())
        };
        let reference = parse(
            "<AuxiliaryObjectForm/><CodeLength>9</CodeLength><Hierarchical>false</Hierarchical>",
        )?;
        let ctx = DescriptorContext::standalone("2.20");
        for (props, edited) in [
            ("<CodeLength>9</CodeLength>", false),
            ("<Hierarchical>true</Hierarchical>", true),
        ] {
            let original = parse(props)?;
            let mut merged = original.clone();
            let mut inherited = BTreeMap::new();
            merge_uncontrolled_properties(&mut merged, &reference, &stored, &mut inherited)?;
            let mut headers = BTreeMap::new();
            collect_headers(&original, &ctx, &inherited, &mut headers)?;
            let mut tree = crate::metadata_model::brace::parse_row(normalized.as_bytes())?;
            replace_headers(&mut tree, &headers)?;
            let encoded = String::from_utf8(serialize_row(&tree))?;
            let adopted = adoption::parse(adoption::header_of(&encoded, ID).unwrap()).unwrap();
            assert_eq!(adopted.extended_object, BASE);
            assert_eq!(adopted.state(AUX), Some(0));
            assert_eq!(adopted.state(LENGTH), (!edited).then_some(2));
            assert_eq!(
                adopted.state(HIERARCHICAL),
                Some(if edited { 2 } else { 0 })
            );
        }

        let unknown = "00000000-1111-2222-3333-444444444444";
        let (_, invalid) = crate::mssql_dump::extension::normalize_reference_descriptor(
            &row.replace(AUX, unknown),
        )?;
        let error = collect_headers(&parse("")?, &ctx, &invalid, &mut BTreeMap::new()).unwrap_err();
        assert!(error.to_string().contains(unknown));
        Ok(())
    }

    #[test]
    fn root_form_and_style_are_controlled_when_present() {
        let root = source_fixture();
        let context = DescriptorContext::new(&root.0, "2.21").unwrap();
        let xml = "<MetaDataObject><Configuration uuid=\"10000000-0000-4000-8000-000000000001\"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Test</Name><Comment/><DefaultSearchForm/><DefaultStyle/></Properties></Configuration></MetaDataObject>";
        let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
        let mut headers = BTreeMap::new();
        collect_headers(
            doc.object().unwrap(),
            &context,
            &BTreeMap::new(),
            &mut headers,
        )
        .unwrap();
        let header = headers.values().next().unwrap();
        let encoded = format!("{header:?}");
        assert!(encoded.contains("5e3c8a23-7453-4785-a338-2c0d78700e74"));
        assert!(encoded.contains("ac8f7099-e6c4-4a11-aa97-26105d03cfbc"));
    }

    #[test]
    fn adopted_style_item_without_type_uses_native_uncontrolled_default() {
        let xml = "<MetaDataObject><StyleItem uuid=\"10000000-0000-4000-8000-000000000001\"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Style</Name><Comment/></Properties></StyleItem></MetaDataObject>";
        let document = MetadataXml::parse(xml.as_bytes()).unwrap();
        let mut element = document.object().unwrap().clone();
        fill_uncontrolled(&mut element);
        assert_eq!(
            element
                .path(&["Properties", "Type"])
                .map(|x| x.text.as_str()),
            Some("Color")
        );
        assert_eq!(
            element
                .path(&["Properties", "Value"])
                .map(|x| x.text.as_str()),
            Some("#000000")
        );
    }

    #[test]
    fn adopted_style_items_use_native_uncontrolled_color_and_font_values() {
        let root = source_fixture();
        let context = DescriptorContext::new(&root.0, "2.20").unwrap();

        let color_xml = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><StyleItem uuid="10000000-0000-4000-8000-000000000011"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>AdoptedColor</Name><Comment/><ExtendedConfigurationObject>20000000-0000-4000-8000-000000000011</ExtendedConfigurationObject><Type>Color</Type></Properties></StyleItem></MetaDataObject>"#;
        let color_bytes = compile_descriptor(
            "StyleItem",
            &root.0.join("StyleItems/AdoptedColor.xml"),
            color_xml.as_bytes(),
            &context,
        )
        .unwrap();
        let color_text = String::from_utf8(color_bytes).unwrap().replace("\r\n", "");
        assert!(
            color_text.contains("{3,0,{\"#\",9cd510c7-abfc-11d4-9434-004095e12fc7,2,{3,0,{0}}}"),
            "adopted color must store RGB #000000 {{3,0,{{0}}}}: {color_text}"
        );
        assert!(
            !color_text.contains("{3,2,{8}}"),
            "adopted color must not store named web:Black {{3,2,{{8}}}}: {color_text}"
        );

        let font_xml = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><StyleItem uuid="10000000-0000-4000-8000-000000000012"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>AdoptedFont</Name><Comment/><ExtendedConfigurationObject>20000000-0000-4000-8000-000000000012</ExtendedConfigurationObject><Type>Font</Type></Properties></StyleItem></MetaDataObject>"#;
        let font_bytes = compile_descriptor(
            "StyleItem",
            &root.0.join("StyleItems/AdoptedFont.xml"),
            font_xml.as_bytes(),
            &context,
        )
        .unwrap();
        let font_text = String::from_utf8(font_bytes).unwrap().replace("\r\n", "");
        assert!(
            font_text.contains(
                "{3,1,{\"#\",9cd510c8-abfc-11d4-9434-004095e12fc7,1,{7,2,0,{-20},1,100},0}"
            ),
            "adopted font must store style:TextFont {{7,2,0,{{-20}},1,100}}: {font_text}"
        );
        assert!(
            !font_text.contains("{7,3,0,1,100}"),
            "adopted font must not store AutoFont {{7,3,0,1,100}}: {font_text}"
        );

        let explicit_color_xml = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20"><StyleItem uuid="10000000-0000-4000-8000-000000000013"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>ExplicitColor</Name><Comment/><ExtendedConfigurationObject>20000000-0000-4000-8000-000000000013</ExtendedConfigurationObject><Type>Color</Type><Value xsi:type="v8ui:Color">#112233</Value></Properties></StyleItem></MetaDataObject>"#;
        let explicit_bytes = compile_descriptor(
            "StyleItem",
            &root.0.join("StyleItems/ExplicitColor.xml"),
            explicit_color_xml.as_bytes(),
            &context,
        )
        .unwrap();
        let explicit_text = String::from_utf8(explicit_bytes)
            .unwrap()
            .replace("\r\n", "");
        assert!(
            explicit_text.contains("{3,0,{17,34,51}}") || explicit_text.contains("{3,0,{3351057}}"),
            "explicit adopted color must be preserved: {explicit_text}"
        );
    }

    fn source_fixture() -> ExportScratch {
        let root = ExportScratch(
            std::env::temp_dir().join(format!("ibcmd-cfe-builder-test-{}", uuid::Uuid::new_v4())),
        );
        std::fs::create_dir_all(root.0.join("Languages")).unwrap();
        std::fs::write(root.0.join("Configuration.xml"),include_bytes!("../../tests/fixtures/native-evidence/extension-empty/native-8.5.1/Configuration.xml")).unwrap();
        std::fs::write(
            root.0.join("Languages/Русский.xml"),
            include_bytes!(
                "../../tests/fixtures/native-evidence/extension-empty/native-8.5.1/Language.xml"
            ),
        )
        .unwrap();
        root
    }
    #[test]
    fn empty_native_extension_compiles_from_sources_without_base_rows() {
        let _export = crate::test_scratch::extension_export_lock();
        let root = source_fixture();
        let compilation = patch(&root.0, InfobaseConfigSourceVersion::V2_21).unwrap();
        assert_eq!(
            (
                compilation.source_files,
                compilation.metadata_files,
                compilation.asset_files
            ),
            (2, 2, 0)
        );
        let names = compilation
            .patch
            .entries()
            .iter()
            .map(|e| e.target().key().as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(names.len(), 3);
        assert!(names.contains("configinfo"));
        for forbidden in ["root", "version", "versions"] {
            assert!(!names.contains(forbidden));
        }
    }

    #[test]
    fn cfe_readback_accepts_only_empty_modules_of_exported_forms() -> Result<()> {
        use std::fs;

        let _export = crate::test_scratch::extension_export_lock();
        let scratch = crate::test_scratch::TestScratch::new("cfe-empty-form-module");
        let root = scratch.join("source");
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/external/adopted/catalog_modules/input.cfe");
        let archive = ibcmd_cf::archive::decode_packed_archive(
            fs::File::open(input)?,
            ibcmd_core::limits::ResourceLimits::default(),
            ibcmd_core::artifact::StorageProfileId::parse("storage:cfe-bootstrap")?,
        )?;
        let version = InfobaseConfigSourceVersion::V2_20;
        crate::extension::export_packed_cf_archive_to_source(
            archive.clone(),
            &root,
            false,
            version,
        )?;
        let entries = archive
            .into_parts()
            .2
            .into_iter()
            .map(|entry| entry.into_parts())
            .collect();
        let context = DescriptorContext::new(&root, version.as_str())?;
        let verify = || {
            verify_source(
                &root,
                &entries,
                version,
                None,
                &context,
                &DescriptorOverrides::new(),
                &ProjectedForms::new(),
                Some(&scratch),
            )
        };

        // The native fixture has the complete adopted form and no module text.
        let module = "Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form/Module.bsl";
        assert!(!root.join(module).try_exists()?);
        fs::create_dir_all(root.join(module).parent().unwrap())?;
        fs::write(root.join(module), b"")?;
        verify()?;

        let missing = |path: &str| {
            let error = verify().expect_err("missing source must fail verification");
            let issues = &error.downcast_ref::<BuildFailures>().unwrap().issues;
            assert_eq!(issues.len(), 1, "{error:#}");
            assert_eq!(issues[0].code, "extension_roundtrip_file_missing");
            assert_eq!(issues[0].element, path);
        };
        for text in ["\u{feff} \r\n", "// authored", "\u{feff}\u{feff}"] {
            fs::write(root.join(module), text)?;
            missing(module);
        }
        fs::write(root.join(module), "\u{feff}")?;
        for path in [
            "Catalogs/Справочник/Forms/Other/Ext/Form/Module.bsl",
            "CommonModules/Other/Ext/Module.bsl",
        ] {
            fs::create_dir_all(root.join(path).parent().unwrap())?;
            fs::write(root.join(path), b"")?;
            missing(path);
            fs::remove_file(root.join(path))?;
        }
        Ok(())
    }

    #[test]
    fn extension_roundtrip_reports_all_unexported_source_files() {
        let _export = crate::test_scratch::extension_export_lock();
        let root = source_fixture();
        std::fs::write(root.0.join("first.txt"), b"first extra input").unwrap();
        std::fs::write(root.0.join("second.txt"), b"second extra input").unwrap();

        let error = patch(&root.0, InfobaseConfigSourceVersion::V2_21)
            .err()
            .expect("a package with unexported input must not compile");
        let failures = error.downcast_ref::<BuildFailures>().unwrap();
        assert_eq!(
            failures
                .issues
                .iter()
                .map(|issue| (issue.code, issue.element.as_str()))
                .collect::<Vec<_>>(),
            [
                ("extension_roundtrip_file_missing", "first.txt"),
                ("extension_roundtrip_file_missing", "second.txt"),
            ]
        );
    }

    #[test]
    fn adopted_metadata_fills_uncontrolled_encoder_values() {
        let input = r#"<MetaDataObject version="2.20">
          <CommonAttribute><Properties><ObjectBelonging>Adopted</ObjectBelonging>
          <FullTextSearch>DontUse</FullTextSearch></Properties></CommonAttribute>
        </MetaDataObject>"#;
        let doc = MetadataXml::parse(input.as_bytes()).unwrap();
        let mut element = doc.object().unwrap().clone();
        fill_uncontrolled(&mut element);
        let properties = element.child("Properties").unwrap();
        assert_eq!(properties.child_text("FullTextSearch"), Some("DontUse"));
        assert_eq!(properties.child_text("DataSeparation"), Some("DontUse"));
        assert_eq!(
            properties.child_text("SeparatedDataUse"),
            Some("Independently")
        );
        let group = input.replace("CommonAttribute", "CommandGroup");
        let doc = MetadataXml::parse(group.as_bytes()).unwrap();
        let mut element = doc.object().unwrap().clone();
        fill_uncontrolled(&mut element);
        assert_eq!(
            element
                .child("Properties")
                .unwrap()
                .child_text("Representation"),
            Some("Auto")
        );
    }

    #[test]
    fn adopted_reference_metadata_fills_the_native_search_order() {
        for kind in ["ExchangePlan", "ChartOfCharacteristicTypes"] {
            let xml = format!(
                r#"<MetaDataObject version="2.20"><{kind}><Properties>
                <ObjectBelonging>Adopted</ObjectBelonging><Name>Sample</Name>
                </Properties></{kind}></MetaDataObject>"#,
            );
            let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
            let mut element = doc.object().unwrap().clone();
            fill_uncontrolled(&mut element);
            let fields = element
                .path(&["Properties", "InputByString"])
                .unwrap()
                .children_named("Field")
                .map(|field| field.text.as_str())
                .collect::<Vec<_>>();
            assert_eq!(
                fields,
                [
                    format!("{kind}.Sample.StandardAttribute.Description"),
                    format!("{kind}.Sample.StandardAttribute.Code"),
                ]
            );
        }
    }

    #[test]
    fn unknown_controlled_property_is_refused_instead_of_dropped() {
        let _export = crate::test_scratch::extension_export_lock();
        let root = source_fixture();
        let path = root.0.join("Languages/Русский.xml");
        let xml = std::fs::read_to_string(&path).unwrap().replace(
            "<Comment/>",
            "<Comment/><UnmappedProperty>true</UnmappedProperty>",
        );
        std::fs::write(&path, xml).unwrap();
        let error = patch(&root.0, InfobaseConfigSourceVersion::V2_21)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("UnmappedProperty") && error.contains("no evidenced extension property"),
            "{error}"
        );
    }
}
