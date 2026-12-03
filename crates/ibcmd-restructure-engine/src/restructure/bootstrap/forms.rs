//! CommonForm service state and unchanged managed-form bundles.
use crate::restructure::caches::{help_props::HelpProps, order::iteration_order};
use crate::si::NewRecord;
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict as parse_row,
    common::{CommonFormServiceFacts, common_form_service_facts},
    export::{ExportContext, decode_object, write_document},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{COMMON_FORM_KIND, rows},
};
use std::collections::BTreeMap;
pub fn decode(blob: &[u8], context: &ExportContext) -> Result<CommonFormServiceFacts> {
    let tree = parse_row(&inflate_complete_row(blob)?)?;
    let object = decode_object(COMMON_FORM_KIND, &tree, context)?;
    let xml = write_document(&object, &context.version);
    let xml = MetadataXml::parse(xml.as_bytes())?;
    let object = xml.object()?;
    let properties = object
        .child("Properties")
        .context("CommonForm has no properties")?;
    let facts = common_form_service_facts(
        object.attr("uuid").context("CommonForm has no identity")?,
        properties,
    )?;
    ensure!(
        facts.is_managed,
        "initial ordinary CommonForm body/service generation is not implemented"
    );
    ensure!(
        facts.extended_presentation.is_empty() && facts.explanation.is_empty(),
        "initial CommonForm extended-presentation/explanation service generation is not implemented"
    );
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
) -> Result<()> {
    let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    for form in forms {
        help.entries.push(HelpProps::common_form_entry(
            &form.header.uuid,
            form.form_type,
        ));
    }
    service.insert(rows::HELP_PROPS, help.render());
    Ok(())
}
/// Complete supported initial metadata walk, followed by the global entry.
pub(super) struct PropertyTraversal<'a> {
    pub records: &'a [NewRecord],
    pub physical_owners: &'a std::collections::BTreeSet<&'a str>,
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
    let traversal = records
        .iter()
        .filter(|record| physical_owners.contains(record.uuid.as_str()))
        .chain(records.iter().filter(|record| {
            !physical_owners.contains(record.uuid.as_str())
                && !exchange_owners.contains(record.uuid.as_str())
                && !subsystems.contains(record.uuid.as_str())
                && !command_groups.contains(record.uuid.as_str())
                && !deferred_owned.contains(record.uuid.as_str())
        }))
        .chain(
            records
                .iter()
                .filter(|record| exchange_owners.contains(record.uuid.as_str())),
        )
        .chain(
            records
                .iter()
                .filter(|record| subsystems.contains(record.uuid.as_str())),
        )
        .chain(
            records
                .iter()
                .filter(|record| command_groups.contains(record.uuid.as_str())),
        )
        .chain(
            records
                .iter()
                .filter(|record| deferred_owned.contains(record.uuid.as_str())),
        );
    for record in traversal {
        if let Some(entry) = by_key.remove(&record.uuid) {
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
