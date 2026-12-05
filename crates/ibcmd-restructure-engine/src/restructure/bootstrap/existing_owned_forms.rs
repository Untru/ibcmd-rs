//! Exact retained-parent managed Form publication. The owner descriptor graph,
//! complete raw body census, registry and both service cache preimages agree.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_metadata_model::metadata_model::{
    common::{
        FormServiceFacts, Header, owned_form_envelope_for_owner, owned_form_service_facts_for,
    },
    export::object_names,
    objects::{matches_native_task_projection, task_reserved_uuids},
    registers::{journal_owned_forms, journal_without_owned_forms, owned_forms as register_forms},
    root::export::{
        UnsignedConfigurationFooter, configuration_descriptor_footer, unsigned_configuration_footer,
    },
    simple::{
        FILTER_CRITERION_COMMAND_CLASS, FILTER_CRITERION_KIND, SETTINGS_STORAGE_KIND,
        filter_criterion_owned_members, filter_criterion_without_owned_forms,
        settings_storage_owned_members, settings_storage_without_owned_forms,
        specialized_form_owner,
    },
    specialized_owned_form_references as specialty_roles,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    configuration_service::{ConfigurationVersions, inflate_complete_row},
    descriptor::{
        Coll, OwnedForms, layout, owned_forms, owner_collections,
        validate_complete_member_collections,
    },
    schema::business_task_layout::TASK,
    schema::document_journal_layout::{COLUMN_CLASS as JOURNAL_COLUMN_CLASS, KIND as JOURNAL},
    service_cache::{
        FORM_KIND, NONPERSISTENT_FORM_REFERENCES, OWNED_FORM_REFERENCES, OwnedFormRole,
        REPORT_AUXILIARY_VARIANT_PROPERTY, REPORT_KIND, TYPE_DEPENDENCIES_PROPERTY,
        configuration_rows, rows,
    },
};

use super::{
    BootstrapProfile, ServiceRow,
    closed_descriptors::Graph,
    existing_owned_templates::{direct_members, validate_owned_registry_leaf},
    existing_root_registry::{owner_absent, owner_census, same_row, versions},
    forms::retained::{CommonFormCacheGraph, entry_map, presentation_map},
};
use crate::{
    restructure::{
        caches::{
            facts::ObjectFacts,
            help_props::{Entry, HelpProps},
            members::Members,
            slots::{RecordMap, owner_record},
            synonyms::{EXTENDED_PRESENTATION_PROPERTY, PROPERTY_SECTIONS, Synonyms},
        },
        names::deflate,
    },
    si::{self, RootLeafAddition, RootMember},
};

pub struct ExistingOwnedFormsInput<'a> {
    pub before: &'a BTreeMap<String, Vec<u8>>,
    pub effective: &'a BTreeMap<String, Vec<u8>>,
    pub registry: &'a [u8],
    pub help_props: &'a [u8],
    pub synonyms: &'a [u8],
    pub profile: BootstrapProfile,
}

#[derive(Debug)]
pub struct ExistingOwnedFormsProjection {
    pub registry: ServiceRow,
    pub caches: Vec<ServiceRow>,
    pub owner_descriptors: BTreeSet<String>,
    pub changed_forms: BTreeSet<String>,
    pub added_rows: BTreeSet<String>,
    pub removed_rows: BTreeSet<String>,
    pub new_bodies: BTreeSet<String>,
    pub changed_bodies: BTreeSet<String>,
    /// Only the measured unsigned Configuration descriptor stamp may move.
    pub root_footer_refresh: Option<String>,
    pub registration_free_node_ids: Option<BTreeSet<String>>,
}

fn exact_footer_refresh(old: &Brace, new: &Brace) -> bool {
    let (Some((before, prior)), Some((after, next))) = (
        configuration_descriptor_footer(old),
        configuration_descriptor_footer(new),
    ) else {
        return false;
    };
    before == after
        && prior != next
        && unsigned_configuration_footer(prior).is_some()
        && unsigned_configuration_footer(next) == Some(UnsignedConfigurationFooter::Stamped)
}

/// Cheap routing-only test of the same exact root descriptor stamp rule.
/// Selection is still followed by the complete source/registry proof.
pub fn owned_form_root_footer_refresh(old: &[u8], new: &[u8]) -> Result<bool> {
    Ok(exact_footer_refresh(
        &parse_row_strict(&inflate_complete_row(old)?)?,
        &parse_row_strict(&inflate_complete_row(new)?)?,
    ))
}

impl ExistingOwnedFormsProjection {
    pub fn retained_body_only(&self) -> bool {
        self.owner_descriptors.is_empty()
            && self.changed_forms.is_empty()
            && self.added_rows.is_empty()
            && self.removed_rows.is_empty()
            && !self.changed_bodies.is_empty()
    }
}

/// Typed owner layouts. The collection class is always derived from the
/// actual schema and raw parent, not the display family name of a Form.
pub fn owned_form_owner_supported(kind: &str) -> bool {
    eds_form_owner_supported(kind)
        || kind == JOURNAL
        || specialized_form_owner(kind)
        || register_forms::supported(kind)
        || layout(kind).is_some_and(|schema| {
            schema
                .collections
                .iter()
                .any(|(_, collection)| matches!(collection, Coll::Forms))
        })
}

