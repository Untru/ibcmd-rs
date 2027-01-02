//! Closed, fully reconstructed initial descriptors. Static owners contribute
//! only a registry row; generated and singleton owners return typed facts.
use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::{
    self as rights, Layout as RoleLayout,
};
use ibcmd_compiler_families::compiler::bodies::style::{
    self, Layout as StyleLayout, StyleItemKind,
};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    bodies_flowchart::GraphicalLayout,
    brace::{Brace, parse_row_strict},
    common::{
        Header, style_item_uses_modern_palette, validate_registry_identity,
        validate_registry_synonyms,
    },
    compile_descriptor,
    export::{
        ExportContext, ObjectNames, decode_object, names::owned_objects_strict, object_names,
        owned_object_names, write_document,
    },
    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
    root::ConfigurationShape,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    schema::service_relations,
    service_cache::{
        ATTRIBUTE_TAG, COMMON_FORM_KIND, CONSTANT_KIND, DATA_PROCESSOR_KIND, DOCUMENT_KIND,
        FORM_KIND, FUNCTIONAL_OPTION_KIND, LANGUAGE_KIND, REPORT_KIND, StaticRegistryKind,
        TABULAR_SECTION_TAG,
        command_service_cache::{COMMAND_GROUP_KIND, COMMON_COMMAND_KIND},
        subsystem_service_cache::{SUBSYSTEM_KIND, SUBSYSTEM_MAX_NESTING_DEPTH},
    },
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use super::{
    accumulation_registers::{self, AccumulationRegister},
    command_groups, common_commands,
    constants::{self, Constant},
    external_sources,
    functional_options::{self, FunctionalOption},
    generated_types::Generated,
    information_registers::{self, InformationRegister},
    nested_external_sources::{Graph, StagedGraph},
    subsystems,
};

pub(super) fn admitted(kind: &str) -> bool {
    StaticRegistryKind::from_kind(kind).is_some()
        || kind == RoleLayout::KIND
        || kind == super::subscriptions::KIND
        || kind == service_relations::BOT_KIND
        || kind == ibcmd_restructure::service_cache::WebSocketClientLayout::KIND
        || Generated::admitted(kind)
        || matches!(
            kind,
            CONSTANT_KIND
                | FUNCTIONAL_OPTION_KIND
                | COMMAND_GROUP_KIND
                | COMMON_COMMAND_KIND
                | COMMON_FORM_KIND
                | SUBSYSTEM_KIND
        )
        || kind == information_registers::KIND
        || kind == StyleLayout::KIND
        || kind == super::scheduled_jobs::KIND
        || super::nonpersistent::admitted(kind)
        || kind == super::account_charts::KIND
        || kind == super::calculation_registers::KIND
        || kind == super::accounting_registers::KIND
        || kind == ibcmd_restructure::service_cache::filter_service_cache::KIND
        || kind == super::sequences::KIND
        || kind == super::document_journals::KIND
        || kind == super::characteristic_charts::KIND
        || kind == super::calculation_charts::KIND
        || super::business_task::admitted(kind)
        || kind == accumulation_registers::KIND
        || kind == ibcmd_restructure::schema::external_data_source_layout::KIND
        || kind == ibcmd_restructure::schema::common_attribute_layout::KIND
}

struct Candidate {
    kind: String,
    header: Header,
    tree: Brace,
    path: PathBuf,
    xml: Arc<Vec<u8>>,
    /// The measured FunctionalOptionsParameter has a single ordinary
    /// Document owner in this same closed graph.
    reference: Option<String>,
    generated: Option<Generated>,
    external: Option<external_sources::Owner>,
    typed_names: Option<ObjectNames>,
}

pub(super) struct VerifiedDescriptor {
    pub header: Header,
    pub generated: Option<Generated>,
    pub external: Option<external_sources::Owner>,
    pub external_graph: Option<Graph>,
    pub constant: Option<Constant>,
    pub functional_option: Option<FunctionalOption>,
    pub information_register: Option<InformationRegister>,
    pub accumulation_register: Option<AccumulationRegister>,
    pub account_chart: Option<super::account_charts::AccountChart>,
    pub calculation_register: Option<super::calculation_registers::Register>,
    pub accounting_register: Option<super::accounting_registers::AccountingRegister>,
    pub filter: Option<super::filter_criteria::Filter>,
    pub sequence: Option<super::sequences::Sequence>,
    pub journal: Option<super::document_journals::Journal>,
    pub characteristic_chart: Option<super::characteristic_charts::Chart>,
    pub calculation_chart: Option<super::calculation_charts::Chart>,
    pub business_task: Option<super::business_task::Owner>,
    pub command_group: Option<super::command_groups::CommandGroupFacts>,
    pub common_command: Option<super::common_commands::CommandFacts>,
    pub common_form: Option<ibcmd_metadata_model::metadata_model::common::CommonFormServiceFacts>,
    pub subsystem: Option<super::subsystems::SubsystemFacts>,
    pub plain_owner: Option<super::nonpersistent::Owner>,
    pub scheduled_job: Option<super::scheduled_jobs::Job>,
    role: bool,
    style: bool,
}

