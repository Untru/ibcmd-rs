//! Separately stored Form descriptors and their verified managed bundles.
use crate::{
    restructure::{
        caches::members::Members,
        caches::{
            facts::ObjectFacts,
            help_props::{Entry, HelpProps},
            registry::initial_class,
        },
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::CommonFormServiceFacts,
    compile_descriptor,
    export::{ExportContext, decode_object, owned_object_names, write_document},
};
use ibcmd_restructure::service_cache::FORM_KIND;
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    configuration_service::inflate_complete_row,
    descriptor::InitialForms,
};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

struct OwnedForm {
    class: &'static str,
    facts: CommonFormServiceFacts,
    xml: Arc<Vec<u8>>,
    tree: Brace,
}

#[derive(Default)]
pub(super) struct InitialOwnedForms {
    forms: Vec<OwnedForm>,
    by_owner: BTreeMap<String, std::ops::Range<usize>>,
}

impl InitialOwnedForms {
    pub fn is_empty(&self) -> bool {
        self.forms.is_empty()
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.forms
            .iter()
            .map(|form| form.facts.header.uuid.as_str())
    }

    fn of_owner(&self, owner: &str) -> &[OwnedForm] {
        self.by_owner
            .get(owner)
            .map_or(&[], |range| &self.forms[range.clone()])
    }

    /// Compare the independent ownership census with the exact ordered
    /// collection already bound to this owner. A Template or other member
    /// cannot substitute for a Form with the same metadata identity.
    pub fn matches_collection(&self, owner: &str, tree: &Brace) -> Result<bool> {
        use ibcmd_metadata_model::metadata_model::export::names::owned_objects_with_classes_strict;
        let declared = owned_objects_with_classes_strict(tree)?;
        Ok(declared
            .iter()
            .map(|(class, kind, id)| (*class, *kind, id.as_str()))
            .eq(self
                .of_owner(owner)
                .iter()
                .map(|form| (form.class, FORM_KIND, form.facts.header.uuid.as_str()))))
    }

    pub fn bind_owner(
        &mut self,
        owner: &str,
        full_name: &str,
        collection: InitialForms,
        legacy_catalog: bool,
        staged: &BTreeMap<String, &Vec<u8>>,
        context: &mut ExportContext,
    ) -> Result<()> {
        let start = self.forms.len();
        for id in collection.ids {
            let row = staged.get(&id).context("missing owned Form descriptor")?;
            let tree = parse_row_strict(&inflate_complete_row(row)?)?;
            let names = owned_object_names(FORM_KIND, &tree, full_name)?;
            let model = decode_object(FORM_KIND, &tree, context)?;
            let xml = Arc::new(write_document(&model, &context.version).into_bytes());
            let mut facts = super::forms::decode(&xml)?;
            for (_, text) in &mut facts.header.synonym {
                *text = ibcmd_metadata_model::metadata_model::native_text(text);
            }
            ensure!(
                names.uuid == id && facts.header.uuid == id,
                "owned Form identity differs from declaration"
            );
            ensure!(
                ibcmd_1c_text::is_source_path_segment(&facts.header.name),
                "unrepresentable Form name"
            );
            ensure!(
                facts.is_managed || (legacy_catalog && !facts.include_help_in_contents),
                "nested metadata outside declared inline first-application scope: ordinary owned Form publication is unmeasured"
            );
            context.names.add(&names);
            self.forms.push(OwnedForm {
                class: collection.class,
                facts,
                xml,
                tree,
            });
        }
        ensure!(
            self.by_owner
                .insert(owner.to_owned(), start..self.forms.len())
                .is_none(),
            "repeated form owner"
        );
        Ok(())
    }

    pub fn append_sources(
        &self,
        owner: &str,
        parent: &std::path::Path,
        files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
        paths: &mut BTreeMap<String, PathBuf>,
    ) {
        for form in self.of_owner(owner) {
            let path = parent
                .with_extension("")
                .join("Forms")
                .join(format!("{}.xml", form.facts.header.name));
            paths.insert(form.facts.header.uuid.clone(), path.clone());
            files.push((path, form.xml.clone()));
        }
    }