fn eds_form_owner_supported(kind: &str) -> bool {
    use ibcmd_restructure::schema::external_data_source_child_layout as eds;
    matches!(kind, eds::TABLE_KIND | eds::CUBE_KIND)
}

pub(super) fn form_reference_roles_supported(kind: &str) -> bool {
    owned_form_owner_supported(kind)
        && !eds_form_owner_supported(kind)
        && kind != JOURNAL
        && !specialized_form_owner(kind)
        && !register_forms::supported(kind)
}

/// Exact declaring parent collection of the supported owner families; the
/// Journal's specialized row is not a generic reference descriptor.
pub fn owned_form_members(kind: &str, row: &Brace) -> Result<OwnedForms> {
    if eds_form_owner_supported(kind) {
        ibcmd_metadata_model::metadata_model::external_data_source_children::owned_form_members(
            kind, row,
        )
    } else if kind == JOURNAL {
        journal_owned_forms(row)
    } else if kind == SETTINGS_STORAGE_KIND {
        Ok(settings_storage_owned_members(row)?.forms)
    } else if kind == FILTER_CRITERION_KIND {
        Ok(filter_criterion_owned_members(row)?.forms)
    } else if register_forms::supported(kind) {
        Ok(register_forms::members(kind, row)?.forms)
    } else {
        owned_forms(kind, row)
    }
}

fn form_references(kind: &str) -> &'static [(&'static str, OwnedFormRole)] {
    if super::nonpersistent::admitted(kind) {
        NONPERSISTENT_FORM_REFERENCES
    } else {
        OWNED_FORM_REFERENCES
    }
}

/// Only schema-owned properties of the exact declaring family may select
/// the retained Form route; the planner still binds their UUID values.
pub fn owned_form_reference_property(kind: &str, property: &str) -> bool {
    ibcmd_restructure::schema::owned_form_references::measured_property(kind, property)
        || form_reference_roles_supported(kind)
            && (form_references(kind)
                .iter()
                .any(|(name, _)| *name == property)
                || (kind == REPORT_KIND && property == REPORT_AUXILIARY_VARIANT_PROPERTY))
}

pub fn owned_form_body_suffix() -> Result<&'static str> {
    SourceAssetRegistry
        .route(FORM_KIND, SourceAssetRole::FormModule)
        .context("owned Form bundle route missing")?
        .suffix()
        .strip_prefix('.')
        .context("owned Form bundle route has no physical suffix")
}

type Stored<'a> = BTreeMap<String, &'a Vec<u8>>;

fn owner_delta(kind: &str, before: &Brace, after: &Brace) -> Result<()> {
    if eds_form_owner_supported(kind) {
        use ibcmd_metadata_model::metadata_model::external_data_source_children::without_owned_forms;
        ensure!(
            without_owned_forms(kind, before)? == without_owned_forms(kind, after)?,
            "owned EDS Form transition changes an unrelated property or collection"
        );
        return Ok(());
    }
    if kind == JOURNAL {
        ensure!(
            specialty_roles::without_references(kind, &journal_without_owned_forms(before)?)?
                == specialty_roles::without_references(kind, &journal_without_owned_forms(after)?)?,
            "owned Journal Form transition changes an unrelated owner property or collection"
        );
        return Ok(());
    }
    if kind == SETTINGS_STORAGE_KIND {
        ensure!(
            specialty_roles::without_references(
                kind,
                &settings_storage_without_owned_forms(before)?
            )? == specialty_roles::without_references(
                kind,
                &settings_storage_without_owned_forms(after)?
            )?,
            "owned SettingsStorage Form transition changes an unrelated owner property or collection"
        );
        return Ok(());
    }
    if kind == FILTER_CRITERION_KIND {
        ensure!(
            specialty_roles::without_references(
                kind,
                &filter_criterion_without_owned_forms(before)?
            )? == specialty_roles::without_references(
                kind,
                &filter_criterion_without_owned_forms(after)?
            )?,
            "owned FilterCriterion Form transition changes an unrelated owner property or collection"
        );
        return Ok(());
    }
    if register_forms::supported(kind) {
        ensure!(
            specialty_roles::without_references(
                kind,
                &register_forms::without_forms(kind, before)?
            )? == specialty_roles::without_references(
                kind,
                &register_forms::without_forms(kind, after)?
            )?,
            "owned register Form transition changes an unrelated owner property or collection"
        );
        return Ok(());
    }
    for tree in [before, after] {
        validate_complete_member_collections(kind, tree)?;
    }
    let (old, old_tag) = owner_record(before)?;
    let (new, new_tag) = owner_record(after)?;
    ensure!(
        old_tag == new_tag && old.len() == new.len(),
        "owned Form transition changed the owner layout"
    );
    let schema = RecordMap::new(kind, old_tag)?;
    let refs = schema
        .names
        .iter()
        .filter_map(|(property, slot)| {
            owned_form_reference_property(kind, property).then_some(*slot)
        })
        .collect::<BTreeSet<_>>();
    ensure!(
        old.iter()
            .zip(new)
            .enumerate()
            .all(|(slot, (a, b))| refs.contains(&slot) || a == b),
        "owned Form transition changes an unrelated owner property"
    );
    let ordinary = |tree: &Brace| -> Result<Vec<(&'static str, Vec<Brace>)>> {
        Ok(owner_collections(kind, tree)?
            .into_iter()
            .filter(|(_, collection, _)| !matches!(collection, Coll::Forms))
            .map(|(class, _, values)| (class, values.to_vec()))
            .collect())
    };
    ensure!(
        ordinary(before)? == ordinary(after)?,
        "owned Form transition changes an unrelated member collection"
    );
    Ok(())
}