#[allow(clippy::too_many_arguments)]
fn collect_nested_subsystems(
    owner_tree: &Brace,
    owner_dir: &std::path::Path,
    owner_full_name: &str,
    folder: &str,
    staged: &BTreeMap<String, &Vec<u8>>,
    context: &ExportContext,
    names: &mut HashSet<String>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    candidates: &mut Vec<Candidate>,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth < SUBSYSTEM_MAX_NESTING_DEPTH,
        "subsystem nesting depth limit exceeded"
    );
    for (child_kind, child_uuid) in owned_objects_strict(owner_tree)? {
        ensure!(
            child_kind == SUBSYSTEM_KIND,
            "subsystem descriptor has unrepresented child kind {child_kind}"
        );
        let blob = staged
            .get(&child_uuid)
            .with_context(|| format!("missing descriptor {child_uuid}"))?;
        let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
        let model = decode_object(SUBSYSTEM_KIND, &tree, context)
            .with_context(|| format!("invalid {SUBSYSTEM_KIND} descriptor {child_uuid}"))?;
        let xml = Arc::new(write_document(&model, &context.version).into_bytes());
        let document = MetadataXml::parse(&xml)?;
        let element = document.object()?;
        let properties = element
            .child("Properties")
            .context("descriptor has no properties")?;
        let header = Header::from_properties(
            element.attr("uuid").context("descriptor has no UUID")?,
            properties,
        );
        ensure!(
            header.uuid == child_uuid,
            "descriptor identity differs from staged owner"
        );
        validate_registry_identity(&header.name, &header.synonym)?;
        ensure!(
            ibcmd_1c_text::is_source_path_segment(&header.name),
            "descriptor has an unrepresentable source name"
        );
        let full_name = format!("{owner_full_name}.{SUBSYSTEM_KIND}.{}", header.name);
        ensure!(
            names.insert(full_name.to_lowercase()),
            "descriptor name has another owner in its metadata family"
        );
        let identities = owned_object_names(SUBSYSTEM_KIND, &tree, owner_full_name)?;
        ensure!(
            identities.uuid == child_uuid && identities.full_name == full_name,
            "verified descriptor identity differs from its owner"
        );
        ensure!(
            identities.children.is_empty()
                && identities.types.is_empty()
                && identities.type_definition.is_none(),
            "registry-only descriptor has unrepresented children or generated types"
        );
        ensure!(
            element.child("ChildObjects").is_none_or(|node| node
                .children
                .iter()
                .all(|child| child.name == SUBSYSTEM_KIND)),
            "registry-only descriptor has unrepresented child objects"
        );
        let path = owner_dir.join(folder).join(format!("{}.xml", header.name));
        let next_owner_dir = owner_dir.join(folder).join(&header.name);
        files.push((path.clone(), xml.clone()));
        let child_tree = tree.clone();
        candidates.push(Candidate {
            kind: SUBSYSTEM_KIND.to_owned(),
            header,
            tree,
            path,
            xml,
            reference: None,
            generated: None,
            external: None,
            typed_names: None,
        });
        collect_nested_subsystems(
            &child_tree,
            &next_owner_dir,
            &full_name,
            folder,
            staged,
            context,
            names,
            files,
            candidates,
            depth + 1,
        )?;
    }
    Ok(())
}

// The physical writer follows the root layout. Only a V76 root verified by
// decode_object against the 8.3.27 projection may cross this boundary. Its
// supported children still undergo the ordinary type and AST checks below.
pub(super) fn descriptor_writer<'a>(
    context: &'a ExportContext,
    shape: ConfigurationShape,
    children: &[(String, Vec<String>)],
) -> &'a str {
    use super::{BootstrapProfile, Compat};
    let (version, _) = BootstrapProfile::Platform83.version_and_newest();
    if shape != ConfigurationShape::V76
        || context.version != version
        || context.compat != Compat(8, 3, 27)
    {
        return &context.version;
    }
    let mut kinds = HashSet::new();
    for (kind, ids) in children {
        if !ids.is_empty()
            && (!super::supported_descriptor_kind(kind) || !kinds.insert(kind.as_str()))
        {
            return &context.version;
        }
    }
    if kinds.contains(LANGUAGE_KIND) && kinds.iter().any(|kind| *kind != LANGUAGE_KIND) {
        BootstrapProfile::Platform85.version_and_newest().0
    } else {
        &context.version
    }
}

