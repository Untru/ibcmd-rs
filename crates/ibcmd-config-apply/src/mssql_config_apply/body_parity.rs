use std::collections::BTreeMap;

use ibcmd_compiler::compiler::bodies::rights::decode_compatible_role_rights;

use crate::metadata_model::brace::{Brace, parse_row, serialize};
use crate::v8_container::parse_v8_container;

use super::versions::inflate_row;

pub(super) fn ws_definition_matches(staged: &[u8], active: &[u8]) -> bool {
    fn members(packed: &[u8]) -> Option<BTreeMap<String, Vec<u8>>> {
        let elements = parse_v8_container(&inflate_row(packed).ok()?).ok()?;
        let mut wsdl = 0;
        let mut members = BTreeMap::new();
        for element in elements {
            if element.name.is_empty() || element.name.contains(['/', '\\']) {
                return None;
            }
            wsdl += usize::from(element.name.to_ascii_lowercase().ends_with(".wsdl"));
            if members.insert(element.name, element.data).is_some() {
                return None;
            }
        }
        (wsdl == 1).then_some(members)
    }

    members(staged).is_some_and(|after| members(active) == Some(after))
}

fn role(packed: &[u8]) -> Option<Brace> {
    let validated = decode_compatible_role_rights(packed, false).ok()?;
    parse_row(&validated.plaintext().ok()?).ok()
}

struct PermissionEntry<'a> {
    object: &'a [Brace],
    rights: &'a [Brace],
}

fn rights_by_reference(entries: &[Brace]) -> Option<BTreeMap<String, PermissionEntry<'_>>> {
    let mut result = BTreeMap::new();
    for entry in entries {
        let [object, rights] = entry.as_list()? else {
            return None;
        };
        let entry = PermissionEntry {
            object: object.as_list()?,
            rights: rights.as_list()?,
        };
        if result.insert(serialize(object), entry).is_some() {
            return None;
        }
    }
    Some(result)
}

fn appended_grants(object: &[Brace], before: &[Brace], after: &[Brace]) -> bool {
    let [kind, _, attribute, mode] = object else {
        return false;
    };
    if kind.as_atom() != Some("1")
        || attribute.as_atom() != Some("0")
        || mode.as_atom() != Some("0")
        || after.first().and_then(Brace::as_atom) != Some("0")
    {
        return false;
    }
    after.strip_prefix(before).is_some_and(|grants| {
        !grants.is_empty()
            && grants.len().is_multiple_of(2)
            && grants
                .chunks_exact(2)
                .all(|pair| pair[1].as_atom() == Some("-1"))
    })
}

/// The existing decoder validates the format, all UUIDs and flags before the
/// comparison. Only ordinary unconditional grants can be appended. Preserve
/// all previous entries and the role-wide flags and restriction templates.
pub(super) fn rights_are_additive(staged: &[u8], active: &[u8]) -> bool {
    fn compare(staged: &[u8], active: &[u8]) -> Option<bool> {
        let staged = role(staged)?;
        let active = role(active)?;
        let [_, staged_objects, staged_settings @ ..] = staged.as_list()? else {
            return None;
        };
        let [_, active_objects, active_settings @ ..] = active.as_list()? else {
            return None;
        };
        let after = rights_by_reference(staged_objects.as_list()?.get(1..)?)?;
        let before = rights_by_reference(active_objects.as_list()?.get(1..)?)?;
        Some(
            staged_settings == active_settings
                && before.keys().all(|key| after.contains_key(key))
                && after.iter().all(|(key, entry)| match before.get(key) {
                    Some(previous) if previous.rights == entry.rights => true,
                    Some(previous) => appended_grants(entry.object, previous.rights, entry.rights),
                    None => appended_grants(entry.object, &[Brace::num(0)], entry.rights),
                }),
        )
    }

    compare(staged, active) == Some(true)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::{Compression, write::DeflateEncoder};

    use super::*;
    use crate::v8_container::{V8Element, build_v8_container, make_v8_element_header};

    fn packed(data: &[u8]) -> Vec<u8> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn ws_comparison_proves_member_bytes_and_checks_missing_members() {
        let member = |name: &str, value: &str| V8Element {
            name: name.to_owned(),
            header: make_v8_element_header(name),
            data: value.as_bytes().to_vec(),
        };
        let wsdl = member("0.wsdl", "wsdl");
        let xsd = member("entity.xsd", "schema");
        let active = packed(&build_v8_container(&[wsdl.clone(), xsd.clone()]).unwrap());
        let staged = packed(&build_v8_container(&[xsd, wsdl.clone()]).unwrap());
        assert!(ws_definition_matches(&staged, &active));
        let missing = packed(&build_v8_container(std::slice::from_ref(&wsdl)).unwrap());
        assert!(!ws_definition_matches(&missing, &active));
        let changed = packed(&build_v8_container(&[wsdl, member("entity.xsd", "other")]).unwrap());
        assert!(!ws_definition_matches(&changed, &active));
    }

    #[test]
    fn role_subject_and_previous_grants_are_preserved() {
        let first = "eb7c6232-37b0-4f9e-ae69-fb99b2e3c8b1";
        let second = "b965ba48-962d-4e3f-97bb-71e41dcae2fa";
        let object = "663501bd-843c-4d12-bc39-ecf56972e2d8";
        let role = |grants: &str, defaulted: u8| {
            packed(format!("\u{feff}{{10,{{1,{{{{1,{object},0,0}},{{0,{grants}}}}}}},{{0}},0,{defaulted},0,4294967295}}").as_bytes())
        };
        let active = role(&format!("{first},-1"), 1);
        let grants = format!("{first},-1,{second},-1");
        assert!(rights_are_additive(&role(&grants, 1), &active));
        assert!(!rights_are_additive(&role(&grants, 0), &active));
        assert!(!rights_are_additive(
            &role(&format!("{second},-1"), 1),
            &active
        ));
        assert!(!rights_are_additive(
            &role(&format!("{first},-1,{second},0"), 1),
            &active
        ));
    }
}
