//! Reconcile case-only changes to EDT form and spreadsheet folders in a
//! private codec stage. The source and its complete accounting retain the
//! original spelling. No body is inferred from a missing declaration.
use crate::{EdtError, borrowed_languages::required_text, bounded};
use ibcmd_xml::{XmlElement, XmlNode};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

// One source/declared pair per changed folder, using the same case identity
// as Inventory and SourceTree. Never combine names from different owners.
#[derive(Default)]
pub(crate) struct ChildFolders(BTreeMap<String, (String, String)>);

fn key(folder: &str) -> String {
    folder.chars().flat_map(char::to_lowercase).collect()
}

impl ChildFolders {
    pub(crate) fn observe(
        &mut self,
        owner: &str,
        descriptor: &XmlElement,
        paths: &BTreeSet<&str>,
    ) -> Result<(), EdtError> {
        let prefix = format!("{owner}/");
        let mut bodies = BTreeMap::new();
        for path in paths
            .range::<&str, _>(prefix.as_str()..)
            .take_while(|p| p.starts_with(&prefix))
        {
            let Some((folder, file)) = path.rsplit_once('/') else {
                continue;
            };
            let Some((group, _)) = folder
                .strip_prefix(&prefix)
                .and_then(|s| s.rsplit_once('/'))
            else {
                continue;
            };
            if matches!(
                (group, file),
                ("Forms", "Form.form") | ("Templates", "Template.mxlx")
            ) && bodies.insert(key(folder), folder).is_some()
            {
                return Err(EdtError::new(format!("{path}: ambiguous child folders")));
            }
        }
        if bodies.is_empty() {
            return Ok(());
        }

        let mut seen = BTreeSet::new();
        for node in descriptor.children() {
            let XmlNode::Element(child) = node else {
                continue;
            };
            let group = match child.name().raw() {
                "forms" => "Forms",
                "templates" => "Templates",
                _ => continue,
            };
            let name = required_text(child, "name")?;
            let declared = format!("{owner}/{group}/{name}");
            let id = key(&declared);
            let Some(&actual) = bodies.get(&id) else {
                continue;
            };
            if !seen.insert(actual) {
                return Err(EdtError::new(format!(
                    "{actual}: ambiguous child declarations"
                )));
            }
            if actual != declared {
                bounded::component(&name)?;
                self.0.insert(id, (actual.to_owned(), declared));
            }
        }
        Ok(())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn align_stage(&self, root: &Path) -> Result<(), EdtError> {
        for (actual, declared) in self.0.values() {
            // A two-step rename works on both case-sensitive and case-insensitive volumes.
            let temp = tempfile::tempdir_in(root).map_err(EdtError::source)?;
            let item = temp.path().join("child");
            fs::rename(root.join(actual), &item).map_err(EdtError::source)?;
            let target = root.join(declared);
            if target.try_exists().map_err(EdtError::source)? {
                return Err(EdtError::new(format!(
                    "{declared}: conflicting child folder"
                )));
            }
            fs::rename(item, target).map_err(EdtError::source)?;
        }
        Ok(())
    }

    pub(crate) fn original_folder(&self, folder: String) -> String {
        match self.0.get(&key(&folder)) {
            Some((actual, declared)) if declared == &folder => actual.clone(),
            _ => folder,
        }
    }

    // A staged file maps back to its source and vice versa. All descendants
    // (module, assets, BaseForm, ...) follow the same folder.
    pub(crate) fn counterpart<'a>(&self, path: &'a str) -> Cow<'a, str> {
        if !self.0.is_empty()
            && let Some((index, _)) = path.match_indices('/').nth(3)
        {
            let (folder, tail) = path.split_at(index);
            if let Some((actual, declared)) = self.0.get(&key(folder)) {
                let other = if folder == actual {
                    declared
                } else if folder == declared {
                    actual
                } else {
                    return Cow::Borrowed(path);
                };
                return Cow::Owned(format!("{other}{tail}"));
            }
        }
        Cow::Borrowed(path)
    }
}
