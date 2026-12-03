//! Bind Role references to declared descriptors and actual inline children.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::{Inventory, Layout, Target};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::validate_registry_identity,
    export::{decode_object, object_names, write_document},
    index::ROOT_COLLECTIONS,
    root::export::{configuration_service_facts, stored_shape},
    xml::{Element, MetadataXml},
};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::{inflate_complete_row, parse_root_plain},
    service_cache::configuration_rows,
};

/// The source-bound inventory of one already captured effective descriptor
/// generation. Rights bodies may be validated repeatedly without rebuilding
/// the graph, but this proof is never cached across publication operations.
/// It neither changes Role membership nor admits unrelated descriptor deltas.
pub struct ExistingRoleRightsInventory {
    targets: Inventory,
    role_owners: BTreeSet<String>,
}

impl ExistingRoleRightsInventory {
    /// All packed descriptor rows and the actual root row must come from the
    /// same active or effective main generation, not a filesystem lookup or
    /// the prior generation's XML.
    pub fn from_effective(
        packed: &BTreeMap<String, Vec<u8>>,
        profile: super::BootstrapProfile,
    ) -> Result<Self> {
        let stored = super::normalized("Role descriptor inventory", packed)?;
        let load = |id: &str| -> Result<_> {
            let bytes = stored.get(id).with_context(|| {
                format!("Role descriptor {id} is missing from the effective inventory")
            })?;
            parse_row_strict(&inflate_complete_row(bytes)?)
        };
        let configuration = parse_root_plain(&inflate_complete_row(
            stored
                .get(configuration_rows::ROOT)
                .context("Role inventory has no root row")?,
        )?)?
        .configuration_uuid;
        let root = load(&configuration)?;
        let facts = configuration_service_facts(&root)?;
        ensure!(
            facts.uuid == configuration,
            "Role inventory root identity differs from descriptor"
        );
        let mut context = profile.context(facts.compatibility)?;
        context.names.add(&object_names("Configuration", &root)?);
        let mut declared = BTreeSet::from([configuration.clone(), facts.module_group_uuid.clone()]);
        let mut top = Vec::new();
        let mut role_owners = BTreeSet::new();
        for (kind, ids) in &facts.children {
            let folder = ROOT_COLLECTIONS
                .iter()
                .find_map(|(folder, candidate)| (*candidate == kind).then_some(*folder))
                .with_context(|| format!("no Role target descriptor collection for {kind}"))?;
            for id in ids {
                ensure!(
                    declared.insert(id.clone()),
                    "duplicate Role target descriptor identity"
                );
                let tree = load(id)?;
                let names = object_names(kind, &tree)?;
                ensure!(
                    names.uuid == *id,
                    "Role target descriptor identity differs from declared row"
                );
                let short = names
                    .full_name
                    .strip_prefix(&format!("{kind}."))
                    .context("Role target scope differs from metadata family")?;
                validate_registry_identity(short, &[])?;
                top.push((
                    kind.clone(),
                    id.clone(),
                    PathBuf::from(folder).join(format!("{short}.xml")),
                ));
                context.names.add(&names);
                if kind == Layout::KIND {
                    role_owners.insert(id.to_ascii_lowercase());
                }
            }
        }
        let owned =
            super::owned_descriptors::bind(&facts.children, &stored, &mut context, &mut declared)?;
        context.names.validate_unique_logical_names()?;
        let anchor = PathBuf::from("ibcmd-existing-role-descriptors");
        let root_xml = write_document(
            &decode_object("Configuration", &root, &context)?,
            &context.version,
        );
        let mut files = vec![(
            anchor.join("Configuration.xml"),
            Arc::new(root_xml.into_bytes()),
        )];
        for (kind, id, relative) in top.into_iter().chain(
            owned
                .into_iter()
                .map(|node| (node.kind.to_owned(), node.id, node.path)),
        ) {
            let tree = load(&id)?;
            let model = decode_object(&kind, &tree, &context)
                .with_context(|| format!("cannot decode Role target {kind} {id}"))?;
            let xml = write_document(&model, &context.version);
            files.push((anchor.join(relative), Arc::new(xml.into_bytes())));
        }
        let compiler = DescriptorContext::with_closed_files(
            &anchor,
            &context.version,
            &files,
            stored_shape(&root)?,
        )?;
        let targets = inventory(&compiler, &files)?;
        Ok(Self {
            targets,
            role_owners,
        })
    }