pub(super) struct VerifiedGraph {
    pub headers: HashMap<String, VerifiedDescriptor>,
    pub graphical_layout: GraphicalLayout,
}

/// Require complete stored AST identity after a typed roundtrip in the
/// actual staged root's layout and closed graph. The tolerant export of a
/// descriptor alone cannot justify publication.
pub(super) fn verify(
    root: &Brace,
    children: &[(String, Vec<String>)],
    staged: &BTreeMap<String, &Vec<u8>>,
    external_graphs: &BTreeMap<String, StagedGraph>,
    context: &ExportContext,
    owned_forms: &super::owned_forms::InitialOwnedForms,
    physical_commands: Option<&mut command_groups::PhysicalCommands>,
) -> Result<VerifiedGraph> {
    let mut total = 0usize;
    let mut candidate_count = 0usize;
    for (kind, objects) in children {
        total = total
            .checked_add(objects.len())
            .context("registry descriptor count is not representable")?;
        if admitted(kind) {
            candidate_count = candidate_count
                .checked_add(objects.len())
                .context("registry-only descriptor count is not representable")?;
        }
    }
    let shape = ibcmd_metadata_model::metadata_model::root::export::stored_shape(root)?;
    // The caller has validated this root for the selected target. Keep
    // the closed compiler check for a graph containing resources alone.
    let writer = descriptor_writer(context, shape, children);
    if candidate_count == 0
        && owned_forms.is_empty()
        && physical_commands.is_none()
        && writer == context.version
    {
        return Ok(VerifiedGraph {
            headers: HashMap::new(),
            graphical_layout: GraphicalLayout::for_target(context),
        });
    }
    let anchor = PathBuf::from("ibcmd-closed-static-registry-descriptors");
    let configuration = decode_object("Configuration", root, context)?;
    let xml = write_document(&configuration, writer);
    let mut files = Vec::new();
    let mut form_paths = BTreeMap::new();
    let mut command_candidates = Vec::new();
    files.try_reserve_exact(
        total
            .checked_add(1)
            .context("descriptor inventory count overflow")?,
    )?;
    files.push((anchor.join("Configuration.xml"), Arc::new(xml.into_bytes())));
    let mut candidates = Vec::new();
    candidates.try_reserve_exact(candidate_count)?;
    let mut names = HashSet::new();
    names.try_reserve(total)?;
    let mut style_items = HashMap::new();
    for (kind, objects) in children {
        if objects.is_empty() {
            continue;
        }
        let folder = ROOT_COLLECTIONS
            .iter()
            .chain(NESTED_COLLECTIONS)
            .find_map(|(folder, name)| (*name == kind).then_some(*folder))
            .with_context(|| format!("no descriptor source collection for {kind}"))?;
        for object in objects {
            let blob = staged
                .get(object)
                .with_context(|| format!("missing descriptor {object}"))?;
            let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
            let model = decode_object(kind, &tree, context)
                .with_context(|| format!("invalid {kind} descriptor {object}"))?;
            // The projected properties stay unchanged. The in-memory XML
            // envelope must match the compiler validating its namespaces.
            let xml = Arc::new(write_document(&model, writer).into_bytes());
            let document = MetadataXml::parse(&xml)?;
            let element = document.object()?;
            let properties = element
                .child("Properties")
                .context("descriptor has no properties")?;
            let header = Header::from_properties(
                element.attr("uuid").context("descriptor has no UUID")?,
                properties,
            );
            ensure!(
                header.uuid == *object,
                "descriptor identity differs from staged owner"
            );
            if kind == StyleLayout::ITEM_KIND {
                let kind = match properties.child_text("Type") {
                    Some(StyleLayout::XML_COLOR) => StyleItemKind::Color,
                    Some(StyleLayout::XML_FONT) => StyleItemKind::Font,
                    Some(StyleLayout::XML_BORDER) => StyleItemKind::Border,
                    _ => anyhow::bail!("unrepresented StyleItem type"),
                };
                ensure!(
                    style_items.insert(object.clone(), kind).is_none(),
                    "duplicate StyleItem identity"
                );
            }
            validate_identity(Some(kind), &header.name, &header.synonym)?;
            ensure!(
                ibcmd_1c_text::is_source_path_segment(&header.name),
                "descriptor has an unrepresentable source name"
            );
            let full_name = format!("{kind}.{}", header.name);
            ensure!(
                names.insert(full_name.to_lowercase()),
                "descriptor name has another owner in its metadata family"
            );
            let path = anchor.join(folder).join(format!("{}.xml", header.name));
            files.push((path.clone(), xml.clone()));
            owned_forms.append_sources(object, &path, &mut files, &mut form_paths);
            if physical_commands.is_some()
                && command_groups::physical_owner(kind)
                && !ibcmd_restructure::descriptor::layout(kind)
                    .context("no command owner layout")?
                    .owner_commands(&tree)?
                    .1
                    .is_empty()
            {
                command_candidates.push((kind, object, tree, path, xml));
                continue;
            }
            if !admitted(kind) {
                continue;
            }
            if kind == ibcmd_restructure::schema::common_attribute_layout::KIND {
                // Only ordinary shared fields enter the initial physical graph.
                ensure!(
                    properties.child_text("DataSeparation")
                        == Some(ibcmd_restructure::schema::common_attribute_layout::DataSeparation::DontUse.xml_name()),
                    "initial common attribute data-separation service generation is not implemented"
                );
                for property in [
                    "DataSeparationValue",
                    "DataSeparationUse",
                    "ConditionalSeparation",
                ] {
                    ensure!(
                        properties.child_text(property).is_some_and(str::is_empty),
                        "initial common attribute separation reference is not implemented"
                    );
                }
                // With DataSeparation off these preferences survive in the
                // descriptor only. They do not select a separator schema.
                for property in [
                    "UsersSeparation",
                    "AuthenticationSeparation",
                    "ConfigurationExtensionsSeparation",
                ] {
                    ensure!(
                        ibcmd_restructure::schema::common_attribute_layout::SEPARATION_PREFERENCE_CODES
                            .iter()
                            .any(|(value, _)| properties.child_text(property) == Some(*value)),
                        "unknown common attribute separation preference {property}"
                    );
                }
                let content = properties
                    .child("Content")
                    .context("common attribute content")?;
                ensure!(
                    content.children.iter().all(|item| item
                        .child_text("ConditionalSeparation")
                        .is_some_and(str::is_empty)),
                    "initial common attribute conditional owner use is not implemented"
                );
            }
            if kind == service_relations::INTEGRATION_SERVICE_KIND {
                ensure!(
                    properties.child_text(service_relations::ADDRESS) == Some(""),
                    "initial IntegrationService has an unverified external address"
                );
            }
            let family = StaticRegistryKind::from_kind(kind);
            if family == Some(StaticRegistryKind::PaletteColor) {
                ensure!(
                    context.compat.since_8_5_1(),
                    "PaletteColor requires its measured 8.5 descriptor profile"
                );
            }
            if family == Some(StaticRegistryKind::StyleItem)
                && style_item_uses_modern_palette(properties)
            {
                ensure!(
                    shape == ibcmd_metadata_model::metadata_model::root::ConfigurationShape::V76,
                    "palette StyleItem requires its measured modern stored configuration shape"
                );
            }
            let mut identities = object_names(kind, &tree)?;
            ensure!(
                identities.uuid == *object
                    && identities.full_name == format!("{kind}.{}", header.name),
                "verified descriptor identity differs from its owner"
            );
            let mut typed_names = None;
            let mut external = None;
            let external_graph = external_graphs.get(object);
            let generated = if Generated::admitted(kind) {
                Some(Generated::decode(kind, identities)?)
            } else if kind == ibcmd_restructure::schema::external_data_source_layout::KIND {
                if let Some(graph) = external_graph {
                    files.extend(graph.source_files(&anchor, context)?);
                    // The closed semantic graph below separately verifies
                    // every inline function and named child of this owner.
                    identities.children.clear();
                }
                external = Some(external_sources::Owner::decode(identities)?);
                None
            } else if kind == CONSTANT_KIND || super::nonpersistent::admitted(kind) {
                ensure!(
                    (kind == DATA_PROCESSOR_KIND || identities.children.is_empty())
                        && identities.type_definition.is_none(),
                    "{kind} has unrepresented child or type definition"
                );
                None
            } else if kind == information_registers::KIND
                || kind == accumulation_registers::KIND
                || kind == super::account_charts::KIND
                || kind == super::calculation_registers::KIND
                || kind == super::accounting_registers::KIND
                || kind == ibcmd_restructure::service_cache::filter_service_cache::KIND
                || kind == super::sequences::KIND
                || kind == super::document_journals::KIND
                || kind == super::characteristic_charts::KIND
                || kind == super::calculation_charts::KIND
                || super::business_task::admitted(kind)
            {
                typed_names = Some(identities);
                None
            } else {
                ensure!(
                    identities.children.is_empty()
                        && identities.types.is_empty()
                        && identities.type_definition.is_none(),
                    "registry-only descriptor has unrepresented children or generated types"
                );
                None
            };
            if kind == SUBSYSTEM_KIND {
                ensure!(
                    element.child("ChildObjects").is_none_or(|node| node
                        .children
                        .iter()
                        .all(|child| child.name == SUBSYSTEM_KIND)),
                    "registry-only descriptor has unrepresented child objects"
                );
            } else if typed_names.is_none() && external_graph.is_none() {
                ensure!(
                    element.child("ChildObjects").is_none_or(|node| {
                        node.children.iter().all(|child| {
                            (super::nonpersistent::admitted(kind) && child.name == FORM_KIND)
                                || (kind == DATA_PROCESSOR_KIND
                                    && matches!(
                                        child.name.as_str(),
                                        ATTRIBUTE_TAG | TABULAR_SECTION_TAG
                                    ))
                        })
                    }),
                    "registry-only descriptor has unrepresented child objects"
                );
            }
            let reference = if family == Some(StaticRegistryKind::FunctionalOptionsParameter) {
                let uses = properties
                    .child("Use")
                    .context("functional options parameter has no measured Use")?;
                let [item] = uses.children.as_slice() else {
                    anyhow::bail!(
                        "functional options parameter requires the measured single ordinary document reference"
                    )
                };
                let (owner, name) = item
                    .text
                    .split_once('.')
                    .context("functional options parameter has an unbound reference")?;
                ensure!(
                    owner == DOCUMENT_KIND && !name.is_empty(),
                    "functional options parameter requires the measured ordinary document reference"
                );
                Some(item.text.clone())
            } else {
                None
            };
            let subsystem_tree = (kind == SUBSYSTEM_KIND).then(|| {
                (
                    tree.clone(),
                    anchor.join(folder).join(&header.name),
                    full_name.clone(),
                )
            });
            candidates.push(Candidate {
                kind: kind.clone(),
                header,
                tree,
                path,
                xml,
                reference,
                generated,
                external,
                typed_names,
            });
            if let Some((owner_tree, owner_dir, owner_full_name)) = subsystem_tree {
                collect_nested_subsystems(
                    &owner_tree,
                    &owner_dir,
                    &owner_full_name,
                    folder,
                    staged,
                    context,
                    &mut names,
                    &mut files,
                    &mut candidates,
                    0,
                )?;
            }
        }
    }
    let compiler = DescriptorContext::with_closed_files(&anchor, writer, &files, shape)?;
    owned_forms.verify(&compiler, staged, context, &form_paths)?;
    if let Some(commands) = physical_commands {
        for (kind, owner, tree, path, xml) in command_candidates {
            commands.bind(kind, owner, &tree, &xml, &path, &compiler)?;
        }
    }
    let role_inventory = candidates
        .iter()
        .any(|candidate| candidate.kind == RoleLayout::KIND)
        .then(|| super::roles::inventory(&compiler, &files))
        .transpose()?;
    let mut headers = HashMap::new();
    headers.try_reserve(candidates.len())?;
    for candidate in candidates {
        if let Some(reference) = &candidate.reference {
            let target = compiler.index.objects.get(reference).context(
                "functional options parameter reference is outside the closed descriptor graph",
            )?;
            ensure!(
                target.kind == DOCUMENT_KIND,
                "functional options parameter reference does not name an ordinary document"
            );
        }
        let external_graph = external_graphs
            .get(&candidate.header.uuid)
            .map(|graph| {
                graph.verify(
                    &candidate.tree,
                    &candidate.xml,
                    candidate.header.clone(),
                    context,
                    &compiler,
                )
            })
            .transpose()?;
        if candidate.kind == REPORT_KIND {
            ensure!(
                ibcmd_metadata_model::metadata_model::matches_report_writer_layout(
                    &candidate.tree,
                    &candidate.path,
                    &candidate.xml,
                    &compiler,
                )?,
                "registry-only {} has an unrepresented stored descriptor field or layout",
                candidate.kind
            );
        } else if external_graph.is_none() {
            let encoded =
                compile_descriptor(&candidate.kind, &candidate.path, &candidate.xml, &compiler)
                    .with_context(|| {
                        format!(
                            "registry-only {} descriptor cannot be reconstructed",
                            candidate.kind
                        )
                    })?;
            let rebuilt = parse_row_strict(&encoded)?;
            let matches = if candidate.kind == information_registers::KIND {
                ibcmd_metadata_model::metadata_model::registers::matches_native_information_register_projection(&candidate.tree, &rebuilt, context)?
            } else if candidate.kind == ibcmd_restructure::schema::business_task_layout::TASK {
                ibcmd_metadata_model::metadata_model::objects::matches_native_task_projection(
                    &candidate.tree,
                    &rebuilt,
                )?
            } else {
                rebuilt == candidate.tree
            };
            ensure!(
                matches,
                "registry-only {} has an unrepresented stored descriptor field or layout",
                candidate.kind
            );
        }
        if candidate.kind == super::subscriptions::KIND {
            super::subscriptions::validate(&candidate.xml, &compiler, staged)?;
        }
        let constant = if candidate.kind == CONSTANT_KIND {
            Some(constants::decode(
                &candidate.xml,
                &candidate.header,
                object_names(CONSTANT_KIND, &candidate.tree)?,
                &compiler,
            )?)
        } else {
            None
        };
        let functional_option = if candidate.kind == FUNCTIONAL_OPTION_KIND {
            Some(functional_options::decode(
                &candidate.xml,
                &candidate.header,
                &compiler,
            )?)
        } else {
            None
        };
        let mut information_register = None;
        let mut accumulation_register = None;
        let mut account_chart = None;
        let mut calculation_register = None;
        let mut accounting_register = None;
        let mut filter = None;
        let mut sequence = None;
        let mut journal = None;
        let mut characteristic_chart = None;
        let mut calculation_chart = None;
        let mut business_task = None;
        if let Some(names) = candidate.typed_names {
            if candidate.kind == information_registers::KIND {
                information_register = Some(information_registers::decode(
                    &candidate.xml,
                    &candidate.path,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else if super::business_task::admitted(&candidate.kind) {
                business_task = Some(super::business_task::decode(
                    &candidate.kind,
                    &candidate.tree,
                    &candidate.xml,
                    candidate.header.clone(),
                    names,
                    &compiler,
                    staged,
                )?);
            } else if candidate.kind == accumulation_registers::KIND {
                accumulation_register = Some(accumulation_registers::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else if candidate.kind == super::document_journals::KIND {
                ensure!(
                    owned_forms.matches_collection(&candidate.header.uuid, &candidate.tree)?,
                    "DocumentJournal form ownership differs"
                );
                journal = Some(super::document_journals::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else if candidate.kind == super::sequences::KIND {
                sequence = Some(super::sequences::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else if candidate.kind == ibcmd_restructure::service_cache::filter_service_cache::KIND
            {
                filter = Some(super::filter_criteria::decode(
                    &candidate.xml,
                    &candidate.header,
                    names,
                    &compiler,
                )?);
            } else if candidate.kind == super::accounting_registers::KIND {
                accounting_register = Some(super::accounting_registers::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else if candidate.kind == super::calculation_registers::KIND {
                calculation_register = Some(super::calculation_registers::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else if candidate.kind == super::account_charts::KIND {
                account_chart = Some(super::account_charts::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    &candidate.tree,
                    names,
                    &compiler,
                    staged,
                )?);
            } else if candidate.kind == super::characteristic_charts::KIND {
                characteristic_chart = Some(super::characteristic_charts::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    &candidate.tree,
                    names,
                    staged,
                )?);
            } else if candidate.kind == super::calculation_charts::KIND {
                calculation_chart = Some(super::calculation_charts::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    &candidate.tree,
                    names,
                )?);
            } else {
                anyhow::bail!("unclassified typed descriptor");
            }
        }
        let command_group = (candidate.kind == COMMAND_GROUP_KIND)
            .then(|| command_groups::decode(&candidate.xml, &candidate.path, &compiler))
            .transpose()?;
        let common_command = (candidate.kind == COMMON_COMMAND_KIND)
            .then(|| common_commands::decode(&candidate.xml, &candidate.path, &compiler))
            .transpose()?;
        let common_form = (candidate.kind == COMMON_FORM_KIND)
            .then(|| super::forms::decode(&candidate.xml))
            .transpose()?;
        let subsystem = (candidate.kind == SUBSYSTEM_KIND)
            .then(|| subsystems::decode(&candidate.xml, &candidate.path, &compiler))
            .transpose()?;
        let scheduled_job = (candidate.kind == super::scheduled_jobs::KIND)
            .then(|| {
                super::scheduled_jobs::decode(
                    &candidate.tree,
                    &candidate.xml,
                    &candidate.header,
                    &compiler,
                )
            })
            .transpose()?;
        let plain_owner = super::nonpersistent::admitted(&candidate.kind)
            .then(|| {
                super::nonpersistent::decode(
                    &candidate.kind,
                    &candidate.tree,
                    object_names(&candidate.kind, &candidate.tree)?,
                    owned_forms,
                )
            })
            .transpose()?;
        let header = candidate.header;
        ensure!(
            headers
                .insert(
                    header.uuid.clone(),
                    VerifiedDescriptor {
                        header,
                        generated: candidate.generated,
                        external: candidate.external,
                        external_graph,
                        constant,
                        functional_option,
                        information_register,
                        accumulation_register,
                        account_chart,
                        calculation_register,
                        accounting_register,
                        filter,
                        sequence,
                        journal,
                        characteristic_chart,
                        calculation_chart,
                        business_task,
                        command_group,
                        common_command,
                        common_form,
                        subsystem,
                        plain_owner,
                        scheduled_job,
                        role: candidate.kind == RoleLayout::KIND,
                        style: candidate.kind == StyleLayout::KIND,
                    }
                )
                .is_none(),
            "duplicate registry-only owner"
        );
    }
    for name in staged.keys() {
        if let Some((owner, suffix)) = name.rsplit_once('.')
            && let Some(descriptor) = headers.get(owner)
        {
            if descriptor.role {
                ensure!(
                    suffix == RoleLayout::BODY_SUFFIX
                        && SourceAssetRegistry
                            .route_by_suffix(RoleLayout::KIND, suffix)
                            .is_some_and(|route| route.role() == SourceAssetRole::Rights),
                    "Role owner has an unmeasured auxiliary asset"
                );
                let plain = inflate_complete_row(staged[name])?;
                let inventory = role_inventory
                    .as_ref()
                    .context("missing closed Role inventory")?;
                rights::validate_plaintext(&plain, inventory)
                    .with_context(|| format!("invalid initial Role rights body {name}"))?;
                continue;
            }
            if descriptor.style {
                ensure!(
                    suffix == StyleLayout::SUFFIX,
                    "Style owner has an unmeasured auxiliary asset"
                );
                let plain = inflate_complete_row(staged[name])?;
                // Style revision and trailer belong to the storage writer.
                style::validate_plaintext(&plain, compiler.is_xml_2_21(), &|id| {
                    style_items.get(id).copied()
                })
                .with_context(|| format!("invalid initial Style body {name}"))?;
                continue;
            }
            let admitted_asset = (descriptor
                .account_chart
                .as_ref()
                .is_some_and(|chart| chart.has_predefined())
                && SourceAssetRegistry
                    .route_by_suffix(super::account_charts::KIND, suffix)
                    .is_some_and(|route| route.role() == SourceAssetRole::Predefined))
                || (descriptor
                    .characteristic_chart
                    .as_ref()
                    .is_some_and(|chart| chart.has_predefined())
                    && SourceAssetRegistry
                        .route_by_suffix(super::characteristic_charts::KIND, suffix)
                        .is_some_and(|route| route.role() == SourceAssetRole::Predefined))
                || (descriptor.common_command.is_some()
                    && SourceAssetRegistry
                        .route_by_suffix(COMMON_COMMAND_KIND, suffix)
                        .is_some_and(|route| route.role() == SourceAssetRole::CommandModule))
                || (descriptor.common_form.is_some()
                    && SourceAssetRegistry
                        .route_by_suffix(COMMON_FORM_KIND, suffix)
                        .is_some_and(|route| route.role() == SourceAssetRole::FormModule))
                || (descriptor
                    .business_task
                    .as_ref()
                    .is_some_and(|owner| owner.has_flowchart())
                    && suffix == ibcmd_restructure::schema::business_task_layout::FLOWCHART_SUFFIX)
                || (descriptor.subsystem.is_some()
                    && SourceAssetRegistry
                        .route_by_suffix(SUBSYSTEM_KIND, suffix)
                        .is_some_and(|route| route.role() == SourceAssetRole::CommandInterface));
            ensure!(
                admitted_asset,
                "registry-only owner has an unmeasured auxiliary asset"
            );
        }
    }
    // The same verified writer bounds the retained graphical templates.
    // Never infer an 8.5 layout from a graphical body on its own.
    Ok(VerifiedGraph {
        headers,
        graphical_layout: if writer != context.version {
            GraphicalLayout::Through85
        } else {
            GraphicalLayout::for_target(context)
        },
    })
}

/// Stored common and owned form names have a source-path domain, including punctuation
/// written by both platform families. Common attribute fields have their own
/// NCName check in the XDTO writer. All share the same synonym language rules.
pub(super) fn validate_identity(
    kind: Option<&str>,
    name: &str,
    synonyms: &[(String, String)],
) -> Result<()> {
    match kind {
        Some(COMMON_FORM_KIND | FORM_KIND) => {
            ensure!(
                ibcmd_1c_text::is_source_path_segment(name),
                "form name is not a portable source path segment"
            );
            validate_registry_synonyms(synonyms)
        }
        Some(ibcmd_restructure::schema::common_attribute_layout::KIND) => {
            validate_registry_synonyms(synonyms)
        }
        _ => validate_registry_identity(name, synonyms),
    }
}

#[cfg(test)]
mod writer_tests {
    use super::{COMMON_FORM_KIND, ConfigurationShape, LANGUAGE_KIND, descriptor_writer};
    use crate::restructure::bootstrap::BootstrapProfile::{Platform83, Platform85};

    #[test]
    fn combined_8327_graph_uses_v76_storage_for_reconstruction_only() {
        use ibcmd_restructure::schema::business_task_layout::{BUSINESS_PROCESS, TASK};
        use ibcmd_restructure::service_cache::{
            CATALOG_KIND, DATA_PROCESSOR_KIND, DOCUMENT_KIND, REPORT_KIND,
        };
        let (target, newest) = Platform83.version_and_newest();
        let context = Platform83.context(newest).unwrap();
        let (writer, _) = Platform85.version_and_newest();
        let mixed = [
            COMMON_FORM_KIND,
            CATALOG_KIND,
            DOCUMENT_KIND,
            REPORT_KIND,
            DATA_PROCESSOR_KIND,
            BUSINESS_PROCESS,
            TASK,
            super::super::document_journals::KIND,
        ];
        let mut children = mixed
            .into_iter()
            .map(|kind| (kind.to_owned(), vec![kind.to_owned()]))
            .collect::<Vec<_>>();
        children.push((LANGUAGE_KIND.into(), vec!["a".into(), "b".into()]));
        let v76 = ConfigurationShape::V76;
        assert_eq!(descriptor_writer(&context, v76, &children), writer);
        assert_eq!(context.version, target);
        assert_eq!(
            descriptor_writer(&context, ConfigurationShape::V68, &children),
            target
        );
        assert_eq!(
            descriptor_writer(&Platform83.context(80326).unwrap(), v76, &children),
            target
        );
        // The writer belongs to the root layout, not the form-owner inventory.
        for kind in mixed {
            let mut subset = children.clone();
            subset.retain(|(class, _)| class == kind || class == LANGUAGE_KIND);
            assert_eq!(descriptor_writer(&context, v76, &subset), writer);
            subset.last_mut().unwrap().1.pop();
            assert_eq!(descriptor_writer(&context, v76, &subset), writer);
        }
        children.push(("Unknown".into(), vec!["extra".into()]));
        assert_eq!(descriptor_writer(&context, v76, &children), target);
        children.pop();
        children.push(children[0].clone());
        assert_eq!(descriptor_writer(&context, v76, &children), target);
    }

    #[test]
    fn newer_writer_requires_an_unambiguous_supported_graph() {
        let (_, newest) = Platform83.version_and_newest();
        let context = Platform83.context(newest).unwrap();
        let old = Platform83.context(80326).unwrap();
        let (new_writer, _) = Platform85.version_and_newest();
        let language = (LANGUAGE_KIND.to_owned(), vec!["lang".to_owned()]);
        let forms = (
            COMMON_FORM_KIND.to_owned(),
            vec!["first".to_owned(), "second".to_owned()],
        );
        let cohort = vec![language.clone(), forms.clone()];
        let shape = ConfigurationShape::V76;
        assert_eq!(descriptor_writer(&context, shape, &cohort), new_writer);
        assert_eq!(descriptor_writer(&old, shape, &cohort), old.version);
        assert_eq!(
            descriptor_writer(&context, ConfigurationShape::V68, &cohort),
            context.version
        );
        for graph in [
            vec![forms.clone()],
            vec![language.clone()],
            vec![language.clone(), forms.clone(), language.clone()],
            vec![
                language.clone(),
                forms.clone(),
                ("Unknown".into(), vec!["other".into()]),
            ],
            vec![(LANGUAGE_KIND.into(), vec![]), forms],
        ] {
            assert_eq!(descriptor_writer(&context, shape, &graph), context.version);
        }
    }
}