/// Source-overlay routing only: identify a named owner form reference change
/// in two complete typed descriptor records. Publication still proves the
/// whole owner, membership, body and service preimages independently.
pub fn owned_form_reference_changed(kind: &str, before: &Brace, after: &Brace) -> Result<bool> {
    if ibcmd_restructure::schema::owned_form_references::supported(kind) {
        return specialty_roles::references_changed(kind, before, after);
    }
    if !form_reference_roles_supported(kind) {
        return Ok(false);
    }
    let (old, old_tag) = owner_record(before)?;
    let (new, new_tag) = owner_record(after)?;
    if old_tag != new_tag || old.len() != new.len() {
        return Ok(false);
    }
    let schema = RecordMap::new(kind, old_tag)?;
    Ok(schema.names.iter().any(|(property, slot)| {
        owned_form_reference_property(kind, property) && old.get(*slot) != new.get(*slot)
    }))
}

struct Leaf {
    header: RootLeafAddition,
    facts: FormServiceFacts,
    physical: BTreeSet<String>,
    has_help: bool,
}

fn help_asset_name(id: &str) -> Result<String> {
    let route = SourceAssetRegistry
        .route(FORM_KIND, SourceAssetRole::Help)
        .context("owned Form Help route missing")?;
    Ok(format!("{id}{}", route.suffix()))
}

fn require_default_help_page(graph: &Graph, stored: &Stored<'_>, body: &[u8]) -> Result<()> {
    let identity = &graph.facts.default_language_uuid;
    let language_kind = ibcmd_restructure::service_cache::LANGUAGE_KIND;
    ensure!(
        graph
            .facts
            .children
            .iter()
            .any(|(kind, ids)| kind == language_kind && ids.contains(identity)),
        "owned Form Help default language is unbound"
    );
    graph.exact_descriptor(stored, language_kind, identity)?;
    let (header, language) = super::decoded_header(
        language_kind,
        stored
            .get(identity)
            .context("owned Form Help language descriptor missing")?,
        &graph.export,
    )?;
    ensure!(
        header.uuid == *identity,
        "owned Form Help language identity differs"
    );
    let language = language.context("owned Form Help language code missing")?;
    ensure!(
        ibcmd_compiler_families::compiler::families::assets::has_help_language_page(
            &inflate_complete_row(body)?,
            &language
        )?,
        "owned Form Help lacks the measured default-language page"
    );
    Ok(())
}

fn verify_leaf(
    graph: &Graph,
    stored: &Stored<'_>,
    versions: &ConfigurationVersions,
    kind: &str,
    owner: &str,
    class: &str,
    id: &str,
) -> Result<Leaf> {
    let binding = graph
        .owned_descriptors
        .iter()
        .find(|object| object.id == id)
        .context("owned Form is absent from closed descriptor graph")?;
    ensure!(
        binding.kind == FORM_KIND && binding.owner == owner && binding.class == class,
        "owned Form does not bind its exact declaring parent/class"
    );
    ensure!(
        !graph.secondary_ids.contains(id),
        "owned Form aliases a hidden descriptor identity"
    );
    let tree = graph.exact_descriptor(stored, FORM_KIND, id)?;
    let envelope = owned_form_envelope_for_owner(kind)?;
    let mut facts = owned_form_service_facts_for(&tree, &graph.export, envelope)?;
    ensure!(
        facts.header.uuid.eq_ignore_ascii_case(id) && facts.is_managed,
        "owned Form requires its complete managed descriptor"
    );
    facts.header.uuid = id.to_owned();
    let suffix = owned_form_body_suffix()?;
    let body = format!("{id}.{suffix}");
    let help = help_asset_name(id)?;
    let physical = owner_census(stored, id);
    ensure!(
        physical.contains(id)
            && physical == owner_census(&versions.entries, id)
            && physical
                .iter()
                .all(|name| name == id || name == &body || name == &help),
        "owned Form physical/version census differs or has an unmeasured auxiliary asset"
    );
    if let Some(bytes) = stored.get(&body) {
        super::forms::validate_body(bytes, &graph.export)
            .context("owned Form managed bundle is not complete")?;
    }
    let has_help = if let Some(bytes) = stored.get(&help) {
        require_default_help_page(graph, stored, bytes)?;
        true
    } else {
        false
    };
    Ok(Leaf {
        header: RootLeafAddition {
            member: RootMember {
                uuid: id.to_owned(),
                class: class.to_owned(),
            },
            name: facts.header.name.clone(),
            synonyms: super::escaped_synonyms(facts.header.synonym.clone()),
            flags: (u8::from(facts.include_help_in_contents), 0),
        },
        facts,
        physical,
        has_help,
    })
}