    /// Resolve an owner against the captured generation's declared Role set.
    /// Absence is meaningful only after constructing the complete inventory.
    pub fn contains_declared_role(&self, owner: &str) -> Result<bool> {
        let owner = uuid::Uuid::parse_str(owner)?.to_string();
        Ok(self.role_owners.contains(&owner))
    }

    /// Validate the complete native compressed Rights body of a declared Role.
    /// The body is retained unchanged by the caller, not rebuilt or executed.
    pub fn validate_stored(&self, owner: &str, packed: &[u8]) -> Result<()> {
        ensure!(
            self.contains_declared_role(owner)?,
            "Rights body owner is not a declared Role in this generation"
        );
        let plain = inflate_complete_row(packed)?;
        ibcmd_compiler_families::compiler::bodies::rights::initial::validate_plaintext(
            &plain,
            &self.targets,
        )
    }
}

/// Build once from the same closed source inventory used by the descriptor
/// compiler. Child ownership is structural, never guessed by splitting a
/// logical name (stored metadata names may contain dots).
pub(super) fn inventory(
    compiler: &DescriptorContext,
    files: &[(PathBuf, Arc<Vec<u8>>)],
) -> Result<Inventory> {
    let mut inventory = Inventory::default();
    for (_, xml) in files {
        let document = MetadataXml::parse(xml)?;
        let object = document.object()?;
        let uuid = object.attr("uuid").context("Role target descriptor UUID")?;
        let name = compiler
            .index
            .objects_by_uuid
            .get(uuid)
            .context("Role target descriptor absent from closed source index")?;
        collect(&mut inventory, compiler, object, name, None)?;
    }
    Ok(inventory)
}

fn collect(
    inventory: &mut Inventory,
    compiler: &DescriptorContext,
    element: &Element,
    full_name: &str,
    parent: Option<&str>,
) -> Result<()> {
    let uuid = element.attr("uuid").context("Role target UUID")?;
    let properties = element.child("Properties");
    let name = properties
        .and_then(|p| p.child_text("Name"))
        .unwrap_or_default();
    if parent.is_some() {
        ensure!(
            compiler
                .index
                .children
                .get(full_name)
                .is_some_and(|id| id == uuid),
            "Role inline target differs from closed declared metadata child"
        );
    }
    inventory.insert(
        uuid,
        Target {
            kind: element.name.clone(),
            name: name.to_owned(),
            full_name: full_name.to_owned(),
            parent: parent.map(str::to_owned),
            chart: properties
                .and_then(|p| p.child_text(Layout::XML_CHART))
                .map(str::to_owned),
            max_dimensions: properties
                .and_then(|p| p.child_text(Layout::XML_MAX_DIMENSIONS))
                .and_then(|value| value.parse().ok()),
        },
    )?;
    if let Some(children) = element.child("ChildObjects") {
        for child in &children.children {
            // Separate descriptors are visited through their own actual
            // source paths; only inline UUID-bearing metadata is nested here.
            if child.attr("uuid").is_none() {
                continue;
            }
            let name = child
                .path(&["Properties", "Name"])
                .map(|name| name.text.as_str())
                .unwrap_or_default();
            let full = format!("{full_name}.{}.{name}", child.name);
            collect(inventory, compiler, child, &full, Some(uuid))?;
        }
    }
    Ok(())
}
