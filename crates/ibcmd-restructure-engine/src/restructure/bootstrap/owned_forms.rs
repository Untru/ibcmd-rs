//! Separately declared managed forms, bound to one checked physical owner.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict as parse_row,
    common::{FormServiceFacts, owned_form_envelope_for_owner, owned_form_service_facts_for},
    export::{ExportContext, owned_object_names},
    specialized_owned_form_references as specialty_roles,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    descriptor::{OwnedFormEnvelope, OwnedForms},
    service_cache::OwnedFormRole,
};

use crate::{
    restructure::{
        caches::{facts::ObjectFacts, members::Members, registry::initial_class},
        create::Created,
    },
    si::NewRecord,
};

pub(super) struct OwnedForm {
    pub owner: String,
    pub class: &'static str,
    pub facts: FormServiceFacts,
}

struct FormFamily {
    class: &'static str,
    envelope: OwnedFormEnvelope,
}

enum NameBinding<'a> {
    Declare(&'a mut BTreeSet<String>),
    Verify(&'a BTreeSet<String>),
}

#[derive(Default)]
pub(super) struct InitialOwnedForms {
    pub forms: Vec<OwnedForm>,
    names: BTreeSet<String>,
    identities: BTreeSet<String>,
    specialty_roles: BTreeMap<String, OwnedFormRole>,
}

impl InitialOwnedForms {
    pub fn bind_owner(
        &mut self,
        kind: &str,
        owner: &str,
        tree: &ibcmd_metadata_model::metadata_model::brace::Brace,
        staged: &BTreeMap<String, &Vec<u8>>,
        context: &mut ExportContext,
        declared: &mut BTreeSet<String>,
    ) -> Result<()> {
        let collection = super::existing_owned_forms::owned_form_members(kind, tree)?;
        if ibcmd_restructure::schema::owned_form_references::supported(kind) {
            self.bind_specialty_roles(kind, tree, &collection.identities)?;
        } else if !ibcmd_metadata_model::metadata_model::registers::owned_forms::supported(kind)
            && !collection.identities.is_empty()
            && !super::existing_owned_forms::form_reference_roles_supported(kind)
        {
            let facts = ObjectFacts::parse(kind, tree)?;
            let properties = facts.names().collect::<BTreeSet<_>>();
            for (property, _) in ibcmd_restructure::service_cache::OWNED_FORM_REFERENCES {
                if properties.contains(property) {
                    ensure!(
                        referenced_role(&facts, property)?.is_none(),
                        "unmeasured nonnil initial owner form reference"
                    );
                }
            }
        }
        self.bind_identities(
            owner,
            FormFamily {
                class: collection.class,
                envelope: owned_form_envelope_for_owner(kind)?,
            },
            collection.identities,
            staged,
            context,
            NameBinding::Declare(declared),
        )
    }

    pub fn bind_journal_owner(
        &mut self,
        owner: &str,
        tree: &ibcmd_metadata_model::metadata_model::brace::Brace,
        staged: &BTreeMap<String, &Vec<u8>>,
        context: &mut ExportContext,
        declared: &mut BTreeSet<String>,
    ) -> Result<()> {
        let ids = ibcmd_metadata_model::metadata_model::export::names::owned_objects_strict(tree)?
            .into_iter()
            .filter_map(|(kind, id)| {
                (kind == ibcmd_restructure::schema::document_journal_layout::FORM_KIND)
                    .then_some(id)
            })
            .collect::<Vec<_>>();
        self.bind_specialty_roles(
            ibcmd_restructure::schema::document_journal_layout::KIND,
            tree,
            &ids,
        )?;
        self.bind_identities(
            owner,
            FormFamily {
                class: ibcmd_restructure::schema::document_journal_layout::FORM_CLASS,
                envelope: OwnedFormEnvelope::Versioned,
            },
            ids,
            staged,
            context,
            NameBinding::Declare(declared),
        )
    }

    /// A nested EDS owner is reached through the already verified complete
    /// descriptor graph, not the root declaration list. Require the exact
    /// owner-specific raw collection class and use the same managed Form
    /// body/service binder as the other families.
    pub fn bind_eds_owners(
        &mut self,
        descriptors: &[super::owned_descriptors::OwnedDescriptor],
        staged: &BTreeMap<String, &Vec<u8>>,
        context: &mut ExportContext,
        declared: &BTreeSet<String>,
    ) -> Result<()> {
        use ibcmd_restructure::schema::external_data_source_child_layout as eds;
        let mut by_owner = BTreeMap::<&str, Vec<&super::owned_descriptors::OwnedDescriptor>>::new();
        for child in descriptors
            .iter()
            .filter(|entry| entry.kind == eds::FORM_KIND)
        {
            by_owner.entry(&child.owner).or_default().push(child);
        }
        for owner in descriptors
            .iter()
            .filter(|entry| super::nested_external_sources::is_child(entry.kind))
        {
            let Some(children) = by_owner.remove(owner.id.as_str()) else {
                continue;
            };
            let class = eds::forms_collection(owner.kind);
            ensure!(
                !class.is_empty() && children.iter().all(|entry| entry.class == class),
                "nested EDS Form declaration class differs from its owner"
            );
            self.bind_identities(
                &owner.id,
                FormFamily {
                    class,
                    envelope: owned_form_envelope_for_owner(owner.kind)?,
                },
                children.into_iter().map(|entry| entry.id.clone()).collect(),
                staged,
                context,
                NameBinding::Verify(declared),
            )?;
        }
        Ok(())
    }

    fn bind_specialty_roles(
        &mut self,
        kind: &str,
        tree: &ibcmd_metadata_model::metadata_model::brace::Brace,
        identities: &[String],
    ) -> Result<()> {
        for (id, role) in specialty_roles::roles(kind, tree, identities)? {
            ensure!(
                self.specialty_roles.insert(id, role).is_none(),
                "duplicate specialized Form role owner"
            );
        }
        Ok(())
    }

    fn bind_identities(
        &mut self,
        owner: &str,
        family: FormFamily,
        identities: Vec<String>,
        staged: &BTreeMap<String, &Vec<u8>>,
        context: &mut ExportContext,
        mut binding: NameBinding<'_>,
    ) -> Result<()> {
        let owner_name = context
            .names
            .name(owner)
            .context("owned form parent has no name")?
            .to_owned();
        for id in identities {
            match &mut binding {
                NameBinding::Declare(declared) => ensure!(
                    declared.insert(id.clone()),
                    "owned form {id} has more than one metadata owner"
                ),
                NameBinding::Verify(declared) => ensure!(
                    declared.contains(&id),
                    "nested Form {id} is not in the bound descriptor graph"
                ),
            }
            ensure!(
                self.identities.insert(id.clone()),
                "owned Form service identity has more than one owner"
            );
            let row = staged
                .get(&id)
                .with_context(|| format!("owner {owner} lists missing Form descriptor {id}"))?;
            let tree = parse_row(&inflate_complete_row(row)?)?;
            let mut facts = owned_form_service_facts_for(&tree, context, family.envelope)?;
            ensure!(
                facts.header.uuid.eq_ignore_ascii_case(&id),
                "owned Form descriptor identity differs from owner declaration"
            );
            ensure!(
                facts.is_managed,
                "initial ordinary owned Form generation is not implemented"
            );
            facts.header.uuid = id.clone();
            let names = owned_object_names("Form", &tree, &owner_name)?;
            ensure!(names.uuid == id, "owned Form names identity differs");
            ensure!(
                self.names.insert(names.full_name.to_lowercase()),
                "owned Form name is ambiguous"
            );
            match &binding {
                NameBinding::Declare(_) => context.names.add(&names),
                NameBinding::Verify(_) => ensure!(
                    context.names.name(&id) == Some(names.full_name.as_str()),
                    "nested Form name differs from its verified owner graph"
                ),
            }
            self.forms.push(OwnedForm {
                owner: owner.to_owned(),
                class: family.class,
                facts,
            });
        }
        Ok(())
    }

    pub fn records(
        &self,
        owner: &str,
        class: &str,
        classes: &mut Vec<String>,
    ) -> Result<Vec<NewRecord>> {
        self.forms
            .iter()
            .filter(|form| form.owner == owner && form.class == class)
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

    /// A separately planned physical owner whose only separate Form class
    /// has already been bound from its exact source descriptor (e.g. process
    /// or task) through `bind_owner`. Never invent a registry class from its
    /// name or assign a class shared by another family.
    pub fn records_for_parent(
        &self,
        owner: &str,
        classes: &mut Vec<String>,
    ) -> Result<Vec<NewRecord>> {
        let mut forms = self.forms.iter().filter(|form| form.owner == owner);
        let Some(first) = forms.next() else {
            return Ok(Vec::new());
        };
        ensure!(
            forms.all(|form| form.class == first.class),
            "multiple separately declared Form classes for one owner"
        );
        self.records(owner, first.class, classes)
    }

    /// The declaring class and ordered member IDs must be precisely the
    /// separately bound descriptor cohort. A family-specific initial owner
    /// may then consume this collection without hiding another raw member.
    pub fn verify_owner(
        &self,
        kind: &str,
        owner: &str,
        tree: &ibcmd_restructure::brace::Brace,
    ) -> Result<OwnedForms> {
        let declared = super::existing_owned_forms::owned_form_members(kind, tree)?;
        let accounted = self
            .forms
            .iter()
            .filter(|form| form.owner == owner)
            .map(|form| {
                ensure!(
                    form.class == declared.class,
                    "bound owner Form class differs"
                );
                Ok(form.facts.header.uuid.as_str())
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            declared.identities.iter().map(String::as_str).eq(accounted),
            "owner has unaccounted Form descriptors"
        );
        Ok(declared)
    }

    pub fn account_for_members(
        &self,
        kind: &str,
        owner: &str,
        tree: &ibcmd_restructure::brace::Brace,
        members: &mut Members,
    ) -> Result<()> {
        let declared = self.verify_owner(kind, owner, tree)?;
        if declared.identities.is_empty() {
            return Ok(());
        }
        let mut matched = 0;
        members.others.retain(|(class, count)| {
            if class == declared.class && *count == declared.identities.len() {
                matched += 1;
                false
            } else {
                true
            }
        });
        ensure!(
            matched == 1,
            "owner Form collection differs from bound descriptor census"
        );
        Ok(())
    }

    pub fn add_service<'a>(
        &self,
        service: &mut BTreeMap<&'static str, Vec<u8>>,
        owners: impl Iterator<Item = &'a ObjectFacts>,
    ) -> Result<()> {
        use crate::restructure::caches::help_props::HelpProps;
        use ibcmd_restructure::service_cache::{OWNED_FORM_REFERENCES, rows};
        let mut roles = self.specialty_roles.clone();
        for owner in owners {
            let properties = owner.names().collect::<BTreeSet<_>>();
            for (property, role) in OWNED_FORM_REFERENCES {
                if !properties.contains(property) {
                    continue;
                }
                let Some(id) = referenced_role(owner, property)? else {
                    continue;
                };
                ensure!(
                    self.forms
                        .iter()
                        .any(|form| form.owner == owner.uuid && form.facts.header.uuid == id),
                    "owner form reference has no admitted owned Form service plan"
                );
                roles.entry(id.to_owned()).or_insert(*role);
            }
        }
        let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
        for form in &self.forms {
            if let Some(role) = roles.get(&form.facts.header.uuid) {
                help.entries
                    .push(HelpProps::owned_form_entry(&form.facts.header.uuid, *role));
            }
        }
        service.insert(rows::HELP_PROPS, help.render());
        Ok(())
    }

    pub fn add_presentations(
        &self,
        service: &mut BTreeMap<&'static str, Vec<u8>>,
        collections: &[crate::restructure::caches::root::Collection],
    ) -> Result<()> {
        use crate::restructure::caches::{
            root::kind_of_class,
            synonyms::{OwnedPresentation, Synonyms},
        };
        use ibcmd_restructure::service_cache::rows;
        let presentations = self
            .forms
            .iter()
            .filter(|form| !form.facts.extended_presentation.is_empty())
            .map(|form| OwnedPresentation {
                owner: &form.owner,
                identity: &form.facts.header.uuid,
                pairs: &form.facts.extended_presentation,
            })
            .collect::<Vec<_>>();
        if !presentations.is_empty() {
            let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
            synonyms.add_initial_owned(
                "ExtendedPresentation",
                &presentations,
                collections,
                &kind_of_class,
            )?;
            service.insert(rows::SYNONYMS, synonyms.render());
        }
        Ok(())
    }

    /// The physical planner may consume Forms only after every declared
    /// descriptor/bundle has passed the common service-owner checks.
    pub fn complete<'a>(
        &'a self,
        staged: &BTreeMap<String, &Vec<u8>>,
        context: &ExportContext,
    ) -> Result<ConsumedForms<'a>> {
        let route = SourceAssetRegistry
            .route("Form", SourceAssetRole::FormModule)
            .context("owned Form bundle route is absent")?;
        for form in &self.forms {
            let name = format!("{}{}", form.facts.header.uuid, route.suffix());
            let body = staged.get(&name).with_context(|| {
                format!(
                    "owned Form {} has no declared bundle",
                    form.facts.header.uuid
                )
            })?;
            super::forms::validate_body(body, context)?;
        }
        Ok(ConsumedForms(self))
    }
}

pub(super) struct ConsumedForms<'a>(&'a InitialOwnedForms);
impl ConsumedForms<'_> {
    pub fn account_for_physical(&self, item: &mut Created) -> Result<()> {
        self.0
            .account_for_members(&item.facts.kind, &item.uuid, &item.row, &mut item.members)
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