fn roles(
    facts: &ObjectFacts,
    leaves: &BTreeMap<String, Leaf>,
) -> Result<BTreeMap<String, OwnedFormRole>> {
    let properties = facts.names().collect::<BTreeSet<_>>();
    let mut roles = BTreeMap::new();
    for (property, role) in form_references(&facts.kind) {
        if properties.contains(property)
            && let Some(id) = super::owned_forms::referenced_role(facts, property)?
        {
            ensure!(
                form_reference_roles_supported(&facts.kind),
                "unmeasured nonnil owner form reference"
            );
            ensure!(
                leaves.contains_key(id),
                "owner form reference is outside its declared Form collection"
            );
            roles.entry(id.to_owned()).or_insert(*role);
        }
    }
    if facts.kind == REPORT_KIND
        && properties.contains(REPORT_AUXILIARY_VARIANT_PROPERTY)
        && let Some(id) =
            super::owned_forms::referenced_role(facts, REPORT_AUXILIARY_VARIANT_PROPERTY)?
    {
        ensure!(
            leaves.contains_key(id),
            "Report auxiliary variant reference is outside its declared Form collection"
        );
    }
    Ok(roles)
}

fn exact_owner(graph: &Graph, stored: &Stored<'_>, kind: &str, owner: &str) -> Result<Brace> {
    if kind == TASK {
        graph.exact_descriptor_matching(stored, kind, owner, matches_native_task_projection)
    } else {
        graph.exact_descriptor(stored, kind, owner)
    }
}

fn parent_members(
    graph: &Graph,
    kind: &str,
    owner: &str,
    tree: &Brace,
    forms: &OwnedForms,
) -> Result<Vec<RootMember>> {
    if eds_form_owner_supported(kind) {
        let (_, xml) = graph.descriptor(owner)?;
        let document = MetadataXml::parse(xml)?;
        let properties = document
            .object()?
            .child("Properties")
            .context("EDS owner properties missing")?;
        let descriptor = super::nested_external_sources::Descriptor::decode(
            kind,
            xml,
            Header::from_properties(owner, properties),
            &graph.compiler,
        )?;
        return descriptor.form_registry_members(&graph.owned_descriptors, forms);
    }
    if register_forms::supported(kind) {
        let names = object_names(kind, tree)?;
        let declared = register_forms::members(kind, tree)?;
        ensure!(
            names.uuid == owner
                && declared.forms.class == forms.class
                && declared.forms.identities == forms.identities,
            "register Form direct member census differs"
        );
        let mut records = Vec::new();
        let mut seen = BTreeSet::new();
        let mut inline_count = 0;
        for group in declared.direct {
            let ids = if let Some(ids) = group.identities {
                ids
            } else {
                let prefix = format!("{}.{}.", names.full_name, group.kind);
                let ids = names
                    .children
                    .iter()
                    .filter(|(path, _)| {
                        path.strip_prefix(&prefix)
                            .is_some_and(|short| !short.is_empty() && !short.contains('.'))
                    })
                    .map(|(_, uuid)| uuid.clone())
                    .collect::<Vec<_>>();
                inline_count += ids.len();
                ids
            };
            ensure!(
                ids.len() == group.count,
                "register direct member class/count differs"
            );
            for uuid in ids {
                ensure!(
                    seen.insert(uuid.clone()),
                    "duplicate register direct member identity"
                );
                records.push(RootMember {
                    uuid,
                    class: group.class.to_owned(),
                });
            }
        }
        ensure!(
            inline_count == names.children.len(),
            "unrepresented register inline child identity"
        );
        return Ok(records);
    }
    if kind == FILTER_CRITERION_KIND {
        let names = object_names(kind, tree)?;
        let declared = filter_criterion_owned_members(tree)?;
        let prefix = format!("{}.Command.", names.full_name);
        ensure!(
            names.uuid == owner
                && declared.forms.class == forms.class
                && declared.forms.identities == forms.identities
                && declares_direct_filter_commands(
                    &names.children,
                    &prefix,
                    declared.command_count
                ),
            "FilterCriterion direct member census differs"
        );
        return Ok(forms
            .identities
            .iter()
            .map(|uuid| RootMember {
                uuid: uuid.clone(),
                class: forms.class.to_owned(),
            })
            .chain(names.children.into_iter().map(|(_, uuid)| RootMember {
                uuid,
                class: FILTER_CRITERION_COMMAND_CLASS.to_owned(),
            }))
            .collect());
    }
    if kind == SETTINGS_STORAGE_KIND {
        ensure!(
            object_names(kind, tree)?.uuid == owner,
            "SettingsStorage direct member owner differs"
        );
        let declared = settings_storage_owned_members(tree)?;
        ensure!(
            declared.forms.class == forms.class && declared.forms.identities == forms.identities,
            "SettingsStorage declaring Form census differs"
        );
        return Ok(forms
            .identities
            .iter()
            .map(|uuid| RootMember {
                uuid: uuid.clone(),
                class: forms.class.to_owned(),
            })
            .chain(declared.templates.into_iter().map(|uuid| RootMember {
                uuid,
                class: ibcmd_restructure::descriptor::TEMPLATES.to_owned(),
            }))
            .collect());
    }
    if kind != JOURNAL {
        return direct_members(owner, kind, tree);
    }
    let (_, xml) = graph.descriptor(owner)?;
    let document = MetadataXml::parse(xml)?;
    let properties = document
        .object()?
        .child("Properties")
        .context("journal owner properties missing")?;
    let names = object_names(kind, tree)?;
    // Bind exactly the initial journal's registered document/column and
    // empty Form reference contract. Initial registry order is columns,
    // then separately bound Forms. No unmeasured child class is assigned
    // an invented position by looking only at the UUID suffix.
    let journal = super::document_journals::decode(
        xml,
        Header::from_properties(owner, properties),
        names,
        &graph.compiler,
    )?;
    let mut members = journal
        .column_ids()
        .map(|uuid| RootMember {
            uuid: uuid.to_owned(),
            class: JOURNAL_COLUMN_CLASS.to_owned(),
        })
        .collect::<Vec<_>>();
    members.extend(forms.identities.iter().map(|uuid| RootMember {
        uuid: uuid.clone(),
        class: forms.class.to_owned(),
    }));
    Ok(members)
}

