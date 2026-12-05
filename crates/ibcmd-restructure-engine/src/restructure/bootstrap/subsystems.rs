//! Initial subsystem trees and their complete descriptor-derived service state.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, ObjectXml,
    common::{Subsystem, validate_registry_identity},
    export::{ExportContext, object_names, owned_object_names},
    native_text,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, serialize_row},
    service_cache::{
        CACHE_C40AAFD6, SUBSYSTEM_KIND, command_service_cache::SUBSYSTEM_PICTURE, rows,
    },
};

use crate::{
    restructure::{
        caches::{
            help_props::{Entry, HelpProps},
            order::iteration_order,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
        },
        plan::row_bytes,
    },
    si::NewRecord,
};

pub(super) struct Node {
    pub id: String,
    pub parent: String,
    pub root: String,
    pub path: PathBuf,
}

/// Iterative preorder over exactly the declared rows. Resolve every scoped
/// identity before any descriptor tries to look up its content or children.
pub(super) fn bind(
    roots: &[String],
    configuration: &str,
    staged: &BTreeMap<String, &Vec<u8>>,
    context: &mut ExportContext,
    declared: &mut BTreeSet<String>,
) -> Result<Vec<Node>> {
    let mut stack = roots
        .iter()
        .rev()
        .map(|id| {
            (
                id.clone(),
                configuration.to_owned(),
                id.clone(),
                PathBuf::from("Subsystems"),
            )
        })
        .collect::<Vec<_>>();
    let mut nodes = Vec::new();
    let mut seen = BTreeSet::new();
    let mut names = BTreeSet::new();
    while let Some((id, parent, root, folder)) = stack.pop() {
        ensure!(
            seen.insert(id.clone()),
            "subsystem {id} has multiple owners or a cycle"
        );
        ensure!(
            crate::text::is_uuid_text(&id) && !uuid::Uuid::parse_str(&id)?.is_nil(),
            "invalid subsystem identity"
        );
        let blob = staged
            .get(&id)
            .with_context(|| format!("missing subsystem descriptor {id}"))?;
        let tree = ibcmd_metadata_model::metadata_model::brace::parse_row_strict(&row_bytes(blob))?;
        let identities = if parent == configuration {
            object_names(SUBSYSTEM_KIND, &tree)?
        } else {
            ensure!(
                declared.insert(id.clone()) && context.names.name(&id).is_none(),
                "subsystem {id} has another declared metadata owner"
            );
            let owner = context
                .names
                .name(&parent)
                .context("nested subsystem parent has no identity")?;
            owned_object_names(SUBSYSTEM_KIND, &tree, owner)?
        };
        ensure!(
            identities.uuid == id,
            "subsystem descriptor identity differs from declared row"
        );
        // Names may themselves contain dots. Strip the exact owner scope
        // rather than interpreting punctuation in a stored short name.
        let scope = if parent == configuration {
            format!("{SUBSYSTEM_KIND}.")
        } else {
            format!(
                "{}.{}.",
                context
                    .names
                    .name(&parent)
                    .context("nested subsystem parent has no identity")?,
                SUBSYSTEM_KIND
            )
        };
        let short = identities
            .full_name
            .strip_prefix(&scope)
            .context("subsystem name does not belong to its parent scope")?;
        validate_registry_identity(short, &[])
            .with_context(|| format!("invalid subsystem identity {id}: {short}"))?;
        ensure!(
            names.insert(identities.full_name.to_lowercase()),
            "ambiguous subsystem name within parent"
        );
        let path = folder.join(format!("{short}.xml"));
        context.names.add(&identities);
        let children = Subsystem::stored_children(&tree)?;
        let child_folder = path.with_extension("").join("Subsystems");
        stack.extend(
            children
                .into_iter()
                .rev()
                .map(|child| (child, id.clone(), root.clone(), child_folder.clone())),
        );
        nodes.push(Node {
            id,
            parent,
            root,
            path,
        });
    }
    Ok(nodes)
}

