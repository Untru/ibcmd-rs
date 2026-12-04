//! Complete immutable stored descriptor graph for existing projections.
//! Derived XML is used only inside the closed compiler context; it is never
//! read from a filesystem or taken as evidence of the original stored AST.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::Brace,
    common::validate_registry_identity,
    compile_descriptor,
    export::{ObjectNames, decode_object, object_names, owned_object_names, write_document},
    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
    root::export::{ConfigurationServiceFacts, configuration_service_facts, stored_shape},
};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::{inflate_complete_row, parse_root_plain},
    service_cache::configuration_rows,
};

pub(super) struct Graph {
    pub root: Brace,
    pub facts: ConfigurationServiceFacts,
    pub compiler: DescriptorContext,
    pub export: ibcmd_metadata_model::metadata_model::export::ExportContext,
    pub files: Vec<(PathBuf, Arc<Vec<u8>>)>,
    /// Secondary identities from the actual raw descriptor graph, including
    /// generated identities that a derived source index can coalesce.
    pub secondary_ids: BTreeSet<String>,
    pub owned_descriptors: Vec<super::owned_descriptors::OwnedDescriptor>,
    by_owner: BTreeMap<String, usize>,
}

fn remember_secondary(ids: &mut BTreeSet<String>, names: &ObjectNames) {
    ids.extend(names.children.iter().map(|(_, id)| id.to_ascii_lowercase()));
    for generated in &names.types {
        ids.insert(generated.type_id.to_ascii_lowercase());
        ids.insert(generated.value_id.to_ascii_lowercase());
    }
}

impl Graph {
    pub(super) fn bind(
        packed: &BTreeMap<String, Vec<u8>>,
        profile: super::BootstrapProfile,
    ) -> Result<Self> {
        let stored = super::normalized("closed descriptor inventory", packed)?;
        let load = |id: &str| -> Result<_> {
            let bytes = stored.get(id).with_context(|| {
                format!("descriptor {id} is missing from the effective inventory")
            })?;
            parse_row_strict(&inflate_complete_row(bytes)?)
        };
        let configuration = parse_root_plain(&inflate_complete_row(
            stored
                .get(configuration_rows::ROOT)
                .context("descriptor inventory has no root row")?,
        )?)?
        .configuration_uuid;
        let root = load(&configuration)?;
        let facts = configuration_service_facts(&root)?;
        ensure!(
            facts.uuid == configuration,
            "descriptor inventory root identity differs from descriptor"
        );
        let mut context = profile.context(facts.compatibility)?;
        let root_names = object_names("Configuration", &root)?;
        context.names.add(&root_names);
        let mut secondary_ids = BTreeSet::from([facts.module_group_uuid.clone()]);
        remember_secondary(&mut secondary_ids, &root_names);
        let mut declared = BTreeSet::from([configuration.clone(), facts.module_group_uuid.clone()]);
        let mut top = Vec::new();
        for (kind, ids) in &facts.children {
            let folder = ROOT_COLLECTIONS
                .iter()
                .chain(NESTED_COLLECTIONS)
                .find_map(|(folder, candidate)| (*candidate == kind).then_some(*folder))
                .with_context(|| format!("no stored descriptor collection for {kind}"))?;
            for id in ids {
                ensure!(
                    declared.insert(id.clone()),
                    "duplicate root descriptor identity"
                );
                let tree = load(id)?;
                let names = object_names(kind, &tree)?;
                ensure!(
                    names.uuid == *id,
                    "descriptor identity differs from declared row"
                );
                let short = names
                    .full_name
                    .strip_prefix(&format!("{kind}."))
                    .context("descriptor scope differs from metadata family")?;
                validate_registry_identity(short, &[])?;
                remember_secondary(&mut secondary_ids, &names);
                top.push((
                    kind.clone(),
                    id.clone(),
                    PathBuf::from(folder).join(format!("{short}.xml")),
                ));
                context.names.add(&names);
            }
        }
        let owned = super::owned_descriptors::bind_strict(
            &facts.children,
            &stored,
            &mut context,
            &mut declared,
        )?;
        for node in &owned {
            let tree = load(&node.id)?;
            let scope = context
                .names
                .name(&node.owner)
                .context("owned descriptor parent scope missing")?;
            let names = owned_object_names(node.kind, &tree, scope)?;
            remember_secondary(&mut secondary_ids, &names);
        }
        context.names.validate_unique_logical_names()?;
        let anchor = PathBuf::from("ibcmd-existing-closed-descriptors");
        let root_xml = write_document(
            &decode_object("Configuration", &root, &context)?,
            &context.version,
        );
        let mut files = vec![(
            anchor.join("Configuration.xml"),
            Arc::new(root_xml.into_bytes()),
        )];
        let mut by_owner = BTreeMap::from([(configuration, 0)]);
        for (kind, id, relative) in top.into_iter().chain(
            owned
                .iter()
                .map(|node| (node.kind.to_owned(), node.id.clone(), node.path.clone())),
        ) {
            let tree = load(&id)?;
            let model = decode_object(&kind, &tree, &context)
                .with_context(|| format!("cannot decode stored {kind} {id}"))?;
            let xml = write_document(&model, &context.version);
            ensure!(
                by_owner.insert(id, files.len()).is_none(),
                "duplicate closed descriptor owner"
            );
            files.push((anchor.join(relative), Arc::new(xml.into_bytes())));
        }
        let compiler = DescriptorContext::with_closed_files(
            &anchor,
            &context.version,
            &files,
            stored_shape(&root)?,
        )?;
        Ok(Self {
            root,
            facts,
            compiler,
            export: context,
            files,
            secondary_ids,
            owned_descriptors: owned,
            by_owner,
        })
    }

    pub(super) fn descriptor(&self, id: &str) -> Result<&(PathBuf, Arc<Vec<u8>>)> {
        self.by_owner
            .get(id)
            .and_then(|index| self.files.get(*index))
            .context("owner is not present in complete descriptor graph")
    }

    /// All independently bound descriptor owners, including owned rows.
    /// Inline member reference identities remain inside their parent AST.
    pub(super) fn descriptor_ids(&self) -> impl Iterator<Item = &str> {
        self.by_owner.keys().map(String::as_str)
    }

    pub(super) fn exact_descriptor(
        &self,
        stored: &BTreeMap<String, &Vec<u8>>,
        kind: &str,
        id: &str,
    ) -> Result<Brace> {
        self.exact_descriptor_matching(stored, kind, id, |old, rebuilt| Ok(old == rebuilt))
    }

    pub(super) fn exact_descriptor_matching(
        &self,
        stored: &BTreeMap<String, &Vec<u8>>,
        kind: &str,
        id: &str,
        compare: impl FnOnce(&Brace, &Brace) -> Result<bool>,
    ) -> Result<Brace> {
        let tree = parse_row_strict(&inflate_complete_row(
            stored.get(id).context("closed descriptor row missing")?,
        )?)?;
        let (path, xml) = self.descriptor(id)?;
        let compiled = compile_descriptor(kind, path, xml, &self.compiler)?;
        ensure!(
            compare(&tree, &parse_row_strict(&compiled)?)?,
            "closed {kind} descriptor graph has unrepresented stored fields"
        );
        Ok(tree)
    }
}
