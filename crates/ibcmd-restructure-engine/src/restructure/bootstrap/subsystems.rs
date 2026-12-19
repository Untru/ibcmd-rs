//! Verified initial Subsystem descriptors, recursive pre-order registry
//! records, picture property entries, explanation entries, and content/one-command
//! service cache (`c40aafd6-c889-4229-807a-851d0bc5bc97.si`).

use anyhow::{Context, Result, ensure};
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::ir::PictureIr;
use ibcmd_ir::si_project::project_subsystem_si;
use ibcmd_metadata_model::metadata_model::{
    ContextResolver, DescriptorContext,
    brace::{Brace as ModelBrace, parse_row_strict, serialize_row},
    common::Header,
    decode_metadata_element,
    export::{NameIndex, names::owned_objects_strict, owned_object_names},
    projection::{header as ir_header, resolve_picture_for_storage, validate_picture_identity},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{
        command_service_cache::EXPLICIT_UUID_REFERENCE_PREFIX, subsystem_service_cache as layout,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};
use uuid::Uuid;

use super::{command_groups::typed, registry_only::VerifiedDescriptor};
use crate::{
    restructure::caches::{
        help_props::Entry as HelpEntry,
        order::{MsvcTable, uuid_hash},
        registry::initial_class,
    },
    si::NewRecord,
};

/// Verified initial `Subsystem` facts projected from `ibcmd-ir`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SubsystemFacts {
    pub header: Header,
    pub registry_flags: (u8, u8),
    pub picture: PictureIr,
    pub content_uuids_reversed: Vec<String>,
    pub use_one_command: bool,
    pub explanation: Vec<(String, String)>,
    pub children: Vec<String>,
}

/// Recursively index nested `Subsystem` descriptors in the global identity
/// graph and export name index before descriptor roundtrip verification.
pub(super) fn index_nested(
    owner_tree: &ModelBrace,
    owner_full_name: &str,
    staged: &BTreeMap<String, &Vec<u8>>,
    identities: &mut BTreeSet<Uuid>,
    qualified_names: &mut BTreeSet<String>,
    name_index: &mut NameIndex,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth < layout::SUBSYSTEM_MAX_NESTING_DEPTH,
        "subsystem nesting depth limit exceeded"
    );
    for (child_kind, child_uuid) in owned_objects_strict(owner_tree)? {
        ensure!(
            child_kind == layout::SUBSYSTEM_KIND,
            "subsystem owns unrepresented child kind {child_kind}"
        );
        let blob = staged.get(&child_uuid).with_context(|| {
            format!(
                "ConfigSave has no {} descriptor {child_uuid}",
                layout::SUBSYSTEM_KIND
            )
        })?;
        let child_tree = parse_row_strict(&inflate_complete_row(blob)?)?;
        let child_names = owned_object_names(layout::SUBSYSTEM_KIND, &child_tree, owner_full_name)?;
        ensure!(
            child_names.uuid == child_uuid,
            "{} descriptor identity {} differs from staged row {child_uuid}",
            layout::SUBSYSTEM_KIND,
            child_names.uuid
        );
        ensure!(
            identities.insert(super::wire_uuid(&child_uuid)?),
            "duplicate initial metadata identity"
        );
        ensure!(
            qualified_names.insert(child_names.full_name.to_lowercase()),
            "duplicate qualified metadata name {}",
            child_names.full_name
        );
        ensure!(
            child_names.children.is_empty() && child_names.types.is_empty(),
            "nested subsystem has unrepresented children or generated types"
        );
        let child_full_name = child_names.full_name.clone();
        name_index.add(&child_names);
        index_nested(
            &child_tree,
            &child_full_name,
            staged,
            identities,
            qualified_names,
            name_index,
            depth + 1,
        )?;
    }
    Ok(())
}

/// Called only after the complete descriptor was recompiled and matched in
/// the closed staged source context.
pub(super) fn decode(
    xml: &[u8],
    _path: &Path,
    context: &DescriptorContext,
) -> Result<SubsystemFacts> {
    let doc = MetadataXml::parse(xml)?;
    let element = doc.object()?;
    let props = element
        .child("Properties")
        .context("subsystem properties")?;
    let mut seen_content = BTreeSet::new();
    for item in props
        .child("Content")
        .into_iter()
        .flat_map(|list| list.children_named("Item"))
    {
        let spelled = item.text.trim();
        ensure!(
            !spelled.starts_with(EXPLICIT_UUID_REFERENCE_PREFIX),
            "subsystem content reference is not a declared metadata owner"
        );
        let target = context
            .index
            .uuid_of(spelled)
            .context("unbound subsystem content metadata target")?;
        ensure!(
            seen_content.insert(super::wire_uuid(target)?),
            "duplicate subsystem content identity"
        );
    }

    let object = decode_metadata_element(element, ObjectKind::Subsystem, context)?;
    let profile = ProfileId::from_xml_version(&context.version)
        .with_context(|| format!("unsupported XML version {:?}", context.version))?;
    let resolver = ContextResolver(context);
    let si = project_subsystem_si(&object, profile, &resolver)?;
    let picture = resolve_picture_for_storage(&si.help_picture.2, context)?;
    validate_picture_identity(&picture)?;

    let header = ir_header(&object);
    let own = context
        .index
        .objects_by_uuid
        .get(&header.uuid)
        .with_context(|| format!("Subsystem {} is not in the index", header.name))?;
    let mut children = Vec::with_capacity(object.child_names.len());
    let mut seen_children = BTreeSet::new();
    for child_name in &object.child_names {
        let full = format!("{own}.Subsystem.{child_name}");
        let child_uuid = context
            .index
            .uuid_of(&full)
            .with_context(|| format!("unresolved nested subsystem {full}"))?
            .to_owned();
        ensure!(
            seen_children.insert(super::wire_uuid(&child_uuid)?),
            "duplicate nested subsystem identity"
        );
        children.push(child_uuid);
    }

    Ok(SubsystemFacts {
        header,
        registry_flags: si.registry_flags,
        picture,
        content_uuids_reversed: si.content_uuids_reversed,
        use_one_command: si.use_one_command,
        explanation: si.explanation,
        children,
    })
}

