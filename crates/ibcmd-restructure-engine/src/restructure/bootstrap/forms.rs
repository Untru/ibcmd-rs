//! CommonForm service state and unchanged managed-form bundles.
use crate::restructure::caches::{
    help_props::HelpProps,
    order::iteration_order,
    root::{Collection, kind_of_class},
    synonyms::Synonyms,
};
use crate::si::NewRecord;
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    common::{CommonFormServiceFacts, common_form_service_facts},
    export::ExportContext,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row, schema::initial_cache_phases, service_cache::rows,
};
use std::collections::BTreeMap;
/// The closed registry verifier proves exact stored descriptor reconstruction.
pub fn decode(xml: &[u8]) -> Result<CommonFormServiceFacts> {
    let xml = MetadataXml::parse(xml)?;
    let object = xml.object()?;
    let properties = object
        .child("Properties")
        .context("CommonForm has no properties")?;
    let mut facts = common_form_service_facts(
        object.attr("uuid").context("CommonForm has no identity")?,
        properties,
    )?;
    facts.header = super::restore_projected_header(facts.header);
    facts.extended_presentation = super::restore_projected_localized(facts.extended_presentation);
    facts.explanation = super::restore_projected_localized(facts.explanation);
    Ok(facts)
}

pub(super) fn registry_flags(facts: &CommonFormServiceFacts) -> (u8, u8) {
    (
        u8::from(facts.include_help_in_contents),
        u8::from(facts.use_standard_commands),
    )
}

pub fn validate_body(blob: &[u8], context: &ExportContext) -> Result<()> {
    let plain = inflate_complete_row(blob)?;
    let text = std::str::from_utf8(&plain).context("managed-form bundle is not UTF-8")?;
    // Existing measured container reader; publication retains the exact bytes.
    let refs = ibcmd_1c_text::uuid_like_values(text)
        .into_iter()
        .filter_map(|uuid| {
            context
                .names
                .type_name(&uuid)
                .or_else(|| context.names.name(&uuid))
                .map(|name| (uuid, name.to_owned()))
        })
        .collect();
    ibcmd_form_body::FormBodyContainer::parse_complete(text, &refs)?;
    Ok(())
}
pub fn add(
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    forms: &[CommonFormServiceFacts],
    collections: &[Collection],
) -> Result<()> {
    let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
    for form in forms {
        help.entries.push(HelpProps::common_form_entry(
            &form.header.uuid,
            form.form_type,
        ));
        for (property, values) in [
            ("ExtendedPresentation", &form.extended_presentation),
            ("Explanation", &form.explanation),
        ] {
            if !values.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &form.header.uuid,
                    values,
                    collections,
                    &kind_of_class,
                )?;
            }
        }
    }
    service.insert(rows::HELP_PROPS, help.render());
    service.insert(rows::SYNONYMS, synonyms.render());
    Ok(())
}
/// Complete supported initial metadata walk, followed by the global entry.
pub(super) struct PropertyTraversal<'a> {
    pub records: &'a [NewRecord],
    pub classes: &'a [String],
    pub deferred_owned: &'a std::collections::BTreeSet<&'a str>,
    pub type_dependencies: &'a super::type_dependencies::Dependencies,
}
pub(super) fn order_properties(
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    traversal: PropertyTraversal<'_>,
) -> Result<()> {
    let PropertyTraversal {
        records,
        classes,
        deferred_owned,
        type_dependencies,
    } = traversal;
    let help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    let mut by_key = BTreeMap::new();
    for entry in help.entries {
        ensure!(
            by_key.insert(entry.key.clone(), entry).is_none(),
            "duplicate initial service-property key"
        );
    }
    let mut phases = BTreeMap::<_, Vec<_>>::new();
    // The entry is introduced by the first native property, not simply by
    // the owner's family. Keep registry preorder within each stable phase.
    for record in records {
        if let Some(entry) = by_key.remove(record.uuid.as_str()) {
            let class = classes
                .get(record.kind)
                .context("initial property owner has no declared registry class")?;
            let has_property = |property| entry.props.iter().any(|(key, _)| key == property);
            let phase = initial_cache_phases::help_phase(
                kind_of_class(class),
                has_property(initial_cache_phases::ENUM_QUICK_CHOICE_PROPERTY),
                has_property(initial_cache_phases::TASK_INVERSE_PROPERTY),
                deferred_owned.contains(record.uuid.as_str()),
            );
            phases.entry(phase).or_default().push(entry);
        }
    }
    let mut insertion = phases.into_values().flatten().collect::<Vec<_>>();
    ensure!(
        by_key
            .keys()
            .all(|key| key == ibcmd_restructure::brace::NIL_UUID),
        "initial property entry has no declared metadata owner"
    );
    let global = by_key
        .remove(ibcmd_restructure::brace::NIL_UUID)
        .context("initial globals missing")?;
    type_dependencies.append(&mut insertion, global)?;
    let order = iteration_order(insertion.iter().map(|entry| entry.key.as_str()))?
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut entries = insertion
        .into_iter()
        .map(|entry| (entry.key.clone(), entry))
        .collect::<BTreeMap<_, _>>();
    let ordered = order
        .into_iter()
        .map(|key| entries.remove(&key).expect("input key"))
        .collect();
    service.insert(rows::HELP_PROPS, HelpProps { entries: ordered }.render());
    Ok(())
}

