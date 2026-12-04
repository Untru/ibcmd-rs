//! Functional-option location and inverse content mapping for first apply.
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::{Brace, serialize_row},
    common::Header,
    xml::MetadataXml,
};
use ibcmd_restructure::service_cache::FUNCTIONAL_OPTION_KIND;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) const KIND: &str = FUNCTIONAL_OPTION_KIND;

pub(super) struct FunctionalOption {
    pub uuid: String,
    pub location: String,
    content: Vec<String>,
}

pub(super) fn decode(
    xml: &[u8],
    header: &Header,
    compiler: &DescriptorContext,
) -> Result<FunctionalOption> {
    let doc = MetadataXml::parse(xml)?;
    let props = doc
        .object()?
        .child("Properties")
        .context("functional option properties")?;
    let resolve = |name: &str| -> Result<String> {
        let id = compiler
            .index
            .metadata_reference_uuid_of(name)?
            .context("unbound functional option metadata target")?;
        ensure!(
            crate::text::is_uuid_text(id) && !Uuid::parse_str(id)?.is_nil(),
            "invalid functional option metadata target"
        );
        Ok(id.to_owned())
    };
    let location = resolve(
        props
            .child_text("Location")
            .context("functional option location")?,
    )?;
    let content_node = props
        .child("Content")
        .context("functional option content")?;
    let mut content = Vec::new();
    let mut seen = BTreeSet::new();
    for object in content_node.children_named("Object") {
        let id = resolve(&object.text)?;
        ensure!(
            seen.insert(id.clone()),
            "duplicate functional option content identity"
        );
        content.push(id);
    }
    Ok(FunctionalOption {
        uuid: header.uuid.clone(),
        location,
        content,
    })
}

pub(super) fn content_cache(
    options: &[FunctionalOption],
    registered: &BTreeMap<Uuid, (&str, usize)>,
) -> Result<Vec<u8>> {
    // Native walks the eligible targets in registry preorder, not the
    // option's Content list. The shared hash-map traversal then determines
    // serialization. Reversing 24 target references leaves the native
    // cache unchanged, including colliding UUIDs and the ninth insertion.
    let mut entries = BTreeMap::<usize, (&str, Vec<&str>)>::new();
    for option in options {
        for id in &option.content {
            let (class, position) = registered
                .get(&Uuid::parse_str(id)?)
                .context("functional option content is not a registered metadata identity")?;
            let visible =
                ibcmd_restructure::service_cache::functional_option_cache::visibility(class)
                    .context("functional option content has an unmeasured registry class")?;
            if !visible {
                continue;
            }
            entries
                .entry(*position)
                .or_insert_with(|| (id, Vec::new()))
                .1
                .push(&option.uuid);
        }
    }
    let entries = entries.into_values().collect::<Vec<_>>();
    let mut table = crate::restructure::caches::order::MsvcTable::new();
    for (target, _) in &entries {
        table.insert(crate::restructure::caches::order::uuid_hash(target)?);
    }
    let mut body = vec![Brace::atom(entries.len())];
    for &position in table.order() {
        let (target, ids) = &entries[position];
        body.push(Brace::atom(target));
        body.push(Brace::atom(ids.len()));
        body.extend(ids.iter().map(Brace::atom));
    }
    Ok(serialize_row(&Brace::List(vec![
        Brace::num(0),
        Brace::List(body),
    ])))
}