/// Consume a verified subsystem and its nested subtree in recursive pre-order,
/// emitting registry records, registering nested descriptor/kind ownership,
/// and appending each subsystem to `ordered`.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_tree(
    uuid: &str,
    parent: &str,
    verified_headers: &mut HashMap<String, VerifiedDescriptor>,
    descriptors: &mut BTreeSet<String>,
    kinds: &mut BTreeMap<String, String>,
    classes: &mut Vec<String>,
    records: &mut Vec<NewRecord>,
    ordered: &mut Vec<SubsystemFacts>,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth < layout::SUBSYSTEM_MAX_NESTING_DEPTH,
        "subsystem nesting depth limit exceeded"
    );
    let verified = verified_headers
        .remove(uuid)
        .context("subsystem owner lacks its verified descriptor")?;
    let subsystem = verified
        .subsystem
        .context("verified descriptor is not a subsystem")?;
    ensure!(
        subsystem.header.uuid == uuid,
        "{} descriptor identity {} differs from staged row {uuid}",
        layout::SUBSYSTEM_KIND,
        subsystem.header.uuid
    );
    let class_index = initial_class(classes, layout::SUBSYSTEM_CLASS)?;
    records.push(NewRecord {
        uuid: uuid.to_owned(),
        parent: parent.to_owned(),
        kind: class_index,
        name: subsystem.header.name.clone(),
        synonyms: super::escaped_synonyms(subsystem.header.synonym.clone()),
        flags: subsystem.registry_flags,
    });
    let children = subsystem.children.clone();
    ordered.push(subsystem);
    for child in children {
        ensure!(
            descriptors.insert(child.clone()),
            "subsystem lists nested descriptor {child} more than once"
        );
        kinds.insert(child.clone(), layout::SUBSYSTEM_KIND.to_owned());
        collect_tree(
            &child,
            uuid,
            verified_headers,
            descriptors,
            kinds,
            classes,
            records,
            ordered,
            depth + 1,
        )?;
    }
    Ok(())
}

/// Build `c4629235` (`HELP_PROPS`) entries for all subsystems in recursive
/// pre-order. Every subsystem carries property `12` (`Picture`), even when the
/// picture is empty.
pub(super) fn help_entries(subsystems: &[SubsystemFacts]) -> Result<Vec<HelpEntry>> {
    subsystems
        .iter()
        .map(|subsystem| {
            let picture = ibcmd_ir::picture_codec::encode_brace(
                &subsystem.picture,
                &ibcmd_ir::ir::MapResolver::default(),
                "subsystem picture",
            )?;
            Ok(HelpEntry {
                key: subsystem.header.uuid.clone(),
                props: vec![typed(layout::SUBSYSTEM_PICTURE, picture)],
            })
        })
        .collect()
}

/// Collect non-empty localized `Explanation` values in recursive pre-order for
/// `facbfffe` section 7.
pub(super) fn explanations(subsystems: &[SubsystemFacts]) -> Vec<(String, Vec<(String, String)>)> {
    subsystems
        .iter()
        .filter(|subsystem| !subsystem.explanation.is_empty())
        .map(|subsystem| (subsystem.header.uuid.clone(), subsystem.explanation.clone()))
        .collect()
}

/// Build `c40aafd6-c889-4229-807a-851d0bc5bc97.si`:
/// `{1, <non-empty content map in MsvcTable pre-order, members reversed>,
///      <UseOneCommand=true UUIDs sorted in unsigned canonical order>}`.
pub(super) fn content_cache(subsystems: &[SubsystemFacts]) -> Result<Vec<u8>> {
    let with_content: Vec<&SubsystemFacts> = subsystems
        .iter()
        .filter(|subsystem| !subsystem.content_uuids_reversed.is_empty())
        .collect();
    let mut table = MsvcTable::new();
    for subsystem in &with_content {
        table.insert(uuid_hash(&subsystem.header.uuid)?);
    }
    let mut content_list = vec![ModelBrace::num(i64::try_from(with_content.len())?)];
    for &position in table.order() {
        let subsystem = with_content[position];
        content_list.push(ModelBrace::atom(&subsystem.header.uuid));
        content_list.push(ModelBrace::num(i64::try_from(
            subsystem.content_uuids_reversed.len(),
        )?));
        for member in &subsystem.content_uuids_reversed {
            content_list.push(ModelBrace::atom(member));
        }
    }

    let one_command: BTreeSet<&str> = subsystems
        .iter()
        .filter(|subsystem| subsystem.use_one_command)
        .map(|subsystem| subsystem.header.uuid.as_str())
        .collect();
    let mut one_command_list = vec![ModelBrace::num(i64::try_from(one_command.len())?)];
    for uuid in one_command {
        one_command_list.push(ModelBrace::atom(uuid));
    }

    Ok(serialize_row(&ModelBrace::List(vec![
        ModelBrace::num(layout::SUBSYSTEM_CONTENT_CACHE_VERSION),
        ModelBrace::List(content_list),
        ModelBrace::List(one_command_list),
    ])))
}