pub(super) mod retained {
    //! Source-bound CommonForm property and presentation cache transitions.
    //!
    //! The initial cache builders establish the canonical insertion phases. The
    //! active caches must establish those same phases before membership can be
    //! changed; unrelated property values are carried through, not regenerated.
    use std::collections::{BTreeMap, BTreeSet};

    use anyhow::{Context, Result, ensure};
    use ibcmd_metadata_model::metadata_model::common::CommonFormServiceFacts;
    use ibcmd_restructure::{
        brace::{Brace, NIL_UUID, parse_row_strict},
        configuration_service::inflate_complete_row,
        schema::initial_cache_phases,
        service_cache::{self as protocol, COMMON_FORM_KIND, rows},
    };

    use super::super::{ServiceRow, closed_descriptors::Graph, forms, type_dependencies};
    use crate::{
        restructure::{
            caches::{
                help_props::{Entry, HelpProps},
                order::iteration_order,
                root::{Collection, collections, kind_of_class},
                synonyms::{PROPERTY_SECTIONS, Section, Synonyms, initial_insertion_order},
            },
            names::deflate,
        },
        si::{self, SiMain},
    };

    #[derive(Debug)]
    pub(in crate::restructure::bootstrap) struct CommonFormCacheGraph {
        root: String,
        collections: Vec<Collection>,
        registry: SiMain,
        forms: BTreeMap<String, CommonFormServiceFacts>,
        owned_forms: BTreeSet<String>,
    }

    impl CommonFormCacheGraph {
        pub(in crate::restructure::bootstrap) fn bind(
            graph: &Graph,
            registry: &[u8],
        ) -> Result<Self> {
            let registry = si::parse(registry)?;
            let mut forms = BTreeMap::new();
            for (kind, ids) in &graph.facts.children {
                if kind == COMMON_FORM_KIND {
                    for id in ids {
                        let (_, xml) = graph.descriptor(id)?;
                        let facts = forms::decode(xml)?;
                        ensure!(
                            facts.header.uuid == *id && forms.insert(id.clone(), facts).is_none(),
                            "invalid CommonForm cache descriptor identity"
                        );
                    }
                }
            }
            let all_owned_forms = graph
                .owned_descriptors
                .iter()
                .filter(|object| object.kind == protocol::FORM_KIND)
                .map(|object| (object.id.as_str(), (object.owner.as_str(), object.class)))
                .collect::<BTreeMap<_, _>>();
            let mut owned_forms = BTreeSet::new();
            let mut root_forms = BTreeSet::new();
            for record in &registry.records {
                let class = registry
                    .classes
                    .get(record.kind)
                    .context("form cache registry class missing")?;
                if kind_of_class(class) == Some(COMMON_FORM_KIND) {
                    ensure!(
                        record.parent == graph.facts.uuid
                            && forms.contains_key(&record.uuid)
                            && root_forms.insert(record.uuid.clone()),
                        "unbound CommonForm registry entry"
                    );
                }
                if let Some(&(owner, expected_class)) = all_owned_forms.get(record.uuid.as_str()) {
                    ensure!(
                        record.parent == owner
                            && class == expected_class
                            && owned_forms.insert(record.uuid.clone()),
                        "owned form cache registry parent or declaring class differs"
                    );
                }
            }
            ensure!(
                root_forms.len() == forms.len() && owned_forms.len() == all_owned_forms.len(),
                "form cache registry census differs from the complete descriptor graph"
            );
            Ok(Self {
                root: graph.facts.uuid.clone(),
                collections: collections(&graph.root),
                registry,
                forms,
                owned_forms,
            })
        }

