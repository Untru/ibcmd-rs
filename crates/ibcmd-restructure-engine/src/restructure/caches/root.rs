//! The collections of the configuration's root row, in file order.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};

use crate::metadata_model::brace::Brace;

/// `{<class uuid>,<count>,<uuid>...}` of the root: the objects of one kind, in the root's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    pub class: String,
    pub objects: Vec<String>,
}

pub fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(index, ch)| match index {
            8 | 13 | 18 | 23 => ch == '-',
            _ => ch.is_ascii_hexdigit(),
        })
}

/// Every `{<class>,<count>,<uuid>...}` of the root row in depth-first file order. A list counts
/// as a collection when its first element is a uuid, its second is the number of the uuids that
/// follow, and it has at least one.
pub fn collections(root: &Brace) -> Vec<Collection> {
    let mut out = Vec::new();
    collect(root, &mut out);
    out
}

fn collect(node: &Brace, out: &mut Vec<Collection>) {
    let Some(items) = node.as_list() else { return };
    if let [class, count, objects @ ..] = items
        && let (Some(class), Some(count)) = (class.as_atom(), count.as_atom())
        && is_uuid(class)
        && count.parse::<usize>().ok() == Some(objects.len())
        && !objects.is_empty()
        && objects
            .iter()
            .all(|object| object.as_atom().is_some_and(is_uuid))
    {
        out.push(Collection {
            class: class.to_ascii_lowercase(),
            objects: objects
                .iter()
                .filter_map(Brace::as_atom)
                .map(str::to_ascii_lowercase)
                .collect(),
        });
        return;
    }
    for item in items {
        collect(item, out);
    }
}

/// The objects of the root in the order the caches are filled in: the collections in file order,
/// each in its own order, as `(class, uuid)`.
pub fn flat_order(collections: &[Collection]) -> Vec<(&str, &str)> {
    collections
        .iter()
        .flat_map(|collection| {
            collection
                .objects
                .iter()
                .map(|object| (collection.class.as_str(), object.as_str()))
        })
        .collect()
}

/// Which collection (class) every object is listed under.
pub fn class_of(collections: &[Collection]) -> BTreeMap<&str, &str> {
    let mut map = BTreeMap::new();
    for collection in collections {
        for object in &collection.objects {
            map.entry(object.as_str())
                .or_insert(collection.class.as_str());
        }
    }
    map
}

/// The collection of a class.
pub fn collection_of<'a>(collections: &'a [Collection], class: &str) -> Result<&'a Collection> {
    let mut found = collections
        .iter()
        .filter(|collection| collection.class == class);
    let first = found
        .next()
        .with_context(|| format!("the root has no collection {class}"))?;
    if found.next().is_some() {
        bail!("the root lists collection {class} twice");
    }
    Ok(first)
}

/// The collection of the catalogs.
pub const CATALOG_CLASS: &str = ibcmd_format_schema::configuration_root::CATALOG_CLASS_ID;
/// The collection of the documents.
pub const DOCUMENT_CLASS: &str = ibcmd_format_schema::configuration_root::DOCUMENT_CLASS_ID;
pub(crate) const EXCHANGE_PLAN_KIND: &str = "ExchangePlan";

/// The root collection of a kind (the inverse of [`kind_of_class`] for the kinds the caches know).
pub fn class_of_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "Catalog" => Some(CATALOG_CLASS),
        "Document" => Some(DOCUMENT_CLASS),
        EXCHANGE_PLAN_KIND
        | ibcmd_restructure::service_cache::REPORT_KIND
        | ibcmd_restructure::service_cache::DATA_PROCESSOR_KIND => {
            ibcmd_format_schema::configuration_root::ROOT_CLASSES
                .iter()
                .find_map(|&(class, stored_kind)| (stored_kind == kind).then_some(class))
        }
        _ => None,
    }
}

/// The kind of the objects a root collection lists (shared with `ibcmd-format-schema`).
pub fn kind_of_class(class: &str) -> Option<&'static str> {
    ibcmd_format_schema::configuration_root::root_class_kind(class)
}
