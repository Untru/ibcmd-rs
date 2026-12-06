//! Closed descriptor-only root verification. Some families only contribute
//! a registry record; others provide individually verified typed caches.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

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
    brace::{Brace, parse_row_strict},
    common::{Header, validate_registry_identity},
    compile_descriptor,
    export::{ExportContext, ObjectNames, decode_object, object_names, write_document},
    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
    xml::MetadataXml,
};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use ibcmd_restructure::service_cache::{
    COMMON_FORM_KIND, SUBSYSTEM_KIND, WebSocketClientLayout,
    command_service_cache::{COMMAND_GROUP_KIND, COMMON_COMMAND_KIND},
    filter_service_cache,
};

use super::generated_types;

pub(super) fn admitted(kind: &str) -> bool {
    matches!(
        kind,
        "DocumentNumerator"
            | "EventSubscription"
            | "FunctionalOptionsParameter"
            | "HTTPService"
            | "Interface"
            | "SessionParameter"
            | "StyleItem"
            | "WebService"
            | WebSocketClientLayout::KIND
            | "XDTOPackage"
            | "PaletteColor"
    )
}

struct Candidate {
    kind: String,
    header: Header,
    tree: Brace,
    path: PathBuf,
    xml: Arc<Vec<u8>>,
    generated: Option<generated_types::Generated>,
    filter_names: Option<ObjectNames>,
}

pub(super) struct VerifiedDescriptor {
    pub header: Header,
    pub generated: Option<generated_types::Generated>,
    pub external_source: Option<super::nested_external_sources::Descriptor>,
    pub command_group: Option<ibcmd_metadata_model::metadata_model::common::CommandGroup>,
    pub common_command: Option<ibcmd_metadata_model::metadata_model::common::CommonCommand>,
    pub filter: Option<super::filter_criteria::Filter>,
    pub subsystem: Option<ibcmd_metadata_model::metadata_model::common::Subsystem>,
    pub scheduled_job: Option<super::scheduled_jobs::Job>,
    pub constant: Option<super::constants::Constant>,
    pub functional_option: Option<super::functional_options::FunctionalOption>,
    pub common_form: Option<ibcmd_metadata_model::metadata_model::common::CommonFormServiceFacts>,
    pub sequence: Option<super::sequences::Sequence>,
    pub journal: Option<super::document_journals::Journal>,
    pub nonpersistent: Option<super::nonpersistent::Nonpersistent>,
    pub information_register: Option<super::information_registers::InformationRegister>,
    pub accumulation_register: Option<super::accumulation_registers::AccumulationRegister>,
    pub calculation_chart: Option<super::calculation_families::Chart>,
    pub calculation_register: Option<super::calculation_families::Register>,
    pub characteristic_chart: Option<super::characteristic_charts::Chart>,
    pub account_chart: Option<super::account_charts::AccountChart>,
    pub business_task: Option<super::business_task::Owner>,
    pub accounting_register: Option<super::accounting_registers::AccountingRegister>,
    style: bool,
    role: bool,
}

pub(super) fn verified_kind(kind: &str) -> bool {
    admitted(kind)
        || super::nested_external_sources::is_child(kind)
        || kind == crate::restructure::common::COMMON_ATTRIBUTE_KIND
        || kind == StyleLayout::KIND
        || kind == RoleLayout::KIND
        || generated_types::Family::of_kind(kind).is_some()
        || kind == COMMAND_GROUP_KIND
        || kind == COMMON_COMMAND_KIND
        || kind == filter_service_cache::KIND
        || kind == SUBSYSTEM_KIND
        || kind == super::scheduled_jobs::KIND
        || kind == super::constants::KIND
        || kind == super::functional_options::KIND
        || kind == ibcmd_restructure::schema::bot_queue::KIND
        || kind == COMMON_FORM_KIND
        || kind == super::sequences::KIND
        || kind == super::document_journals::KIND
        || super::nonpersistent::admitted(kind)
        || kind == super::information_registers::KIND
        || kind == super::accumulation_registers::KIND
        || super::calculation_families::admitted(kind)
        || kind == super::characteristic_charts::KIND
        || kind == super::account_charts::KIND
        || super::business_task::admitted(kind)
        || kind == super::accounting_registers::KIND
}