        /// Reconstruct the complete ordinary insertion order using the same
        /// registry-order phases as first publication, followed by the exact
        /// dependency insertion sequence in the active global properties.
        pub(in crate::restructure::bootstrap) fn order_help(
            &self,
            mut values: BTreeMap<String, Entry>,
        ) -> Result<HelpProps> {
            let global = values
                .remove(NIL_UUID)
                .context("missing global HelpProps entry")?;
            let [(dependants_id, dependant_values), (uses_id, use_values)] =
                global.props.as_slice()
            else {
                anyhow::bail!("unrepresented global HelpProps property inventory");
            };
            ensure!(
                dependants_id == protocol::TYPE_DEPENDANTS_PROPERTY
                    && uses_id == protocol::TYPE_DEPENDENCIES_PROPERTY,
                "global HelpProps order differs"
            );
            let dependants = type_dependencies::global_property_ids(dependant_values)?;
            let uses = type_dependencies::global_property_ids(use_values)?;
            let use_ids = uses.iter().map(String::as_str).collect::<BTreeSet<_>>();
            let mut dependant_entries = Vec::new();
            for id in dependants {
                let entry = values
                    .remove(&id)
                    .context("missing HelpProps type-dependant key")?;
                let is_dependant_entry = matches!(entry.props.as_slice(), [(name, _)] if name == protocol::TYPE_DEPENDANTS_PROPERTY);
                ensure!(
                    is_dependant_entry,
                    "unexpected type-dependant property inventory"
                );
                dependant_entries.push(entry);
            }
            let mut phases = BTreeMap::<_, Vec<_>>::new();
            let mut ordinary_uses = BTreeSet::new();
            for record in &self.registry.records {
                let Some(entry) = values.get(&record.uuid) else {
                    continue;
                };
                // Dependency-only entries are introduced after the global entry.
                if matches!(entry.props.as_slice(), [(name, _)] if name == protocol::TYPE_DEPENDENCIES_PROPERTY)
                {
                    continue;
                }
                let entry = values
                    .remove(&record.uuid)
                    .context("missing ordinary HelpProps entry")?;
                let dependency_count = entry
                    .props
                    .iter()
                    .filter(|(key, _)| key == protocol::TYPE_DEPENDENCIES_PROPERTY)
                    .count();
                ensure!(
                    dependency_count == usize::from(use_ids.contains(record.uuid.as_str())),
                    "inconsistent HelpProps type-use owner census"
                );
                if dependency_count != 0 {
                    ensure!(
                        entry
                            .props
                            .last()
                            .is_some_and(|(key, _)| key == protocol::TYPE_DEPENDENCIES_PROPERTY),
                        "type-use property is not appended to its ordinary entry"
                    );
                    ordinary_uses.insert(record.uuid.as_str());
                }
                let has = |property| entry.props.iter().any(|(key, _)| key == property);
                let class = self
                    .registry
                    .classes
                    .get(record.kind)
                    .context("property owner class missing")?;
                let phase = initial_cache_phases::help_phase(
                    kind_of_class(class),
                    has(initial_cache_phases::ENUM_QUICK_CHOICE_PROPERTY),
                    has(initial_cache_phases::TASK_INVERSE_PROPERTY),
                    self.owned_forms.contains(&record.uuid),
                );
                phases.entry(phase).or_default().push(entry);
            }
            let mut insertion = phases.into_values().flatten().collect::<Vec<_>>();
            insertion.extend(dependant_entries);
            insertion.push(global);
            for id in uses {
                if ordinary_uses.contains(id.as_str()) {
                    continue;
                }
                let entry = values
                    .remove(&id)
                    .context("missing HelpProps type-use key")?;
                let is_use_entry = matches!(entry.props.as_slice(), [(name, _)] if name == protocol::TYPE_DEPENDENCIES_PROPERTY);
                ensure!(is_use_entry, "unexpected type-use property inventory");
                insertion.push(entry);
            }
            ensure!(
                values.is_empty(),
                "unrepresented property owner in HelpProps cache"
            );
            let order = iteration_order(insertion.iter().map(|entry| entry.key.as_str()))?
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let mut by_key = entry_map(insertion)?;
            let entries = order
                .into_iter()
                .map(|key| by_key.remove(&key).context("ordered property key missing"))
                .collect::<Result<Vec<_>>>()?;
            Ok(HelpProps { entries })
        }