fn declares_direct_filter_commands(names: &[(String, String)], prefix: &str, count: usize) -> bool {
    names.len() == count
        && names.iter().all(|(name, _)| {
            name.strip_prefix(prefix)
                .is_some_and(|short| !short.is_empty() && !short.contains('.'))
        })
        && names
            .iter()
            .map(|(_, id)| id)
            .collect::<BTreeSet<_>>()
            .len()
            == count
}

/// Reserved Task IDs are not carried by XML. Prove their complete closed
/// namespace before admitting a Task form change, including all retained
/// Task roots and the stored/version/registry census on each side.
fn task_reserved_namespace(
    graph: &Graph,
    stored: &Stored<'_>,
    versions: &ConfigurationVersions,
    registry: &[u8],
) -> Result<BTreeSet<String>> {
    let mut seen = BTreeSet::new();
    let registered = si::parse(registry)?;
    let registry_ids = registered
        .classes
        .iter()
        .map(String::as_str)
        .chain(registered.records.iter().map(|record| record.uuid.as_str()))
        .collect::<BTreeSet<_>>();
    for (kind, owners) in &graph.facts.children {
        if kind != TASK {
            continue;
        }
        for owner in owners {
            let tree = parse_row_strict(&inflate_complete_row(
                stored
                    .get(owner)
                    .context("Task reserved namespace owner missing")?,
            )?)?;
            for id in task_reserved_uuids(&tree)? {
                let id = id.to_string();
                ensure!(
                    seen.insert(id.clone())
                        && !graph.secondary_ids.contains(&id)
                        && !registry_ids.contains(id.as_str()),
                    "Task reserved UUID aliases a declared metadata identity or class"
                );
                owner_absent(stored, versions, &id)?;
            }
        }
    }
    Ok(seen)
}

#[derive(Clone)]
struct FormCacheFacts {
    role: Option<OwnedFormRole>,
    facts: FormServiceFacts,
    has_help: bool,
}

#[derive(Default)]
struct CacheFacts {
    forms: BTreeMap<String, FormCacheFacts>,
    nonpersistent_owners: BTreeMap<String, Entry>,
}

fn cache_values(
    leaves: &BTreeMap<String, Leaf>,
    roles: &BTreeMap<String, OwnedFormRole>,
) -> BTreeMap<String, FormCacheFacts> {
    leaves
        .iter()
        .map(|(id, leaf)| {
            (
                id.clone(),
                FormCacheFacts {
                    role: roles.get(id).copied(),
                    facts: leaf.facts.clone(),
                    has_help: leaf.has_help,
                },
            )
        })
        .collect()
}

fn defined_type_ids(graph: &Graph, stored: &Stored<'_>) -> Result<BTreeMap<uuid::Uuid, String>> {
    use super::generated_types::{Family, decode};
    let mut result = BTreeMap::new();
    for (kind, ids) in &graph.facts.children {
        if Family::of_kind(kind) != Some(Family::Defined) {
            continue;
        }
        for id in ids {
            let descriptor = graph.exact_descriptor(stored, kind, id)?;
            let generated = decode(Family::Defined, object_names(kind, &descriptor)?)?;
            let type_id = generated.slot.type_id;
            ensure!(
                result
                    .insert(uuid::Uuid::parse_str(&type_id)?, type_id)
                    .is_none(),
                "duplicate declared type identity in Form owner dependency graph"
            );
        }
    }
    Ok(result)
}

