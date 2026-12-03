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
use ibcmd_restructure::{configuration_service::inflate_complete_row, service_cache::rows};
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
    pub physical_owners: &'a std::collections::BTreeSet<&'a str>,
    pub post_reference_order: &'a [&'a str],
    pub exchange_owners: &'a std::collections::BTreeSet<&'a str>,
    pub subsystems: &'a std::collections::BTreeSet<&'a str>,
    pub command_groups: &'a std::collections::BTreeSet<&'a str>,
    pub deferred_owned: &'a std::collections::BTreeSet<&'a str>,
    pub type_dependencies: &'a super::type_dependencies::Dependencies,
}
pub(super) fn order_properties(
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    traversal: PropertyTraversal<'_>,
) -> Result<()> {
    let PropertyTraversal {
        records,
        physical_owners,
        post_reference_order,
        exchange_owners,
        subsystems,
        command_groups,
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
    let mut insertion = Vec::new();
    // Native first application visits the catalog/document/enum owners,
    // common forms, then exchange plans, subsystems in tree preorder,
    // command groups, owned forms, and the global entry. The mixed
    // colliding-key controls on both profiles independently establish the
    // command-group phase after common forms, rather than registry order.
    let post_reference_ids = post_reference_order
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let traversal = records
        .iter()
        .filter(|record| physical_owners.contains(record.uuid.as_str()))
        .map(|record| record.uuid.as_str())
        .chain(post_reference_order.iter().copied())
        .chain(
            records
                .iter()
                .filter(|record| {
                    !physical_owners.contains(record.uuid.as_str())
                        && !post_reference_ids.contains(record.uuid.as_str())
                        && !exchange_owners.contains(record.uuid.as_str())
                        && !subsystems.contains(record.uuid.as_str())
                        && !command_groups.contains(record.uuid.as_str())
                        && !deferred_owned.contains(record.uuid.as_str())
                })
                .map(|record| record.uuid.as_str()),
        )
        .chain(
            records
                .iter()
                .filter(|record| exchange_owners.contains(record.uuid.as_str()))
                .map(|record| record.uuid.as_str()),
        )
        .chain(
            records
                .iter()
                .filter(|record| subsystems.contains(record.uuid.as_str()))
                .map(|record| record.uuid.as_str()),
        )
        .chain(
            records
                .iter()
                .filter(|record| command_groups.contains(record.uuid.as_str()))
                .map(|record| record.uuid.as_str()),
        )
        .chain(
            records
                .iter()
                .filter(|record| deferred_owned.contains(record.uuid.as_str()))
                .map(|record| record.uuid.as_str()),
        );
    for id in traversal {
        if let Some(entry) = by_key.remove(id) {
            insertion.push(entry);
        }
    }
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
