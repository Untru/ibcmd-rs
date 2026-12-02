//! Initial filter criteria and their bound physical member mappings.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, Localized},
    export::ObjectNames,
    native_text,
    types::{object_uuid, type_pattern},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, serialize_row},
    service_cache::{CACHE_0B698DCD, TYPE_SET_ORDER, filter_service_cache as layout},
};
use uuid::Uuid;

use crate::restructure::caches::{
    members::Member,
    names_tables::{Entry as NameEntry, NamesTables},
    order::iteration_order,
    root::{Collection, kind_of_class},
    synonyms::Synonyms,
    type_index::{Entry as TypeEntry, Section, TypeSlot},
};
use crate::restructure::create::Created;

pub(super) struct Filter {
    pub owner: String,
    name: String,
    pub slots: Vec<TypeSlot>,
    pub use_standard_commands: bool,
    pattern: Brace,
    content: Vec<String>,
    presentations: Vec<(&'static str, Localized)>,
}

/// An explicitly referenced attribute of a physical owner. The member's
/// pattern is retained independently of the filter's own pattern.
struct BoundMember<'a> {
    owner: &'a str,
    section: Option<&'a str>,
    member: &'a Member,
}

pub(super) struct ContentPlan<'a> {
    /// Shared physical consequence; one additional index per member at most.
    pub indexes: BTreeSet<String>,
    /// Per-criterion mappings, in the physical descriptor traversal order.
    records: BTreeMap<String, Vec<BoundMember<'a>>>,
}

pub(super) fn bind_content<'a>(
    filters: &[Filter],
    created: &'a [Created],
) -> Result<ContentPlan<'a>> {
    let mut requested = BTreeMap::<&str, Vec<&Filter>>::new();
    for filter in filters {
        let mut unique = BTreeSet::new();
        for id in &filter.content {
            ensure!(
                unique.insert(id.as_str()),
                "duplicated filter content member {id}"
            );
            requested.entry(id.as_str()).or_default().push(filter);
        }
    }
    let mut plan = ContentPlan {
        indexes: BTreeSet::new(),
        records: BTreeMap::new(),
    };
    for item in created {
        let members = item
            .members
            .attributes
            .iter()
            .map(|member| (None, member))
            .chain(item.members.sections.iter().flat_map(|section| {
                section
                    .attributes
                    .iter()
                    .map(move |member| (Some(section.uuid.as_str()), member))
            }));
        for (section, member) in members {
            let Some(criteria) = requested.get(member.uuid.as_str()) else {
                continue;
            };
            ensure!(
                plan.indexes.insert(member.uuid.clone()),
                "ambiguous filter content member {}",
                member.uuid
            );
            for filter in criteria {
                ensure!(
                    patterns_overlap(&filter.pattern, &member.pattern)?,
                    "filter {} has incompatible type for member {}",
                    filter.owner,
                    member.uuid
                );
                plan.records
                    .entry(filter.owner.clone())
                    .or_default()
                    .push(BoundMember {
                        owner: item.uuid.as_str(),
                        section,
                        member,
                    });
            }
        }
    }
    ensure!(
        requested.keys().all(|id| plan.indexes.contains(*id)),
        "filter content requires a represented physical attribute"
    );
    Ok(plan)
}

fn patterns_overlap(filter: &Brace, member: &Brace) -> Result<bool> {
    let (filter_tag, selected) = filter
        .as_list()
        .and_then(|items| items.split_first())
        .context("filter type pattern")?;
    let (member_tag, actual) = member
        .as_list()
        .and_then(|items| items.split_first())
        .context("member type pattern")?;
    ensure!(
        filter_tag == &Brace::str("Pattern") && member_tag == filter_tag,
        "unrepresented filter/member pattern envelope"
    );
    Ok(selected.iter().any(|pattern| actual.contains(pattern)))
}

