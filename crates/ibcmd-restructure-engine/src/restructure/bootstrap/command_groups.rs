//! Typed initial CommandGroup cache records, not application-specific templates.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, ObjectXml,
    common::{CommandGroup, crlf_strings, localized_brace},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, serialize_row},
    service_cache::{CACHE_E05C0074, command_service_cache as layout, rows},
};
use std::{collections::BTreeMap, path::Path};

use crate::restructure::caches::{
    help_props::{Entry, HelpProps},
    order::iteration_order,
};

/// Called only after the complete descriptor was recompiled and matched in
/// the closed staged source context.
pub(super) fn decode(xml: &[u8], path: &Path, context: &DescriptorContext) -> Result<CommandGroup> {
    let doc = MetadataXml::parse(xml)?;
    let element = doc.object()?;
    let props = element
        .child("Properties")
        .context("command group properties")?;
    ensure!(
        !props
            .child("Picture")
            .and_then(|p| p.child_text("Ref"))
            .is_some_and(|r| r.starts_with("0:")),
        "command group picture has no represented owner or platform identity"
    );
    CommandGroup::from_xml(
        &ObjectXml {
            element,
            kind: layout::COMMAND_GROUP_KIND,
            uuid: element
                .attr("uuid")
                .context("command group identity")?
                .to_owned(),
            name: props
                .child_text("Name")
                .context("command group name")?
                .to_owned(),
            path,
        },
        context,
    )
}

fn typed(property: layout::TypedProperty, value: Brace) -> (String, Brace) {
    (
        property.id.to_owned(),
        Brace::List(vec![Brace::str("#"), Brace::atom(property.class), value]),
    )
}

pub(super) fn add(
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    groups: &[CommandGroup],
) -> Result<()> {
    if groups.is_empty() {
        return Ok(());
    }
    let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    let mut by_key = BTreeMap::new();
    for group in groups {
        let key = &group.header.uuid;
        ensure!(
            by_key.insert(key.as_str(), group).is_none(),
            "duplicate command group cache owner"
        );
        help.entries.push(Entry {
            key: key.clone(),
            props: vec![
                typed(layout::CATEGORY, Brace::num(group.category)),
                typed(layout::PICTURE, group.picture.to_brace()),
                typed(layout::REPRESENTATION, Brace::num(group.representation)),
            ],
        });
    }
    service.insert(rows::HELP_PROPS, help.render());

    // The native command-properties row is a flat keyed property map in the
    // same measured UUID hash iteration order as the other service maps.
    let count = i64::try_from(groups.len()).context("command group count not representable")?;
    let mut entries = vec![Brace::num(count)];
    for key in iteration_order(groups.iter().map(|group| group.header.uuid.as_str()))? {
        let group = by_key[key];
        let mut tooltip = localized_brace(&group.tooltip);
        crlf_strings(&mut tooltip);
        let (id, value) = typed(layout::TOOLTIP, tooltip);
        entries.extend([Brace::atom(key), Brace::num(1), Brace::atom(id), value]);
    }
    service.insert(
        CACHE_E05C0074,
        serialize_row(&Brace::List(vec![Brace::num(0), Brace::List(entries)])),
    );
    Ok(())
}
