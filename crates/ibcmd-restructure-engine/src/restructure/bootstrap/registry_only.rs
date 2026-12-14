//! Closed, fully reconstructed initial descriptors. Static owners contribute
//! only a registry row; generated and singleton owners return typed facts.
use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::{
    self as rights, Layout as RoleLayout,
};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::{Brace, parse_row_strict},
    common::{Header, style_item_uses_modern_palette, validate_registry_identity},
    compile_descriptor,
    export::{
        ExportContext, ObjectNames, decode_object, names::owned_objects_strict, object_names,
        owned_object_names, write_document,
    },
    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{
        CONSTANT_KIND, DEFINED_TYPE_KIND, DOCUMENT_KIND, FUNCTIONAL_OPTION_KIND,
        StaticRegistryKind,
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
        || matches!(
            kind,
            DEFINED_TYPE_KIND
                | CONSTANT_KIND
                | FUNCTIONAL_OPTION_KIND
                | COMMAND_GROUP_KIND
                | COMMON_COMMAND_KIND
                | SUBSYSTEM_KIND
        )
        || kind == information_registers::KIND
        || kind == super::scheduled_jobs::KIND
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
    register_names: Option<ObjectNames>,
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
    pub command_group: Option<ibcmd_metadata_model::metadata_model::common::CommandGroup>,
    pub common_command: Option<ibcmd_metadata_model::metadata_model::common::CommonCommand>,
    pub subsystem: Option<ibcmd_metadata_model::metadata_model::common::Subsystem>,
    pub scheduled_job: Option<super::scheduled_jobs::Job>,
    role: bool,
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
            register_names: None,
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

/// Require complete stored AST identity after a typed roundtrip in the
/// actual staged root's layout and closed graph. The tolerant export of a
/// descriptor alone cannot justify publication.
pub(super) fn verify(
    root: &Brace,
    children: &[(String, Vec<String>)],
    staged: &BTreeMap<String, &Vec<u8>>,
    external_graphs: &BTreeMap<String, StagedGraph>,
    context: &ExportContext,
) -> Result<HashMap<String, VerifiedDescriptor>> {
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
    if candidate_count == 0 {
        return Ok(HashMap::new());
    }
    let anchor = PathBuf::from("ibcmd-closed-static-registry-descriptors");
    let shape = ibcmd_metadata_model::metadata_model::root::export::stored_shape(root)?;
    let xml = write_document(
        &decode_object("Configuration", root, context)?,
        &context.version,
    );
    let mut files = Vec::new();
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
                header.uuid == *object,
                "descriptor identity differs from staged owner"
            );
            // Common attributes' native registry names are not BSL identifiers.
            // An applying field is checked against the XML NCName domain by the
            // XDTO writer. Preserve the independent synonym-language checks.
            let registry_name = if kind == ibcmd_restructure::schema::common_attribute_layout::KIND
            {
                kind
            } else {
                &header.name
            };
            validate_registry_identity(registry_name, &header.synonym)?;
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
                for property in [
                    "UsersSeparation",
                    "AuthenticationSeparation",
                    "ConfigurationExtensionsSeparation",
                ] {
                    ensure!(
                        properties.child_text(property) == Some("DontUse"),
                        "initial common attribute separation setting is not implemented"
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
            let mut register_names = None;
            let mut external = None;
            let external_graph = external_graphs.get(object);
            let generated = if kind == DEFINED_TYPE_KIND {
                Some(Generated::decode(identities)?)
            } else if kind == ibcmd_restructure::schema::external_data_source_layout::KIND {
                if let Some(graph) = external_graph {
                    files.extend(graph.source_files(&anchor, context)?);
                    // The closed semantic graph below separately verifies
                    // every inline function and named child of this owner.
                    identities.children.clear();
                }
                external = Some(external_sources::Owner::decode(identities)?);
                None
            } else if kind == CONSTANT_KIND {
                ensure!(
                    identities.children.is_empty() && identities.type_definition.is_none(),
                    "constant has unrepresented child or type definition"
                );
                None
            } else if kind == information_registers::KIND || kind == accumulation_registers::KIND {
                register_names = Some(identities);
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
            } else if register_names.is_none() && external_graph.is_none() {
                ensure!(
                    element
                        .child("ChildObjects")
                        .is_none_or(|node| node.children.is_empty()),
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
                register_names,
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
    let compiler = DescriptorContext::with_closed_files(&anchor, &context.version, &files, shape)?;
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
        if external_graph.is_none() {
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
        if let Some(names) = candidate.register_names {
            if candidate.kind == information_registers::KIND {
                information_register = Some(information_registers::decode(
                    &candidate.xml,
                    &candidate.path,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else if candidate.kind == accumulation_registers::KIND {
                accumulation_register = Some(accumulation_registers::decode(
                    &candidate.xml,
                    candidate.header.clone(),
                    names,
                    &compiler,
                )?);
            } else {
                anyhow::bail!("unclassified register descriptor");
            }
        }
        let command_group = (candidate.kind == COMMAND_GROUP_KIND)
            .then(|| command_groups::decode(&candidate.xml, &candidate.path, &compiler))
            .transpose()?;
        let common_command = (candidate.kind == COMMON_COMMAND_KIND)
            .then(|| common_commands::decode(&candidate.xml, &candidate.path, &compiler))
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
                        command_group,
                        common_command,
                        subsystem,
                        scheduled_job,
                        role: candidate.kind == RoleLayout::KIND,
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
            let admitted_asset = (descriptor.common_command.is_some()
                && SourceAssetRegistry
                    .route_by_suffix(COMMON_COMMAND_KIND, suffix)
                    .is_some_and(|route| route.role() == SourceAssetRole::CommandModule))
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
    Ok(headers)
}