fn project_caches(
    input: &ExistingOwnedFormsInput<'_>,
    old_graph: &Graph,
    new_graph: &Graph,
    old_registry: &[u8],
    new_registry: &[u8],
    old: &CacheFacts,
    new: &CacheFacts,
) -> Result<Vec<ServiceRow>> {
    let before_order = CommonFormCacheGraph::bind(old_graph, old_registry)?;
    let after_order = CommonFormCacheGraph::bind(new_graph, new_registry)?;
    let selected = old
        .forms
        .keys()
        .chain(new.forms.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    let old_help = HelpProps::parse(&inflate_complete_row(input.help_props)?)?;
    let original = entry_map(old_help.entries.clone())?;
    let mut values = original.clone();
    ensure!(
        old.nonpersistent_owners
            .keys()
            .eq(new.nonpersistent_owners.keys()),
        "nonpersistent Form owner HelpProps census changed"
    );
    for (id, before) in &old.nonpersistent_owners {
        let after = &new.nonpersistent_owners[id];
        let actual = values
            .get_mut(id)
            .context("retained nonpersistent owner missing HelpProps")?;
        ensure!(
            actual == before,
            "active nonpersistent owner HelpProps differs from descriptor"
        );
        *actual = after.clone();
    }
    for id in &selected {
        let entry = |forms: &BTreeMap<String, FormCacheFacts>| {
            forms
                .get(id)
                .and_then(|form| HelpProps::retained_owned_form_entry(id, form.role, form.has_help))
        };
        ensure!(
            values.remove(id) == entry(&old.forms),
            "active owned Form HelpProps role differs from its declaring owner's references"
        );
        if let Some(entry) = entry(&new.forms) {
            ensure!(
                values.insert(id.clone(), entry).is_none(),
                "duplicate effective owned Form role"
            );
        }
    }
    if values != original || !old.nonpersistent_owners.is_empty() {
        ensure!(
            before_order.order_help(original.clone())? == old_help,
            "active HelpProps ordering differs from source-bound native phases"
        );
    }
    let help = if values == original {
        input.help_props.to_vec()
    } else {
        deflate(&after_order.order_help(values)?.render())?
    };
    let plain = inflate_complete_row(input.synonyms)?;
    parse_row_strict(&plain)?;
    let prior = Synonyms::parse(&plain)?;
    ensure!(
        prior.sections.len() == PROPERTY_SECTIONS.len(),
        "unexpected presentation section census"
    );
    let mut synonyms = prior.clone();
    for &(property, index) in PROPERTY_SECTIONS {
        let section = prior
            .sections
            .get(index)
            .context("missing owned Form presentation section")?;
        let original = presentation_map(section)?;
        let mut values = original.clone();
        for id in &selected {
            let presentation = |forms: &BTreeMap<String, FormCacheFacts>| {
                forms
                    .get(id)
                    .filter(|form| {
                        property == EXTENDED_PRESENTATION_PROPERTY
                            && !form.facts.extended_presentation.is_empty()
                    })
                    .map(|form| Synonyms::value(&form.facts.extended_presentation))
            };
            ensure!(
                values.remove(id) == presentation(&old.forms),
                "active owned Form presentation differs from descriptor"
            );
            if let Some(value) = presentation(&new.forms) {
                ensure!(
                    values.insert(id.clone(), value).is_none(),
                    "duplicate effective owned Form presentation"
                );
            }
        }
        if values != original {
            ensure!(
                before_order.order_presentation(original)? == *section,
                "active presentation ordering differs from native phases"
            );
            synonyms.sections[index] = after_order.order_presentation(values)?;
        }
    }
    Ok(vec![
        ServiceRow {
            name: rows::HELP_PROPS.to_owned(),
            bytes: help,
        },
        ServiceRow {
            name: rows::SYNONYMS.to_owned(),
            bytes: if synonyms == prior {
                input.synonyms.to_vec()
            } else {
                deflate(&synonyms.render())?
            },
        },
    ])
}

pub fn project_existing_owned_forms(
    input: &ExistingOwnedFormsInput<'_>,
) -> Result<ExistingOwnedFormsProjection> {
    let old_graph = Graph::bind(input.before, input.profile)?;
    let new_graph = Graph::bind(input.effective, input.profile)?;
    let root_footer_refresh = exact_footer_refresh(&old_graph.root, &new_graph.root);
    ensure!(
        old_graph.root == new_graph.root || root_footer_refresh,
        "owned Form transition changes Configuration"
    );
    let old = super::normalized("active owned Form", input.before)?;
    let new = super::normalized("effective owned Form", input.effective)?;
    let old_versions = versions(&old)?;
    let new_versions = versions(&new)?;
    let mut changed = BTreeSet::new();
    for name in old
        .keys()
        .chain(new.keys().filter(|name| !old.contains_key(*name)))
    {
        if ![configuration_rows::VERSIONS, configuration_rows::DELETED].contains(&name.as_str())
            && !same_row(old.get(name), new.get(name))?
        {
            changed.insert(name.clone());
        }
    }
    let original_registry = inflate_complete_row(input.registry)?;
    let mut registry = original_registry.clone();
    let mut proof = ExistingOwnedFormsProjection {
        registry: ServiceRow {
            name: rows::REGISTRY.to_owned(),
            bytes: Vec::new(),
        },
        caches: Vec::new(),
        owner_descriptors: BTreeSet::new(),
        changed_forms: BTreeSet::new(),
        added_rows: BTreeSet::new(),
        removed_rows: BTreeSet::new(),
        new_bodies: BTreeSet::new(),
        changed_bodies: BTreeSet::new(),
        root_footer_refresh: root_footer_refresh.then(|| old_graph.facts.uuid.clone()),
        registration_free_node_ids: super::exchange_plans::registration_free_nodes(
            &old_graph, &old,
        )?,
    };
    if let Some(root) = &proof.root_footer_refresh {
        ensure!(
            changed.remove(root),
            "owned Form root footer changed without its descriptor row"
        );
    }
    let mut old_cache = CacheFacts::default();
    let mut new_cache = CacheFacts::default();
    let mut defined_types = None;
    let mut owner_cohorts = old_graph.facts.children.clone();
    let nested_after = new_graph
        .owned_descriptors
        .iter()
        .map(|entry| (entry.id.as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    for entry in old_graph
        .owned_descriptors
        .iter()
        .filter(|entry| eds_form_owner_supported(entry.kind))
    {
        let retained = nested_after
            .get(entry.id.as_str())
            .context("retained EDS Form owner is missing")?;
        ensure!(
            entry.kind == retained.kind
                && entry.class == retained.class
                && entry.owner == retained.owner
                && entry.path == retained.path,
            "retained EDS Form owner moved or changed its declaring identity"
        );
        owner_cohorts.push((entry.kind.to_owned(), vec![entry.id.clone()]));
    }
    for (kind, ids) in owner_cohorts
        .iter()
        .filter(|(kind, _)| owned_form_owner_supported(kind))
    {
        for owner in ids {
            let old_tree = parse_row_strict(&inflate_complete_row(
                old.get(owner).context("retained Form owner missing")?,
            )?)?;
            let new_tree = parse_row_strict(&inflate_complete_row(
                new.get(owner)
                    .context("effective retained Form owner missing")?,
            )?)?;
            let old_forms = owned_form_members(kind, &old_tree)?;
            let new_forms = owned_form_members(kind, &new_tree)?;
            ensure!(
                old_forms.class == new_forms.class,
                "owned Form declaring class changed"
            );
            let ids = old_forms
                .identities
                .iter()
                .chain(&new_forms.identities)
                .cloned()
                .collect::<BTreeSet<_>>();
            if !changed.iter().any(|name| {
                name == owner
                    || ids.contains(name.split_once('.').map_or(name.as_str(), |(id, _)| id))
            }) {
                continue;
            }
            ensure!(
                !ids.is_empty(),
                "Form owner selection has no declared managed forms"
            );
            ensure!(
                exact_owner(&old_graph, &old, kind, owner)? == old_tree
                    && exact_owner(&new_graph, &new, kind, owner)? == new_tree,
                "owned Form owner descriptor roundtrip differs"
            );
            owner_delta(kind, &old_tree, &new_tree)?;
            if changed.remove(owner) {
                proof.owner_descriptors.insert(owner.clone());
            }
            let prior = old_forms
                .identities
                .iter()
                .map(|id| {
                    Ok((
                        id.clone(),
                        verify_leaf(
                            &old_graph,
                            &old,
                            &old_versions,
                            kind,
                            owner,
                            old_forms.class,
                            id,
                        )?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?;
            let next = new_forms
                .identities
                .iter()
                .map(|id| {
                    Ok((
                        id.clone(),
                        verify_leaf(
                            &new_graph,
                            &new,
                            &new_versions,
                            kind,
                            owner,
                            new_forms.class,
                            id,
                        )?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?;
            let (old_roles, new_roles) =
                if ibcmd_restructure::schema::owned_form_references::supported(kind) {
                    (
                        specialty_roles::roles(kind, &old_tree, &old_forms.identities)?,
                        specialty_roles::roles(kind, &new_tree, &new_forms.identities)?,
                    )
                } else if specialized_form_owner(kind) || eds_form_owner_supported(kind) {
                    (BTreeMap::new(), BTreeMap::new())
                } else {
                    let old_facts = ObjectFacts::parse(kind, &old_tree)?;
                    let new_facts = ObjectFacts::parse(kind, &new_tree)?;
                    let old_roles = roles(&old_facts, &prior)?;
                    let new_roles = roles(&new_facts, &next)?;
                    if super::nonpersistent::admitted(kind) {
                        if defined_types.is_none() {
                            defined_types = Some(defined_type_ids(&old_graph, &old)?);
                        }
                        let declared = defined_types
                            .as_ref()
                            .context("missing declared types")?
                            .iter()
                            .map(|(id, name)| (*id, name.as_str()))
                            .collect();
                        // Both source owner records have identical non-Form member
                        // collections and type layouts. Derive their retained type
                        // property from that exact raw graph, not the cache itself.
                        let dependency = super::type_dependencies::member_owner_property(
                            &old_facts,
                            &Members::parse(kind, &old_tree)?,
                            &declared,
                        )?;
                        let owner_help = |facts: &ObjectFacts| -> Result<Entry> {
                            let mut entry = HelpProps::nonpersistent_entry(facts)?;
                            if let Some(value) = &dependency {
                                entry
                                    .props
                                    .push((TYPE_DEPENDENCIES_PROPERTY.to_owned(), value.clone()));
                            }
                            Ok(entry)
                        };
                        ensure!(
                            old_cache
                                .nonpersistent_owners
                                .insert(owner.clone(), owner_help(&old_facts)?)
                                .is_none()
                                && new_cache
                                    .nonpersistent_owners
                                    .insert(owner.clone(), owner_help(&new_facts)?)
                                    .is_none(),
                            "duplicate retained nonpersistent Form owner"
                        );
                    }
                    (old_roles, new_roles)
                };
            old_cache.forms.extend(cache_values(&prior, &old_roles));
            new_cache.forms.extend(cache_values(&next, &new_roles));
            let mut additions = Vec::new();
            let mut headers = Vec::new();
            let mut changed_flags = BTreeSet::new();
            for id in ids {
                ensure!(
                    !old_graph.secondary_ids.contains(&id)
                        && !new_graph.secondary_ids.contains(&id),
                    "owned Form aliases a hidden identity"
                );
                let before = prior.get(&id);
                let after = next.get(&id);
                if let Some(leaf) = before {
                    validate_owned_registry_leaf(&registry, owner, &leaf.header)?;
                } else {
                    owner_absent(&old, &old_versions, &id)?;
                }
                if after.is_none() {
                    owner_absent(&new, &new_versions, &id)?;
                }
                let empty = BTreeSet::new();
                let old_names = before.map_or(&empty, |leaf| &leaf.physical);
                let new_names = after.map_or(&empty, |leaf| &leaf.physical);
                if before.is_some_and(|leaf| leaf.has_help)
                    || after.is_some_and(|leaf| leaf.has_help)
                {
                    let help = help_asset_name(&id)?;
                    let version = old_versions
                        .entries
                        .get(&help)
                        .context("active owned Form Help version missing")?;
                    ensure!(
                        before.is_some_and(|leaf| leaf.has_help)
                            && after.is_some_and(|leaf| leaf.has_help)
                            && old.get(&help) == new.get(&help)
                            && new_versions.entries.get(&help) == Some(version)
                            && !uuid::Uuid::parse_str(version)?.is_nil(),
                        "owned Form Help composition requires the unchanged physical body and version"
                    );
                }
                proof
                    .added_rows
                    .extend(new_names.difference(old_names).cloned());
                proof
                    .removed_rows
                    .extend(old_names.difference(new_names).cloned());
                let body = format!("{id}.{}", owned_form_body_suffix()?);
                if !old_names.contains(&body) && new_names.contains(&body) {
                    proof.new_bodies.insert(body);
                } else if old_names.contains(&body)
                    && new_names.contains(&body)
                    && changed.contains(&body)
                {
                    proof.changed_bodies.insert(body);
                }
                if changed.remove(&id) {
                    proof.changed_forms.insert(id.clone());
                }
                for row in old_names.union(new_names) {
                    changed.remove(row);
                }
                match (before, after) {
                    (None, Some(leaf)) => additions.push(leaf.header.clone()),
                    (Some(a), Some(b)) if a.header != b.header => {
                        if a.header.flags != b.header.flags {
                            changed_flags.insert(id.clone());
                        }
                        headers.push((a.header.clone(), b.header.clone()));
                    }
                    _ => {}
                }
            }
            registry = si::edit_owned_leaf_headers_with_flags(
                &registry,
                &old_graph.facts.uuid,
                owner,
                &headers,
                &changed_flags,
            )?;
            registry = si::transition_owned_leaves(
                &registry,
                &old_graph.facts.uuid,
                owner,
                &parent_members(&old_graph, kind, owner, &old_tree, &old_forms)?,
                &parent_members(&new_graph, kind, owner, &new_tree, &new_forms)?,
                &additions,
            )?;
        }
    }
    ensure!(
        changed.is_empty(),
        "unrelated stored rows changed in owned Form transition: {changed:?}"
    );
    // An added Form in any other family must not alias a retained Task's
    // dormant identity. Bind the Task namespace even when that owner was
    // not selected for a descriptor or body change.
    if old_graph
        .facts
        .children
        .iter()
        .any(|(kind, ids)| kind == TASK && !ids.is_empty())
    {
        ensure!(
            task_reserved_namespace(&old_graph, &old, &old_versions, &original_registry)?
                == task_reserved_namespace(&new_graph, &new, &new_versions, &registry)?,
            "retained Task reserved UUID inventory changed"
        );
    }
    ensure!(
        !old_cache.forms.is_empty() || !new_cache.forms.is_empty(),
        "no owned Form transition selected"
    );
    proof.caches = project_caches(
        input,
        &old_graph,
        &new_graph,
        &original_registry,
        &registry,
        &old_cache,
        &new_cache,
    )?;
    proof.registry.bytes = if registry == original_registry {
        input.registry.to_vec()
    } else {
        deflate(&registry)?
    };
    Ok(proof)
}