/// Invoked only after the entire descriptor has been reproduced exactly by
/// the closed-source compiler.
pub(super) fn decode(xml: &[u8], path: &Path, context: &DescriptorContext) -> Result<Subsystem> {
    let doc = MetadataXml::parse(xml)?;
    let element = doc.object()?;
    let properties = element
        .child("Properties")
        .context("subsystem properties")?;
    let mut subsystem = Subsystem::from_xml(
        &ObjectXml {
            element,
            kind: SUBSYSTEM_KIND,
            uuid: element.attr("uuid").context("subsystem UUID")?.to_owned(),
            name: properties
                .child_text("Name")
                .context("subsystem name")?
                .to_owned(),
            path,
        },
        context,
    )?;
    super::command_groups::validate_picture_identity(&subsystem.picture)?;
    // Closed XML decoding removes the storage line-break representation;
    // derive the registry and explanation from the same native text domain
    // as the verified descriptor. Preserve explicit CR and CRLF sequences.
    for (_, text) in subsystem
        .header
        .synonym
        .iter_mut()
        .chain(subsystem.explanation.iter_mut())
    {
        *text = native_text(text);
    }
    ensure!(
        subsystem.content.iter().collect::<BTreeSet<_>>().len() == subsystem.content.len(),
        "duplicate subsystem content member"
    );
    Ok(subsystem)
}

pub(super) fn record(node: &Node, model: &Subsystem, kind: usize) -> NewRecord {
    NewRecord {
        uuid: node.id.clone(),
        parent: node.parent.clone(),
        kind,
        name: model.header.name.clone(),
        synonyms: super::escaped_synonyms(model.header.synonym.clone()),
        flags: (
            u8::from(model.include_help_in_contents),
            u8::from(model.include_in_command_interface),
        ),
    }
}

pub(super) fn add(
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    nodes: &[Subsystem],
    collections: &[Collection],
) -> Result<()> {
    if nodes.is_empty() {
        return Ok(());
    }
    let by_key = nodes
        .iter()
        .map(|value| (value.header.uuid.as_str(), value))
        .collect::<BTreeMap<_, _>>();
    let members = nodes
        .iter()
        .filter(|value| !value.content.is_empty())
        .collect::<Vec<_>>();
    let mut groups = vec![Brace::atom(members.len())];
    for id in iteration_order(members.iter().map(|node| node.header.uuid.as_str()))? {
        let value = by_key[id];
        groups.push(Brace::uuid(id));
        groups.push(Brace::atom(value.content.len()));
        // Native stores the content cache as a prepended membership list,
        // independent of the descriptor's preserved source order.
        groups.extend(value.content.iter().rev().map(|id| Brace::uuid(id)));
    }
    // The single-command section is a sorted UUID set, unlike the preceding
    // hash-ordered membership groups. Empty and mixed membership controls on
    // both profiles produce the same ascending flag order.
    let commands = nodes
        .iter()
        .filter(|value| value.use_one_command)
        .map(|node| node.header.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let mut one_command = vec![Brace::atom(commands.len())];
    one_command.extend(commands.into_iter().map(Brace::uuid));
    service.insert(
        CACHE_C40AAFD6,
        serialize_row(&Brace::List(vec![
            Brace::num(1),
            Brace::List(groups),
            Brace::List(one_command),
        ])),
    );
    let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
    let mut collections = collections.to_vec();
    let collection = collections
        .iter_mut()
        .find(|collection| kind_of_class(&collection.class) == Some(SUBSYSTEM_KIND))
        .context("subsystem class absent from configuration")?;
    collection.objects = nodes.iter().map(|node| node.header.uuid.clone()).collect();
    for node in nodes {
        help.entries.push(Entry {
            key: node.header.uuid.clone(),
            props: vec![super::command_groups::typed(
                SUBSYSTEM_PICTURE,
                node.picture.to_brace(),
            )],
        });
        if !node.explanation.is_empty() {
            synonyms.add_initial_object(
                "Explanation",
                &node.header.uuid,
                &node.explanation,
                &collections,
                &kind_of_class,
            )?;
        }
    }
    service.insert(rows::HELP_PROPS, help.render());
    service.insert(rows::SYNONYMS, synonyms.render());
    Ok(())
}