fn bound_register_forms(
    kind: &str,
    owner: &str,
    tree: &Brace,
    owned: &[super::owned_descriptors::OwnedDescriptor],
) -> Result<ibcmd_restructure::descriptor::OwnedForms> {
    let forms =
        ibcmd_metadata_model::metadata_model::registers::owned_forms::members(kind, tree)?.forms;
    let declared = owned
        .iter()
        .filter(|child| {
            child.owner == owner && child.kind == ibcmd_restructure::service_cache::FORM_KIND
        })
        .collect::<Vec<_>>();
    ensure!(
        declared.iter().all(|child| child.class == forms.class)
            && declared
                .iter()
                .map(|child| child.id.as_str())
                .eq(forms.identities.iter().map(String::as_str)),
        "register Form graph differs from exact declared class"
    );
    Ok(forms)
}

/// Prove the complete AST through the existing metadata compiler and its
/// actual reference graph, not just the fields a tolerant exporter displays.
/// This revision is intentionally limited to the measured descriptor-only
/// owners: a body, child collection or generated-type consequence needs its
/// own complete service evidence.
pub(super) fn verify(
    root: &Brace,
    children: &[(String, Vec<String>)],
    staged: &BTreeMap<String, &Vec<u8>>,
    context: &ExportContext,
    subsystems: &[super::subsystems::Node],
    owned: &[super::owned_descriptors::OwnedDescriptor],
) -> Result<(
    HashMap<String, VerifiedDescriptor>,
    super::command_groups::PhysicalCommands,
    super::resources::PhysicalTemplates,
)> {
    let mut total = subsystems
        .len()
        .checked_add(
            owned
                .iter()
                .filter(|node| node.kind != SUBSYSTEM_KIND)
                .count(),
        )
        .context("owned descriptor inventory count overflow")?;
    let mut candidate_count = subsystems.len();
    for (kind, objects) in children {
        if kind == SUBSYSTEM_KIND {
            continue;
        }
        total = total
            .checked_add(objects.len())
            .context("registry descriptor count is not representable")?;
        if verified_kind(kind) {
            candidate_count = candidate_count
                .checked_add(objects.len())
                .context("registry-only descriptor count is not representable")?;
        }
    }
    if candidate_count == 0 {
        // An otherwise physical-only graph may still need the same closed
        // descriptor compiler to prove its complete inline command records.
        let mut needs_commands = false;
        for (kind, objects) in children {
            if !super::command_groups::physical_owner(kind) {
                continue;
            }
            for object in objects {
                let blob = staged
                    .get(object)
                    .context("physical owner descriptor missing")?;
                let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
                needs_commands |=
                    !ibcmd_restructure::descriptor::owned_command_members(kind, &tree)?
                        .1
                        .is_empty();
            }
        }
        if !needs_commands
            && !owned
                .iter()
                .any(|child| child.kind == ibcmd_restructure::service_cache::TEMPLATE_KIND)
        {
            return Ok((
                HashMap::new(),
                super::command_groups::PhysicalCommands::default(),
                super::resources::PhysicalTemplates::default(),
            ));
        }
    }
    // The context has no backing directory: all reference resolution is
    // confined to the exact staged descriptor inventory.
    let anchor = PathBuf::from("ibcmd-closed-registry-descriptors");
    let xml = write_document(
        &decode_object("Configuration", root, context)?,
        &context.version,
    );
    let mut files = Vec::new();
    files.try_reserve_exact(
        total
            .checked_add(1)
            .context("descriptor inventory count is not representable")?,
    )?;
    files.push((anchor.join("Configuration.xml"), Arc::new(xml.into_bytes())));
    let mut candidates = Vec::new();
    let mut physical_command_candidates = Vec::new();
    let mut physical_template_candidates = Vec::new();
    candidates.try_reserve_exact(candidate_count)?;
    let mut names = HashSet::new();
    names.try_reserve(total)?;
    let mut style_items = HashMap::new();
    // A subsystem's path and identity come from its checked parent chain;
    // every other root object has a top-level path.
    let root_descriptors = children
        .iter()
        .filter(|(kind, _)| kind != SUBSYSTEM_KIND)
        .flat_map(|(kind, objects)| objects.iter().map(|object| (kind.as_str(), object, None)));
    let subsystem_descriptors = subsystems
        .iter()
        .map(|node| (SUBSYSTEM_KIND, &node.id, Some(&node.path)));
    let other_owned = owned
        .iter()
        .filter(|node| node.kind != SUBSYSTEM_KIND)
        .map(|node| (node.kind, &node.id, Some(&node.path)));
    for (kind, object, relative) in root_descriptors
        .chain(subsystem_descriptors)
        .chain(other_owned)
    {
        let folder = ROOT_COLLECTIONS
            .iter()
            .chain(NESTED_COLLECTIONS)
            .find_map(|(folder, name)| (*name == kind).then_some(*folder))
            .with_context(|| format!("no descriptor source collection for {kind}"))?;
        let blob = staged
            .get(object)
            .with_context(|| format!("missing descriptor {object}"))?;
        let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
        let model = decode_object(kind, &tree, context)
            .with_context(|| format!("invalid {kind} descriptor {object}"))?;
        let xml = Arc::new(write_document(&model, &context.version).into_bytes());
        let document = MetadataXml::parse(&xml)?;
        let element = document.object()?;
        let header = super::restore_projected_header(Header::from_properties(
            element.attr("uuid").context("descriptor has no UUID")?,
            element
                .child("Properties")
                .context("descriptor has no properties")?,
        ));
        ensure!(
            header.uuid == *object,
            "descriptor identity differs from staged owner"
        );
        if kind == StyleLayout::ITEM_KIND {
            let kind = match element
                .child("Properties")
                .and_then(|node| node.child_text("Type"))
            {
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
        validate_registry_identity(&header.name, &header.synonym).with_context(|| {
            format!("invalid {kind} registry identity {object}: {}", header.name)
        })?;
        ensure!(
            relative.is_some() || names.insert((kind, header.name.to_lowercase())),
            "descriptor name has another owner in its metadata family"
        );
        let path = relative.map_or_else(
            || anchor.join(folder).join(format!("{}.xml", header.name)),
            |relative| anchor.join(relative),
        );
        files.push((path.clone(), xml.clone()));
        if super::command_groups::physical_owner(kind)
            && !ibcmd_restructure::descriptor::owned_command_members(kind, &tree)?
                .1
                .is_empty()
        {
            physical_command_candidates.push((
                kind.to_owned(),
                header.uuid.clone(),
                tree.clone(),
                path.clone(),
                xml.clone(),
            ));
        }
        if super::resources::physical_template_owner(kind)
            && !super::resources::owned_template_ids(kind, &tree)?.is_empty()
        {
            physical_template_candidates.push((
                kind.to_owned(),
                header.uuid.clone(),
                tree.clone(),
                path.clone(),
                xml.clone(),
            ));
        }
        if verified_kind(kind) {
            if kind == crate::restructure::common::COMMON_ATTRIBUTE_KIND {
                // A data separator needs more than the ordinary shared field.
                let properties = element
                    .child("Properties")
                    .context("common attribute properties")?;
                ensure!(
                    properties.child_text("DataSeparation") == Some("DontUse"),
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
            if kind == "PaletteColor" {
                ensure!(
                    context.compat.since_8_5_1(),
                    "PaletteColor requires its measured 8.5 descriptor profile"
                );
            }
            let identities = if super::nested_external_sources::is_child(kind) {
                let full = context
                    .names
                    .name(object)
                    .context("EDS child scoped name")?;
                let (prefix, _) = full.rsplit_once('.').context("EDS child name")?;
                let (parent, _) = prefix.rsplit_once('.').context("EDS child parent")?;
                ibcmd_metadata_model::metadata_model::export::owned_object_names(
                    kind, &tree, parent,
                )?
            } else {
                object_names(kind, &tree)?
            };
            ensure!(
                identities.uuid == *object,
                "verified descriptor identity differs from owner"
            );
            let (generated, filter_names) =
                if let Some(family) = generated_types::Family::of_kind(kind) {
                    (Some(generated_types::decode(family, identities)?), None)
                } else if kind == filter_service_cache::KIND {
                    (None, Some(identities))
                } else if super::nested_external_sources::is_child(kind)
                    || kind == super::constants::KIND
                    || kind == super::sequences::KIND
                    || kind == super::document_journals::KIND
                    || super::nonpersistent::admitted(kind)
                    || kind == super::information_registers::KIND
                    || kind == super::accumulation_registers::KIND
                    || super::calculation_families::admitted(kind)
                    || kind == super::characteristic_charts::KIND
                    || kind == super::account_charts::KIND
                    || super::business_task::admitted(kind)
                    || kind == super::accounting_registers::KIND
                {
                    (None, None)
                } else {
                    ensure!(
                        identities.children.is_empty()
                            && identities.types.is_empty()
                            && identities.type_definition.is_none(),
                        "registry-only descriptor has unrepresented children or generated types"
                    );
                    (None, None)
                };
            ensure!(
                super::nested_external_sources::is_family(kind)
                    || kind == SUBSYSTEM_KIND
                    || kind == super::sequences::KIND
                    || kind == super::document_journals::KIND
                    || super::nonpersistent::admitted(kind)
                    || kind == super::information_registers::KIND
                    || kind == super::accumulation_registers::KIND
                    || super::business_task::admitted(kind)
                    || kind == super::accounting_registers::KIND
                    || (kind == super::calculation_families::REGISTER
                        && element
                            .child("ChildObjects")
                            .is_some_and(|children| children
                                .children
                                .iter()
                                .all(|child| child.name
                                    == ibcmd_restructure::service_cache::FORM_KIND)))
                    || (ibcmd_metadata_model::metadata_model::simple::specialized_form_owner(kind)
                        && element
                            .child("ChildObjects")
                            .is_some_and(|children| children
                                .children
                                .iter()
                                .all(|child| child.name
                                    == ibcmd_restructure::service_cache::FORM_KIND)))
                    || (super::resources::physical_template_owner(kind)
                        && (super::resources::only_template_children(element)
                            || (super::owned_form_owner_supported(kind)
                                && super::resources::only_template_or_form_children(element))))
                    || element
                        .child("ChildObjects")
                        .is_none_or(|node| node.children.is_empty()),
                "registry-only descriptor has unrepresented child objects"
            );
            candidates.push(Candidate {
                kind: kind.to_owned(),
                header,
                tree,
                path,
                xml,
                generated,
                filter_names,
            });
        }
    }
    let shape = ibcmd_metadata_model::metadata_model::root::export::stored_shape(root)?;
    let compiler = DescriptorContext::with_closed_files(&anchor, &context.version, &files, shape)?;
    let mut physical_commands = super::command_groups::PhysicalCommands::default();
    for (kind, owner, tree, path, xml) in physical_command_candidates {
        physical_commands.bind(&kind, &owner, &tree, &xml, &path, &compiler)?;
    }
    let mut physical_templates = super::resources::PhysicalTemplates::default();
    for (kind, owner, tree, path, xml) in physical_template_candidates {
        let rebuilt = parse_row_strict(&compile_descriptor(&kind, &path, &xml, &compiler)?)?;
        ensure!(
            super::resources::owned_template_ids(&kind, &tree)?
                == super::resources::owned_template_ids(&kind, &rebuilt)?,
            "physical owner Template collection has an unrepresented member"
        );
        let templates = super::resources::decode_owned_templates(
            &kind, &owner, &tree, &compiler, staged, context, owned,
        )?;
        physical_templates.bind(&owner, templates)?;
    }
    let role_inventory = candidates
        .iter()
        .any(|candidate| candidate.kind == RoleLayout::KIND)
        .then(|| super::roles::inventory(&compiler, &files))
        .transpose()?;
    let mut headers = HashMap::new();
    headers.try_reserve(candidate_count)?;
    for candidate in candidates {
        let header = candidate.header;
        let rebuilt = if candidate.kind
            == ibcmd_restructure::schema::external_data_source_child_layout::DIMENSION_TABLE_KIND
        {
            ibcmd_metadata_model::metadata_model::external_data_source_children::verify_dimension_table_native_projection(&candidate.path,&candidate.xml,&compiler,&candidate.tree)?;
            candidate.tree.clone()
        } else {
            let encoded =
                compile_descriptor(&candidate.kind, &candidate.path, &candidate.xml, &compiler)
                    .with_context(|| {
                        format!(
                            "registry-only {} descriptor cannot be reconstructed",
                            candidate.kind
                        )
                    })?;
            parse_row_strict(&encoded)?
        };
        let matches = if candidate.kind == super::information_registers::KIND {
            ibcmd_metadata_model::metadata_model::registers::matches_native_information_register_projection(
                &candidate.tree, &rebuilt, context,
            )?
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
        let identity = header.uuid.clone();
        let external_source = super::nested_external_sources::is_family(&candidate.kind)
            .then(|| {
                super::nested_external_sources::Descriptor::decode(
                    &candidate.kind,
                    &candidate.xml,
                    header.clone(),
                    &compiler,
                )
            })
            .transpose()?;
        let command_group = if candidate.kind == COMMAND_GROUP_KIND {
            Some(super::command_groups::decode(
                &candidate.xml,
                &candidate.path,
                &compiler,
            )?)
        } else {
            None
        };
        let common_command = if candidate.kind == COMMON_COMMAND_KIND {
            Some(super::common_commands::decode(
                &candidate.xml,
                &candidate.path,
                &compiler,
            )?)
        } else {
            None
        };
        let filter = candidate
            .filter_names
            .map(|names| super::filter_criteria::decode(&candidate.xml, &header, names, &compiler))
            .transpose()?;
        let subsystem = (candidate.kind == SUBSYSTEM_KIND)
            .then(|| super::subsystems::decode(&candidate.xml, &candidate.path, &compiler))
            .transpose()?;
        let scheduled_job = (candidate.kind == super::scheduled_jobs::KIND)
            .then(|| {
                let name = format!(
                    "{}{}",
                    identity,
                    ibcmd_restructure::scheduled_jobs::JobLayout::SCHEDULE_STORAGE_SUFFIX
                );
                super::scheduled_jobs::decode(
                    &candidate.tree,
                    &candidate.xml,
                    &header,
                    &compiler,
                    staged.get(&name).map(|bytes| bytes.as_slice()),
                )
            })
            .transpose()?;
        let constant = (candidate.kind == super::constants::KIND)
            .then(|| {
                super::constants::decode(
                    &candidate.xml,
                    &header,
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                )
            })
            .transpose()?;
        let functional_option = (candidate.kind == super::functional_options::KIND)
            .then(|| super::functional_options::decode(&candidate.xml, &header, &compiler))
            .transpose()?;
        let common_form = (candidate.kind == COMMON_FORM_KIND)
            .then(|| super::forms::decode(&candidate.xml))
            .transpose()?;
        let sequence = (candidate.kind == super::sequences::KIND)
            .then(|| {
                super::sequences::decode(
                    &candidate.xml,
                    header.clone(),
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                )
            })
            .transpose()?;
        let journal = (candidate.kind == super::document_journals::KIND)
            .then(|| {
                super::document_journals::decode(
                    &candidate.xml,
                    header.clone(),
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                )
            })
            .transpose()?;
        let nonpersistent = super::nonpersistent::admitted(&candidate.kind)
            .then(|| {
                super::nonpersistent::decode(
                    &candidate.kind,
                    &candidate.tree,
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                    staged,
                    context,
                    owned,
                )
            })
            .transpose()?;
        let information_register = (candidate.kind == super::information_registers::KIND)
            .then(|| {
                let forms =
                    bound_register_forms(&candidate.kind, &header.uuid, &candidate.tree, owned)?;
                super::information_registers::decode(
                    &candidate.xml,
                    header.clone(),
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                    &candidate.path,
                    &forms.identities,
                )
            })
            .transpose()?;
        let accumulation_register = (candidate.kind == super::accumulation_registers::KIND)
            .then(|| {
                let forms =
                    bound_register_forms(&candidate.kind, &header.uuid, &candidate.tree, owned)?;
                super::accumulation_registers::decode(
                    &candidate.xml,
                    header.clone(),
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                    &forms.identities,
                )
            })
            .transpose()?;
        let characteristic_chart = (candidate.kind == super::characteristic_charts::KIND)
            .then(|| {
                super::characteristic_charts::decode(
                    &candidate.xml,
                    header.clone(),
                    &candidate.tree,
                    object_names(&candidate.kind, &candidate.tree)?,
                )
            })
            .transpose()?;
        let account_chart = (candidate.kind == super::account_charts::KIND)
            .then(|| {
                super::account_charts::decode(
                    &candidate.xml,
                    header.clone(),
                    &candidate.tree,
                    object_names(&candidate.kind, &candidate.tree)?,
                )
            })
            .transpose()?;
        let calculation_chart = (candidate.kind == super::calculation_families::CHART)
            .then(|| {
                super::calculation_families::decode_chart(
                    &candidate.xml,
                    header.clone(),
                    &candidate.tree,
                    object_names(&candidate.kind, &candidate.tree)?,
                )
            })
            .transpose()?;
        let calculation_register = (candidate.kind == super::calculation_families::REGISTER)
            .then(|| {
                let forms =
                    bound_register_forms(&candidate.kind, &header.uuid, &candidate.tree, owned)?;
                super::calculation_families::decode_register(
                    &candidate.xml,
                    header.clone(),
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                    &forms.identities,
                )
            })
            .transpose()?;
        let accounting_register = (candidate.kind == super::accounting_registers::KIND)
            .then(|| {
                let forms =
                    bound_register_forms(&candidate.kind, &header.uuid, &candidate.tree, owned)?;
                super::accounting_registers::decode(
                    &candidate.xml,
                    header.clone(),
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                    &forms.identities,
                )
            })
            .transpose()?;
        let business_task = super::business_task::admitted(&candidate.kind)
            .then(|| {
                super::business_task::decode(
                    &candidate.kind,
                    &candidate.tree,
                    &candidate.xml,
                    header.clone(),
                    object_names(&candidate.kind, &candidate.tree)?,
                    &compiler,
                    staged,
                )
            })
            .transpose()?;
        ensure!(
            headers
                .insert(
                    identity,
                    VerifiedDescriptor {
                        header,
                        generated: candidate.generated,
                        external_source,
                        command_group,
                        common_command,
                        filter,
                        subsystem,
                        scheduled_job,
                        constant,
                        functional_option,
                        common_form,
                        sequence,
                        journal,
                        nonpersistent,
                        information_register,
                        accumulation_register,
                        calculation_chart,
                        calculation_register,
                        characteristic_chart,
                        account_chart,
                        business_task,
                        accounting_register,
                        style: candidate.kind == StyleLayout::KIND,
                        role: candidate.kind == RoleLayout::KIND,
                    }
                )
                .is_none(),
            "duplicate registry-only owner"
        );
    }
    // Asset coverage belongs to the measured family, not merely to a generic
    // codec capable of reading a row.
    for name in staged.keys() {
        if let Some((owner, suffix)) = name.rsplit_once('.')
            && let Some(verified) = headers.get(owner)
        {
            if verified.style {
                ensure!(
                    suffix == StyleLayout::SUFFIX,
                    "Style owner has an unmeasured auxiliary asset"
                );
                let plain = inflate_complete_row(staged[name])?;
                style::validate_plaintext(&plain, context.is_xml_2_21(), &|id| {
                    style_items.get(id).copied()
                })
                .with_context(|| format!("invalid initial Style body {name}"))?;
                continue;
            }
            if verified.role {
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
            if let Some(job) = &verified.scheduled_job {
                ensure!(
                    suffix == ibcmd_restructure::scheduled_jobs::JobLayout::SCHEDULE_BODY_SUFFIX
                        && job.has_schedule(),
                    "ScheduledJob owner has an unmeasured auxiliary asset"
                );
                continue;
            }
            // Both native profiles preserve a declared CommonCommand
            // module without changing its descriptor-derived caches;
            // the shared initial asset loop validates its full framing.
            ensure!(
                (verified.common_command.is_some()
                    && SourceAssetRegistry
                        .route_by_suffix(COMMON_COMMAND_KIND, suffix)
                        .is_some_and(|route| route.role() == SourceAssetRole::CommandModule))
                    || (verified.subsystem.is_some()
                        && SourceAssetRegistry
                            .route_by_suffix(SUBSYSTEM_KIND, suffix)
                            .is_some_and(|route| route.role() == SourceAssetRole::CommandInterface))
                    || (verified.common_form.is_some()
                        && SourceAssetRegistry
                            .route_by_suffix(COMMON_FORM_KIND, suffix)
                            .is_some_and(|route| route.role() == SourceAssetRole::FormModule))
                    || (verified.sequence.is_some()
                        && SourceAssetRegistry
                            .route_by_suffix(super::sequences::KIND, suffix)
                            .is_some_and(|route| route.role() == SourceAssetRole::RecordSetModule))
                    || verified.business_task.as_ref().is_some_and(|owner|owner.has_flowchart()
                        && SourceAssetRegistry.route_by_suffix(ibcmd_restructure::schema::business_task_layout::BUSINESS_PROCESS,suffix)
                            .is_some_and(|route|route.role()==SourceAssetRole::Flowchart))
                    || verified
                        .nonpersistent
                        .as_ref()
                        .is_some_and(|owner| SourceAssetRegistry
                            .route_by_suffix(&owner.facts.kind, suffix)
                            .is_some_and(|route| route.role() == SourceAssetRole::ObjectModule
                                || route.role() == SourceAssetRole::ManagerModule)),
                "registry-only owner has an unmeasured auxiliary asset"
            );
        }
    }
    Ok((headers, physical_commands, physical_templates))
}
