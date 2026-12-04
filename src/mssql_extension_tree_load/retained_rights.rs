//! Evidence for keeping a Role row when EDT writes out false rights that the
//! active extension export omits. The comparison keeps the stored row, and
//! the proposed export must reproduce both that row and its source view.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use ibcmd_core::storage::{StorageEntry, StorageImage};

use crate::compiler::bodies::role_rights_writer::{parse_rights_xml, write_role_rights_document};
use crate::metadata_model::brace::{Brace, parse_row};
use crate::metadata_model::xml::MetadataXml;
use crate::module_blob::{MetadataSourceContext, inflate_raw};

pub(super) struct RetainedRights<'a> {
    stored: &'a StorageEntry,
    requested_xml: Vec<u8>,
    exported_xml: Vec<u8>,
}

impl RetainedRights<'_> {
    pub(super) fn matches(
        &self,
        proposed: &StorageImage,
        requested: &[u8],
        exported: &[u8],
    ) -> bool {
        requested == self.requested_xml
            && exported == self.exported_xml
            && proposed.entries().iter().any(|entry| {
                entry.logical_key() == self.stored.logical_key()
                    && entry.packed_payload() == self.stored.packed_payload()
            })
    }
}

pub(super) fn retained_role_bodies<'a>(
    active: &'a StorageImage,
    input_dir: &Path,
    base_export: &Path,
    keys: &BTreeMap<String, String>,
    changed: &[String],
) -> Result<BTreeMap<String, RetainedRights<'a>>> {
    let source = MetadataSourceContext::new(input_dir.to_path_buf());
    let mut retained = BTreeMap::new();
    for path in changed {
        let Some(name) = path
            .strip_prefix("Roles/")
            .and_then(|suffix| suffix.strip_suffix("/Ext/Rights.xml"))
        else {
            continue;
        };
        if name.is_empty() || name.contains('/') {
            continue;
        }
        let Some(stored) = keys.get(path).and_then(|key| {
            active
                .entries()
                .iter()
                .find(|entry| entry.logical_key().as_str() == key)
        }) else {
            continue;
        };
        let Some(uuid) = stored.logical_key().as_str().strip_suffix(".0") else {
            continue;
        };
        let descriptor = format!("Roles/{name}.xml");
        let active_adoption = role_adoption(&base_export.join(&descriptor), uuid);
        if active_adoption.is_none()
            || active_adoption != role_adoption(&input_dir.join(&descriptor), uuid)
        {
            continue;
        }
        let requested_xml = std::fs::read(input_dir.join(path))?;
        let exported_xml = std::fs::read(base_export.join(path))?;
        if !plain_rights_xml(&requested_xml) || !plain_rights_xml(&exported_xml) {
            continue;
        }
        let (Ok(expected), Ok(mut visible)) = (
            parse_rights_xml(&requested_xml),
            parse_rights_xml(&exported_xml),
        ) else {
            continue;
        };
        let mut projected = expected.clone();
        for object in &mut projected.objects {
            let visible = visible
                .objects
                .iter()
                .find(|visible| visible.name == object.name);
            // An explicit deny without a restriction may disappear in the
            // extension export; a grant or condition may never disappear.
            object.rights.retain(|right| {
                right.value
                    || !right.restrictions.is_empty()
                    || visible.is_some_and(|object| {
                        object.rights.iter().any(|stored| stored.name == right.name)
                    })
            });
        }
        projected.objects.retain(|object| !object.rights.is_empty());
        projected
            .objects
            .sort_by(|left, right| left.name.cmp(&right.name));
        visible
            .objects
            .sort_by(|left, right| left.name.cmp(&right.name));
        if projected != visible {
            continue;
        }
        let Ok(written) = write_role_rights_document(&expected, source.role_rights_source()) else {
            continue;
        };
        let active_plain = inflate_raw(stored.packed_payload())?;
        if equivalent_role_rows(&active_plain, &written.plain, active_adoption == Some(true)) {
            retained.insert(
                path.clone(),
                RetainedRights {
                    stored,
                    requested_xml,
                    exported_xml,
                },
            );
        }
    }
    Ok(retained)
}

fn plain_rights_xml(bytes: &[u8]) -> bool {
    use ibcmd_xml::{AttributeKind, XmlNode, XmlReader};

    let Ok(document) = XmlReader::from_slice(bytes) else {
        return false;
    };
    let root = document.root();
    if root.name().raw() != "Rights"
        || !root.attributes().iter().any(|attr| {
            matches!(attr.kind(), AttributeKind::Namespace(None))
                && attr.value() == "http://v8.1c.ru/8.2/roles"
        })
        || !root.attributes().iter().any(|attr| {
            matches!(attr.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "xsi")
                && attr.value() == "http://www.w3.org/2001/XMLSchema-instance"
        })
        || !root.attributes().iter().any(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if name.raw() == "version")
                && attr.value() == "2.20"
        })
        || !root.attributes().iter().any(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if name.raw() == "xsi:type")
                && attr.value() == "Rights"
        })
        || root.attributes().iter().any(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if !matches!(name.raw(), "version" | "xsi:type"))
        })
    {
        return false;
    }
    let mut pending: Vec<_> = root.children().iter().collect();
    while let Some(node) = pending.pop() {
        match node {
            XmlNode::Text(_) => (),
            XmlNode::Element(element)
                if element.attributes().is_empty() && element.name().prefix().is_none() =>
            {
                pending.extend(element.children());
            }
            _ => return false,
        }
    }
    true
}

fn role_adoption(path: &Path, uuid: &str) -> Option<bool> {
    let xml = MetadataXml::parse(&std::fs::read(path).ok()?).ok()?;
    let role = xml.object().ok()?;
    if xml.root.name != "MetaDataObject" || role.name != "Role" || role.attr("uuid") != Some(uuid) {
        return None;
    }
    match role
        .child("Properties")?
        .child_text("ObjectBelonging")
        .map(str::trim)
    {
        Some("Adopted") => Some(true),
        None | Some("Own") => Some(false),
        _ => None,
    }
}

fn equivalent_role_rows(active: &[u8], compiled: &[u8], adopted: bool) -> bool {
    let (Ok(active), Ok(mut compiled)) = (parse_row(active), parse_row(compiled)) else {
        return false;
    };
    if active == compiled {
        return true;
    }
    // In an adopted Role the active row can carry the defaulted flag as 2.
    // Compare it to the emitter's explicit false spelling and retain 2 on disk.
    if adopted
        && let Some([kind, _, _, _, attributes_default, _, _]) =
            compiled.as_list_mut().map(Vec::as_mut_slice)
        && kind.as_atom() == Some("10")
        && attributes_default.as_atom() == Some("4294967295")
    {
        *attributes_default = Brace::num(2);
    }
    active == compiled
}

#[cfg(test)]
mod tests {
    use super::equivalent_role_rows;

    #[test]
    fn only_the_adopted_role_attribute_default_alias_is_equivalent() {
        let active = b"{10,{0},{0},4294967295,2,0,4294967295}";
        let compiled = b"{10,{0},{0},4294967295,4294967295,0,4294967295}";
        assert!(equivalent_role_rows(active, compiled, true));
        assert!(!equivalent_role_rows(active, compiled, false));
        let changed = b"{10,{0},{0},4294967295,4294967295,1,4294967295}";
        assert!(!equivalent_role_rows(active, changed, true));
    }
}