pub(super) fn decode(
    xml: &[u8],
    header: &Header,
    names: ObjectNames,
    context: &DescriptorContext,
) -> Result<Filter> {
    ensure!(
        names.children.is_empty() && names.type_definition.is_none(),
        "filter criterion has unrepresented children or type definition"
    );
    ensure!(
        names.uuid == header.uuid,
        "filter criterion identity differs from the descriptor"
    );
    let [manager, list] = names.types.as_slice() else {
        anyhow::bail!("filter criterion requires its Manager and List type identities")
    };
    let mut slots = Vec::new();
    slots.try_reserve_exact(names.types.len())?;
    let mut identities = BTreeSet::new();
    for (generated, category, index) in [
        (manager, layout::MANAGER_CATEGORY, layout::MANAGER_SLOT),
        (list, layout::LIST_CATEGORY, layout::LIST_SLOT),
    ] {
        ensure!(
            generated.category == category,
            "filter criterion has an unrepresented generated type category"
        );
        for id in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(id),
                "invalid filter generated type UUID spelling"
            );
            let uuid = Uuid::parse_str(id)?;
            ensure!(
                !uuid.is_nil()
                    && identities.insert(uuid)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(id)),
                "filter generated identity is nil, aliased or reserved"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index,
        });
    }
    let document = MetadataXml::parse(xml)?;
    let props = document
        .object()?
        .child("Properties")
        .context("filter criterion properties")?;
    let content_node = props.child("Content").context("filter criterion content")?;
    let mut content = Vec::new();
    content.try_reserve_exact(content_node.children.len())?;
    for item in content_node.children_named("Item") {
        let id = object_uuid(item.text.trim(), context)?;
        ensure!(
            crate::text::is_uuid_text(&id) && !Uuid::parse_str(&id)?.is_nil(),
            "invalid filter content member identity"
        );
        content.push(id.to_ascii_lowercase());
    }
    ensure!(
        content.len() == content_node.children.len(),
        "unrepresented filter content item"
    );
    ensure!(
        ["DefaultForm", "AuxiliaryForm"].iter().all(|property| props
            .child_text(property)
            .is_some_and(|text| text.is_empty())),
        "filter criterion has an unrepresented form reference"
    );
    let use_standard_commands = match props.child_text("UseStandardCommands") {
        Some("true") => true,
        Some("false") => false,
        _ => anyhow::bail!("invalid filter criterion UseStandardCommands"),
    };
    let type_el = props.child("Type");
    if let Some(pattern) = type_el {
        for explicit in pattern.children_named("TypeId") {
            ensure!(
                crate::text::is_uuid_text(explicit.text.trim()),
                "invalid filter pattern UUID spelling"
            );
            Uuid::parse_str(explicit.text.trim())?;
        }
    }
    let pattern = type_pattern(type_el, context)?;
    let presentations = layout::PRESENTATIONS
        .iter()
        .map(|property| {
            (
                *property,
                props
                    .child(property)
                    .map(|el| {
                        el.localized()
                            .into_iter()
                            .map(|(lang, text)| (lang, native_text(&text)))
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        })
        .collect();
    Ok(Filter {
        owner: header.uuid.clone(),
        name: header.name.clone(),
        slots,
        use_standard_commands,
        pattern,
        content,
        presentations,
    })
}

/// The filter header records and patterns are root-order sequences. The
/// virtual names are in the same order; TypeIndex and presentations use
/// the normal native hash iteration order.
pub(super) fn append(
    filters: &[Filter],
    content: &ContentPlan<'_>,
    root: &[Collection],
    sections: &mut Vec<Section>,
    names: &mut NamesTables,
    synonyms: &mut Synonyms,
    service: &mut BTreeMap<&'static str, Vec<u8>>,
) -> Result<()> {
    if filters.is_empty() {
        return Ok(());
    }
    let mut collections = root
        .iter()
        .filter(|c| kind_of_class(&c.class) == Some(layout::KIND));
    let collection = collections
        .next()
        .context("filter criterion has no root collection")?;
    ensure!(
        collections.next().is_none() && collection.objects.len() == filters.len(),
        "unrepresented filter root inventory"
    );
    let by_owner = filters
        .iter()
        .map(|filter| (filter.owner.as_str(), filter))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        by_owner.len() == filters.len(),
        "duplicated filter criterion owner"
    );
    let count = i64::try_from(filters.len()).context("filter criterion count overflow")?;
    let mut items = vec![Brace::num(count)];
    // Each criterion contributes its three header tokens and final pattern;
    // each member contributes one hash key and five mapping tokens.
    let slots = filters
        .iter()
        .try_fold(0usize, |total, filter| {
            total
                .checked_add(4)?
                .checked_add(filter.content.len().checked_mul(6)?)
        })
        .context("filter cache length overflow")?;
    items.try_reserve_exact(slots)?;
    names.entries.try_reserve_exact(filters.len())?;
    for owner in &collection.objects {
        let filter = by_owner
            .get(owner.as_str())
            .context("root filter has no verified descriptor")?;
        let records = content
            .records
            .get(owner)
            .map(Vec::as_slice)
            .unwrap_or_default();
        ensure!(
            records.len() == filter.content.len(),
            "incomplete filter content mapping"
        );
        let member_count =
            i64::try_from(filter.content.len()).context("filter member count overflow")?;
        items.push(Brace::atom(owner));
        items.push(Brace::num(member_count));
        items.extend(
            iteration_order(filter.content.iter().map(String::as_str))?
                .into_iter()
                .map(Brace::atom),
        );
        items.push(Brace::num(member_count));
        for record in records {
            let mut section_ref = vec![Brace::num(layout::MEMBER_REFERENCE_TAG)];
            if let Some(section) = record.section {
                section_ref.push(Brace::atom(section));
            }
            items.extend([
                Brace::atom(record.owner),
                Brace::num(layout::MEMBER_MAPPING_COUNT),
                Brace::List(vec![
                    Brace::num(layout::MEMBER_REFERENCE_TAG),
                    Brace::atom(&record.member.uuid),
                ]),
                Brace::List(section_ref),
                record.member.pattern.clone(),
            ]);
        }
        names.entries.push(NameEntry {
            name: format!("{}.{}", layout::KIND, filter.name),
            russian_name: format!("{}.{}", layout::RUSSIAN_KIND, filter.name),
            object: owner.clone(),
            a: 1,
            b: 1,
            table: None,
        });
        for (property, pairs) in &filter.presentations {
            if !pairs.is_empty() {
                synonyms.add_initial_object(property, owner, pairs, root, &kind_of_class)?;
            }
        }
    }
    for owner in &collection.objects {
        items.push(
            by_owner
                .get(owner.as_str())
                .context("root filter has no verified pattern")?
                .pattern
                .clone(),
        );
    }
    service.insert(
        CACHE_0B698DCD,
        serialize_row(&Brace::List(vec![
            Brace::num(layout::FORMAT_VERSION),
            Brace::List(items),
        ])),
    );
    let order = iteration_order(collection.objects.iter().map(String::as_str))?;
    let entries = order
        .into_iter()
        .map(|owner| {
            let filter = by_owner
                .get(owner)
                .context("filter type index has no verified owner")?;
            Ok(TypeEntry {
                object: owner.to_owned(),
                types: filter.slots.clone(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        !sections
            .iter()
            .any(|section| section.class == collection.class),
        "duplicated filter index section"
    );
    sections.try_reserve(1)?;
    sections.push(Section {
        class: collection.class.clone(),
        entries,
    });
    Ok(())
}
