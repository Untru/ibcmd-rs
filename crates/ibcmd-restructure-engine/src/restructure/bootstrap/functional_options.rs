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
            .uuid_of(name)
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
    registered: &BTreeSet<Uuid>,
) -> Result<Vec<u8>> {
    // The two-profile multi-content controls distinguish this first-seen
    // traversal from unordered-map order: two targets share a hash bucket.
    let mut positions = BTreeMap::<&str, usize>::new();
    let mut entries = Vec::<(&str, Vec<&str>)>::new();
    for option in options {
        for id in &option.content {
            ensure!(
                registered.contains(&Uuid::parse_str(id)?),
                "functional option content is not a registered metadata identity"
            );
            let index = *positions.entry(id).or_insert_with(|| {
                let at = entries.len();
                entries.push((id, Vec::new()));
                at
            });
            entries[index].1.push(&option.uuid);
        }
    }
    let mut body = vec![Brace::atom(entries.len())];
    for (target, ids) in entries {
        body.push(Brace::atom(target));
        body.push(Brace::atom(ids.len()));
        body.extend(ids.into_iter().map(Brace::atom));
    }
    Ok(serialize_row(&Brace::List(vec![
        Brace::num(0),
        Brace::List(body),
    ])))
}
