//! Initial empty-content filter criteria. Nonempty Content additionally
//! binds physical index structures and requires a separate measured plan.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, Localized},
    export::ObjectNames,
    native_text,
    types::type_pattern,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, serialize_row},
    service_cache::{CACHE_0B698DCD, TYPE_SET_ORDER, filter_service_cache as layout},
};
use uuid::Uuid;

use crate::restructure::caches::{
    names_tables::{Entry as NameEntry, NamesTables},
    order::iteration_order,
    root::{Collection, kind_of_class},
    synonyms::Synonyms,
    type_index::{Entry as TypeEntry, Section, TypeSlot},
};

pub(super) struct Filter {
    owner: String,
    name: String,
    slots: Vec<TypeSlot>,
    pub use_standard_commands: bool,
    pattern: Brace,
    presentations: Vec<(&'static str, Localized)>,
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
    ensure!(
        document
            .object()?
            .child("ChildObjects")
            .is_none_or(|children| children.children.is_empty()),
        "filter criterion has unrepresented child descriptors"
    );
    let props = document
        .object()?
        .child("Properties")
        .context("filter criterion properties")?;
    ensure!(
        props
            .child("Content")
            .is_some_and(|content| content.children.is_empty()),
        "nonempty filter criterion content requires a physical index plan"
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
        presentations,
    })
}

/// The filter header records and patterns are root-order sequences. The
/// virtual names are in the same order; TypeIndex and presentations use
/// the normal native hash iteration order.
pub(super) fn append(
    filters: &[Filter],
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
    items.try_reserve_exact(
        filters
            .len()
            .checked_mul(4)
            .context("filter cache length overflow")?,
    )?;
    names.entries.try_reserve_exact(filters.len())?;
    for owner in &collection.objects {
        let filter = by_owner
            .get(owner.as_str())
            .context("root filter has no verified descriptor")?;
        items.extend([Brace::atom(owner), Brace::num(0), Brace::num(0)]);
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
