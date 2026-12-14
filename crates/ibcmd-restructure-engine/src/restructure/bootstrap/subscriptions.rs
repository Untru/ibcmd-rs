//! Initial registry-only subscriptions. The stored descriptor already passed
//! full AST reconstruction. Also bind the event to its sources and module.
use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, common::validate_registry_identity, xml::MetadataXml,
};
use ibcmd_restructure::service_cache::{COMMON_MODULE_KIND, initial_event_source};
use std::collections::{BTreeMap, HashSet};

pub(super) use ibcmd_restructure::service_cache::EVENT_SUBSCRIPTION_KIND as KIND;

pub(super) fn validate(
    xml: &[u8],
    compiler: &DescriptorContext,
    staged: &BTreeMap<String, &Vec<u8>>,
) -> Result<()> {
    let document = MetadataXml::parse(xml)?;
    let props = document
        .object()?
        .child("Properties")
        .context("subscription properties")?;
    let (owner, method) = props
        .child_text("Handler")
        .and_then(|handler| handler.rsplit_once('.'))
        .context("subscription has no handler")?;
    validate_registry_identity(method, &[]).context("invalid subscription method")?;
    let module = compiler
        .index
        .objects
        .get(owner)
        .filter(|entry| entry.kind == COMMON_MODULE_KIND)
        .context("subscription handler must belong to a staged common module")?;
    let route = SourceAssetRegistry
        .route(COMMON_MODULE_KIND, SourceAssetRole::Module)
        .context("common module body route is missing")?;
    // The main asset pass verifies this exact module's container before publication.
    ensure!(
        staged.contains_key(&format!("{}{}", module.uuid, route.suffix())),
        "subscription handler module has no body"
    );

    let event = props
        .child_text("Event")
        .context("missing subscription event")?;
    let sources = props
        .child("Source")
        .context("missing subscription source")?;
    ensure!(!sources.children.is_empty(), "empty subscription source");
    let mut seen = HashSet::new();
    let mut family = None;
    for ty in sources.children_named("Type") {
        let name = ty
            .text
            .strip_prefix("cfg:")
            .context("subscription requires concrete configuration types")?;
        let (prefix, object) = name
            .split_once('.')
            .context("unnamed subscription source")?;
        let (kind, category) = initial_event_source(prefix, event)
            .context("unmeasured subscription event and source pairing")?;
        ensure!(
            family.replace(kind).is_none_or(|previous| previous == kind),
            "mixed subscription source families"
        );
        let generated = compiler
            .index
            .generated_type(name)
            .filter(|ty| ty.category == category)
            .context("subscription source is not a declared generated type")?;
        ensure!(
            compiler
                .index
                .objects
                .get(&format!("{kind}.{object}"))
                .is_some_and(|entry| entry.kind == kind)
                && seen.insert(generated.type_id.to_ascii_lowercase()),
            "unbound or repeated subscription source"
        );
    }
    ensure!(
        seen.len() == sources.children.len(),
        "subscription includes a type set or unsupported source element"
    );
    Ok(())
}
