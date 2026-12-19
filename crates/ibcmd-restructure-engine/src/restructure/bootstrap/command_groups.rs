//! Shared native command property map and typed initial command-group facts.

use anyhow::{Context, Result, ensure};
use ibcmd_format_schema::command_group as cg;
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::ir::{IrObject, PictureIr};
use ibcmd_ir::si_project::project_command_group_si;
use ibcmd_metadata_model::metadata_model::{
    ContextResolver, DescriptorContext,
    common::{Header, Localized, crlf_strings, localized_brace, validate_registry_identity},
    compile_descriptor, decode_metadata_element,
    export::object_names,
    projection,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    descriptor::layout as descriptor_layout,
    service_cache::{
        CACHE_E05C0074, CATALOG_KIND, COMMAND_KIND, DOCUMENT_KIND, command_service_cache as layout,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use crate::restructure::caches::{
    help_props::{Entry, HelpProps},
    order::iteration_order,
};
use crate::si::NewRecord;

fn owned_command_members<'a>(kind: &str, tree: &'a Brace) -> Result<(&'static str, &'a [Brace])> {
    descriptor_layout(kind)
        .context("unrepresented physical command owner")?
        .owner_commands(tree)
}

pub(super) fn physical_owner(kind: &str) -> bool {
    matches!(kind, CATALOG_KIND | DOCUMENT_KIND)
}

struct OwnerCommandProof {
    class: &'static str,
    stored: Vec<Brace>,
    commands: Vec<super::common_commands::CommandFacts>,
}

/// Complete, owner-scoped inline command proof. A physical planner may
/// consume a collection only after the typed records and the cache have
/// been generated from the exact same owner descriptor.
#[derive(Default)]
pub(super) struct PhysicalCommands {
    owners: BTreeMap<String, OwnerCommandProof>,
    identities: BTreeSet<uuid::Uuid>,
}

impl PhysicalCommands {
    pub fn bind(
        &mut self,
        kind: &str,
        owner: &str,
        tree: &Brace,
        xml: &[u8],
        path: &Path,
        compiler: &DescriptorContext,
    ) -> Result<()> {
        ensure!(
            physical_owner(kind),
            "unrepresented physical command owner family"
        );
        let (class, stored) = owned_command_members(kind, tree)?;
        ensure!(!stored.is_empty(), "physical command proof has no members");
        // The ordinary XML decoder is intentionally tolerant of some opaque
        // wrapper values. Prove the complete native command collection with
        // the existing closed-source compiler rather than inferring them.
        let rebuilt = parse_row_strict(&compile_descriptor(kind, path, xml, compiler)?)?;
        let (rebuilt_class, rebuilt_members) = owned_command_members(kind, &rebuilt)?;
        ensure!(
            class == rebuilt_class && stored == rebuilt_members,
            "physical command collection has an unrepresented stored member or wrapper"
        );
        let identities = object_names(kind, tree)?;
        ensure!(
            identities.uuid == owner,
            "physical command owner identity differs"
        );
        let document = MetadataXml::parse(xml)?;
        let object = document.object()?;
        let children = object
            .child("ChildObjects")
            .context("physical command owner has no children")?;
        let mut commands = Vec::new();
        let mut names = BTreeSet::new();
        for element in children.children_named(COMMAND_KIND) {
            let command =
                super::common_commands::decode_element(element, COMMAND_KIND, path, compiler)?;
            let header = &command.header;
            validate_registry_identity(&header.name, &header.synonym)?;
            let id = uuid::Uuid::parse_str(&header.uuid)?;
            ensure!(
                !id.is_nil()
                    && self.identities.insert(id)
                    && names.insert(header.name.to_lowercase())
                    && identities.children.contains(&(
                        format!("{}.{}.{}", identities.full_name, COMMAND_KIND, header.name),
                        header.uuid.clone(),
                    )),
                "physical command identity is duplicated or not bound to this owner"
            );
            commands.push(command);
        }
        ensure!(
            commands.len() == stored.len(),
            "physical command records differ from the complete owner collection"
        );
        ensure!(
            self.owners
                .insert(
                    owner.to_owned(),
                    OwnerCommandProof {
                        class,
                        stored: stored.to_vec(),
                        commands,
                    }
                )
                .is_none(),
            "physical command owner was already verified"
        );
        Ok(())
    }

    pub fn commands(&self, owner: &str) -> &[super::common_commands::CommandFacts] {
        self.owners
            .get(owner)
            .map_or(&[], |proof| proof.commands.as_slice())
    }

    pub fn contains(&self, command: &str) -> bool {
        uuid::Uuid::parse_str(command).is_ok_and(|id| self.identities.contains(&id))
    }

    pub fn records(&self, owner: &str, classes: &mut Vec<String>) -> Result<Vec<NewRecord>> {
        let Some(proof) = self.owners.get(owner) else {
            return Ok(Vec::new());
        };
        proof
            .commands
            .iter()
            .map(|command| {
                Ok(NewRecord {
                    uuid: command.header.uuid.clone(),
                    parent: owner.to_owned(),
                    kind: crate::restructure::caches::registry::initial_class(
                        classes,
                        proof.class,
                    )?,
                    name: command.header.name.clone(),
                    synonyms: super::escaped_synonyms(command.header.synonym.clone()),
                    // The owner-inline wire envelope has no help flag.
                    flags: (0, 0),
                })
            })
            .collect()
    }

    pub fn account_for_physical(
        &self,
        kind: &str,
        owner: &str,
        tree: &Brace,
        members: &mut super::Members,
    ) -> Result<()> {
        let (class, stored) = owned_command_members(kind, tree)?;
        if stored.is_empty() {
            ensure!(
                !self.owners.contains_key(owner),
                "unexpected physical command proof"
            );
            return Ok(());
        }
        let proof = self
            .owners
            .get(owner)
            .context("physical owner has unverified Commands collection")?;
        ensure!(
            class == proof.class && stored == proof.stored && stored.len() == proof.commands.len(),
            "physical owner's command collection differs from verified service plan"
        );
        let mut matched = 0;
        members.others.retain(|(candidate, count)| {
            if candidate == class && *count == stored.len() {
                matched += 1;
                false
            } else {
                true
            }
        });
        ensure!(
            matched == 1,
            "physical owner Commands collection differs from consumed service plan"
        );
        Ok(())
    }
}

/// Command-group facts used by the service-cache bootstrap. They are
/// projected from the shared schema-driven IR object, not re-parsed here.
pub(super) struct CommandGroupFacts {
    pub header: Header,
    pub picture: PictureIr,
    pub category: i64,
    pub representation: i64,
    pub tooltip: Localized,
}

/// Called only after the complete descriptor was recompiled and matched in
/// the closed staged source context.
pub(super) fn decode(
    xml: &[u8],
    _path: &Path,
    context: &DescriptorContext,
) -> Result<CommandGroupFacts> {
    let doc = MetadataXml::parse(xml)?;
    let element = doc.object()?;
    ensure!(
        element.name == cg::KIND,
        "command group descriptor kind mismatch"
    );
    let object = decode_metadata_element(element, ObjectKind::CommandGroup, context)?;
    command_group_facts(&object, context)
}

fn command_group_facts(
    object: &IrObject,
    context: &DescriptorContext,
) -> Result<CommandGroupFacts> {
    ensure!(
        !cg::is_native_command_group_identity(&object.uuid),
        "command group aliases a native command group"
    );
    let profile = ProfileId::from_xml_version(&context.version)
        .context("unsupported metadata XML version for command group projection")?;
    let resolver = ContextResolver(context);
    let si = project_command_group_si(object, profile, &resolver)?;
    let picture = projection::resolve_picture_for_storage(&si.picture, context)?;
    Ok(CommandGroupFacts {
        header: projection::header(object),
        picture,
        category: si.category,
        representation: si.representation,
        tooltip: si.tooltip,
    })
}

pub(super) fn typed(property: layout::TypedProperty, value: Brace) -> (String, Brace) {
    (
        property.id.to_owned(),
        Brace::List(vec![Brace::str("#"), Brace::atom(property.class), value]),
    )
}

pub(super) fn add(
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    groups: &[CommandGroupFacts],
    commands: &[super::common_commands::CommandFacts],
    owned_commands: &[&super::common_commands::CommandFacts],
) -> Result<Vec<Entry>> {
    if groups.is_empty() && commands.is_empty() && owned_commands.is_empty() {
        return Ok(Vec::new());
    }
    let mut group_help = Vec::new();
    let mut entries = Vec::new();
    let count = commands
        .len()
        .checked_add(groups.len())
        .and_then(|count| count.checked_add(owned_commands.len()))
        .context("command property count overflow")?;
    i64::try_from(count).context("command property count not representable")?;
    entries.try_reserve_exact(count)?;
    // Native inserts the complete command collection before group owners;
    // it does not follow the two classes' registry order.
    for command in commands {
        entries.push(super::common_commands::properties(command)?);
    }
    for group in groups {
        let key = &group.header.uuid;
        let picture = ibcmd_ir::picture_codec::encode_brace(
            &group.picture,
            &ibcmd_ir::ir::MapResolver::default(),
            "command group picture",
        )?;
        group_help.push(Entry {
            key: key.clone(),
            props: vec![
                typed(layout::CATEGORY, Brace::num(group.category)),
                typed(layout::PICTURE, picture),
                typed(layout::REPRESENTATION, Brace::num(group.representation)),
            ],
        });
        let mut tooltip = localized_brace(&group.tooltip);
        crlf_strings(&mut tooltip);
        entries.push(Entry {
            key: key.clone(),
            props: vec![typed(layout::TOOLTIP, tooltip)],
        });
    }

    // Inline commands follow groups in owner traversal order. Equal hash
    // buckets expose any accidental phase reordering.
    for command in owned_commands {
        entries.push(super::common_commands::properties(command)?);
    }

    // The native command-properties row is a flat keyed property map in the
    // same measured UUID hash iteration order as the other service maps.
    let order = iteration_order(entries.iter().map(|entry| entry.key.as_str()))?
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut by_key = BTreeMap::new();
    for entry in entries {
        ensure!(
            by_key.insert(entry.key.clone(), entry).is_none(),
            "duplicate command property owner"
        );
    }
    let entries = order
        .into_iter()
        .map(|key| {
            by_key
                .remove(&key)
                .context("command cache order has no owner")
        })
        .collect::<Result<Vec<_>>>()?;
    service.insert(CACHE_E05C0074, HelpProps { entries }.render());
    Ok(group_help)
}
