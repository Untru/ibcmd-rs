//! Name/id projection of a predefined-data sidecar. Descriptor references
//! need only these bindings, not the application-specific item properties.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;

use crate::xml::{Element, parse_element_tree};

#[derive(Debug, Default)]
pub struct DescriptorPredefinedNames {
    by_name: HashMap<String, String>,
    bindings: Vec<(String, String)>,
}

impl DescriptorPredefinedNames {
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        fn visit(element: &Element, names: &mut DescriptorPredefinedNames) {
            for item in element.children_named("Item") {
                if let (Some(id), Some(name)) = (item.attr("id"), item.child_text("Name")) {
                    let id = id.to_ascii_lowercase();
                    names.by_name.insert(name.to_owned(), id.clone());
                    names.bindings.push((id, name.to_owned()));
                }
                if let Some(children) = item.child("ChildItems") {
                    visit(children, names);
                }
            }
        }
        let mut names = Self::default();
        visit(&parse_element_tree(bytes)?, &mut names);
        Ok(names)
    }

    pub fn id(&self, name: &str) -> Option<&str> {
        self.by_name.get(name).map(String::as_str)
    }

    /// (item id, item name), in the order the sidecar declared them.
    pub fn bindings(&self) -> &[(String, String)] {
        &self.bindings
    }
}

pub(crate) type DescriptorPredefinedNameMemo =
    HashMap<PathBuf, Result<Arc<DescriptorPredefinedNames>, String>>;

pub(crate) fn read_names(
    path: &Path,
    source: &crate::MetadataSourceContext,
) -> Result<Arc<DescriptorPredefinedNames>> {
    let xml = source.read_source(path)?;
    Ok(Arc::new(DescriptorPredefinedNames::parse(&xml)?))
}