        pub(in crate::restructure::bootstrap) fn order_presentation(
            &self,
            mut values: BTreeMap<String, Brace>,
        ) -> Result<Section> {
            let root_members = self
                .collections
                .iter()
                .flat_map(|group| &group.objects)
                .collect::<BTreeSet<_>>();
            let keys = values.keys().cloned().collect::<BTreeSet<_>>();
            let mut root_keys = keys
                .iter()
                .filter(|key| root_members.contains(key))
                .cloned()
                .collect::<BTreeSet<_>>();
            let mut owner_keys = root_keys.clone();
            let mut children = BTreeMap::<String, Vec<String>>::new();
            for record in &self.registry.records {
                if self.owned_forms.contains(&record.uuid) && keys.contains(&record.uuid) {
                    ensure!(
                        root_members.contains(&record.parent) && record.parent != self.root,
                        "unrepresented owned presentation parent"
                    );
                    owner_keys.insert(record.parent.clone());
                    children
                        .entry(record.parent.clone())
                        .or_default()
                        .push(record.uuid.clone());
                }
            }
            let mut insertion = Vec::new();
            for owner in initial_insertion_order(&owner_keys, &self.collections, &kind_of_class)? {
                if root_keys.remove(owner) {
                    insertion.push(owner.to_owned());
                }
                if let Some(forms) = children.remove(owner) {
                    insertion.extend(forms);
                }
            }
            ensure!(
                root_keys.is_empty() && children.is_empty() && insertion.len() == values.len(),
                "unrepresented presentation cache key"
            );
            let entries = iteration_order(insertion.iter().map(String::as_str))?
                .into_iter()
                .map(|key| {
                    Ok((
                        key.to_owned(),
                        values
                            .remove(key)
                            .context("ordered presentation key missing")?,
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Section { entries })
        }
    }

    pub(in crate::restructure::bootstrap) fn entry_map(
        entries: Vec<Entry>,
    ) -> Result<BTreeMap<String, Entry>> {
        let mut values = BTreeMap::new();
        for entry in entries {
            let mut properties = BTreeSet::new();
            ensure!(
                entry.props.iter().all(|(key, _)| properties.insert(key)),
                "duplicate HelpProps property"
            );
            ensure!(
                values.insert(entry.key.clone(), entry).is_none(),
                "duplicate HelpProps key"
            );
        }
        Ok(values)
    }

    pub(in crate::restructure::bootstrap) fn presentation_map(
        section: &Section,
    ) -> Result<BTreeMap<String, Brace>> {
        let mut values = BTreeMap::new();
        for (key, value) in &section.entries {
            ensure!(
                values.insert(key.clone(), value.clone()).is_none(),
                "duplicate presentation cache key"
            );
        }
        Ok(values)
    }

    #[derive(Debug)]
    pub(in crate::restructure::bootstrap) struct CommonFormCacheTransition {
        pub before: CommonFormCacheGraph,
        pub after: CommonFormCacheGraph,
        pub changed: BTreeSet<String>,
    }

    impl CommonFormCacheTransition {
        pub(in crate::restructure::bootstrap) fn plan(
            &self,
            help: &[u8],
            synonyms: &[u8],
        ) -> Result<Vec<ServiceRow>> {
            ensure!(
                !self.changed.is_empty(),
                "empty CommonForm service transition"
            );
            let old_help = HelpProps::parse(&inflate_complete_row(help)?)?;
            let before_values = entry_map(old_help.entries.clone())?;
            let mut values = before_values.clone();
            for id in &self.changed {
                let prior = self
                    .before
                    .forms
                    .get(id)
                    .map(|form| HelpProps::common_form_entry(id, form.form_type));
                ensure!(
                    values.remove(id) == prior,
                    "active CommonForm HelpProps entry differs from descriptor"
                );
                if let Some(form) = self.after.forms.get(id) {
                    ensure!(
                        values
                            .insert(id.clone(), HelpProps::common_form_entry(id, form.form_type))
                            .is_none(),
                        "duplicate effective CommonForm HelpProps entry"
                    );
                }
            }
            let new_help = if values == before_values {
                // No derived property changes, so even a retained historical
                // cache order must remain untouched.
                old_help.clone()
            } else {
                ensure!(
                    self.before.order_help(before_values)? == old_help,
                    "active HelpProps ordering differs from source-bound native phases"
                );
                self.after.order_help(values)?
            };
            let old_syn_bytes = inflate_complete_row(synonyms)?;
            parse_row_strict(&old_syn_bytes)?;
            let old_syn = Synonyms::parse(&old_syn_bytes)?;
            ensure!(
                old_syn.sections.len() == PROPERTY_SECTIONS.len(),
                "unexpected presentation section count"
            );
            let mut new_syn = old_syn.clone();
            type Presentation = fn(&CommonFormServiceFacts) -> &[(String, String)];
            let presentations: [(&str, Presentation); 2] = [
                ("ExtendedPresentation", |f| &f.extended_presentation),
                ("Explanation", |f| &f.explanation),
            ];
            for &(property, index) in PROPERTY_SECTIONS {
                if presentations.iter().any(|(name, _)| *name == property) {
                    continue;
                }
                let section = old_syn
                    .sections
                    .get(index)
                    .context("missing unrelated presentation section")?;
                ensure!(
                    section
                        .entries
                        .iter()
                        .all(|(id, _)| !self.changed.contains(id)),
                    "active CommonForm has a key in an inapplicable presentation section"
                );
            }
            for (property, value) in presentations {
                let &(_, index) = PROPERTY_SECTIONS
                    .iter()
                    .find(|(name, _)| *name == property)
                    .context("missing CommonForm presentation route")?;
                let old_section = old_syn
                    .sections
                    .get(index)
                    .context("missing presentation section")?;
                let before_values = presentation_map(old_section)?;
                let mut values = before_values.clone();
                for id in &self.changed {
                    let prior = self
                        .before
                        .forms
                        .get(id)
                        .map(value)
                        .filter(|pairs| !pairs.is_empty())
                        .map(Synonyms::value);
                    ensure!(
                        values.remove(id) == prior,
                        "active CommonForm presentation differs from descriptor"
                    );
                    if let Some(pairs) = self
                        .after
                        .forms
                        .get(id)
                        .map(value)
                        .filter(|pairs| !pairs.is_empty())
                    {
                        ensure!(
                            values.insert(id.clone(), Synonyms::value(pairs)).is_none(),
                            "duplicate effective CommonForm presentation"
                        );
                    }
                }
                if values != before_values {
                    ensure!(
                        self.before.order_presentation(before_values)? == *old_section,
                        "active presentation ordering differs from source-bound native phases"
                    );
                    *new_syn
                        .sections
                        .get_mut(index)
                        .context("missing effective presentation section")? =
                        self.after.order_presentation(values)?;
                }
            }
            Ok(vec![
                ServiceRow {
                    name: rows::HELP_PROPS.to_owned(),
                    bytes: if old_help == new_help {
                        help.to_vec()
                    } else {
                        deflate(&new_help.render())?
                    },
                },
                ServiceRow {
                    name: rows::SYNONYMS.to_owned(),
                    bytes: if old_syn == new_syn {
                        synonyms.to_vec()
                    } else {
                        deflate(&new_syn.render())?
                    },
                },
            ])
        }
    }
}
