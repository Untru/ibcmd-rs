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