    /// A tolerant export alone can discard unknown fields. Require an exact
    /// projection against the same closed graph used for root descriptors.
    pub fn verify(
        &self,
        compiler: &DescriptorContext,
        staged: &BTreeMap<String, &Vec<u8>>,
        context: &ExportContext,
        paths: &BTreeMap<String, PathBuf>,
    ) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        let route = SourceAssetRegistry
            .route(FORM_KIND, SourceAssetRole::FormModule)
            .context("no owned Form body route")?;
        for form in &self.forms {
            let id = &form.facts.header.uuid;
            let path = paths
                .get(id)
                .context("owned form absent from descriptor graph")?;
            let bytes = compile_descriptor(FORM_KIND, path, &form.xml, compiler)?;
            ensure!(
                parse_row_strict(&bytes)? == form.tree,
                "unrepresented owned Form field or layout"
            );
            let key = format!("{id}{}", route.suffix());
            if form.facts.is_managed {
                let body = staged.get(&key).context("missing owned Form bundle")?;
                super::forms::validate_body(body, context)
                    .with_context(|| format!("invalid form bundle {key}"))?;
            } else {
                // Both Version8_1 witnesses carry a descriptor only. Keep
                // the managed bundle and ordinary binary layouts distinct.
                ensure!(
                    !staged.contains_key(&key),
                    "unmeasured ordinary Form body {key}"
                );
            }
        }
        Ok(())
    }
    pub fn records(&self, owner: &str, classes: &mut Vec<String>) -> Result<Vec<NewRecord>> {
        self.of_owner(owner)
            .iter()
            .map(|form| {
                Ok(NewRecord {
                    uuid: form.facts.header.uuid.clone(),
                    parent: owner.to_owned(),
                    kind: initial_class(classes, form.class)?,
                    name: form.facts.header.name.clone(),
                    synonyms: super::escaped_synonyms(form.facts.header.synonym.clone()),
                    flags: (u8::from(form.facts.include_help_in_contents), 0),
                })
            })
            .collect()
    }

    pub fn role_entries<'a>(
        &self,
        owners: impl Iterator<Item = &'a ObjectFacts>,
    ) -> Result<Vec<Entry>> {
        use ibcmd_restructure::service_cache::OWNED_FORM_REFERENCES;
        let mut roles = BTreeMap::new();
        for owner in owners {
            let names = owner.names().collect::<std::collections::BTreeSet<_>>();
            for (property, role) in OWNED_FORM_REFERENCES {
                if !names.contains(property) {
                    continue;
                }
                if let Some(id) = referenced_role(owner, property)? {
                    ensure!(
                        self.of_owner(&owner.uuid)
                            .iter()
                            .any(|f| f.facts.header.uuid == id && f.facts.is_managed),
                        "form reference has no admitted owner"
                    );
                    roles.entry(id).or_insert(*role);
                }
            }
        }
        Ok(self
            .ids()
            .filter_map(|id| {
                roles
                    .get(id)
                    .map(|role| HelpProps::owned_form_entry(id, *role))
            })
            .collect())
    }

    /// Only the verified first-publication graph consumes the exact Forms
    /// collection. The ordinary incremental create path stays unchanged.
    pub fn account_for_physical(&self, owner: &str, members: &mut Members) -> Result<()> {
        let forms = self.of_owner(owner);
        if let Some(first) = forms.first() {
            let before = members.others.len();
            members
                .others
                .retain(|(class, count)| class != first.class || *count != forms.len());
            ensure!(
                before == members.others.len() + 1,
                "missing or repeated physical form collection"
            );
        }
        Ok(())
    }
}

pub(super) fn referenced_role<'a>(
    facts: &'a ObjectFacts,
    property: &str,
) -> Result<Option<&'a str>> {
    let uuid = facts
        .slot(property)?
        .as_atom()
        .context("owner form reference is not an identity")?;
    if uuid == ibcmd_restructure::brace::NIL_UUID {
        Ok(None)
    } else {
        Ok(Some(uuid))
    }
}
