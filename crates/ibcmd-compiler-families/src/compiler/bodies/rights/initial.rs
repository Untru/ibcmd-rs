//! Strict admission of a retained Role body against the complete declared
//! metadata inventory. Rendering Rights.xml is deliberately not a proof:
//! the exporter suppresses defaults and may skip dangling legacy targets.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_1c_vocab::{
    ROLE_RIGHTS_EXT_DIMENSION_FAMILY, ROLE_RIGHTS_EXT_DIMENSION_TYPE_FAMILY,
    ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY, ROLE_RIGHTS_STANDARD_TABULAR_SECTION_FAMILY,
    role_right_name, role_standard_attribute_descriptor, role_standard_tabular_section,
    role_standard_tabular_section_attribute,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_format_schema::role_rights::{
    restriction_standard_attribute, restriction_standard_attribute_slot,
};
use ibcmd_schema::configuration_rights::{CONFIGURATION_RIGHT_ORDER, readable_launch_modes};
pub use ibcmd_schema::role_rights::RoleRightsLayout as Layout;

use super::validate_native;
use crate::compiler::families::native::{
    NativeValue, exact_list, exact_token, parse_optional_bom, required_list, required_text,
    required_token,
};

/// One actual descriptor or inline metadata child, not a generated type.
pub struct Target {
    pub kind: String,
    pub name: String,
    pub full_name: String,
    pub parent: Option<String>,
    pub chart: Option<String>,
    pub max_dimensions: Option<usize>,
}

#[derive(Default)]
pub struct Inventory {
    targets: BTreeMap<String, Target>,
    by_name: BTreeMap<String, String>,
    // A textual field name has to resolve uniquely within its actual owner.
    named_fields: BTreeMap<(String, String), usize>,
}

impl Inventory {
    pub fn insert(&mut self, uuid: &str, mut target: Target) -> Result<()> {
        let uuid = ObjectUuid::parse(uuid)?.to_string();
        ensure!(
            !self.targets.contains_key(&uuid),
            "duplicate Role target UUID"
        );
        ensure!(
            !self.by_name.contains_key(&target.full_name),
            "duplicate Role target logical name"
        );
        target.parent = target
            .parent
            .as_deref()
            .map(ObjectUuid::parse)
            .transpose()?
            .map(|id| id.to_string());
        if Layout::is_restriction_field(&target.kind)
            && let Some(parent) = &target.parent
        {
            let key = (ObjectUuid::parse(parent)?.to_string(), target.name.clone());
            let count = self.named_fields.entry(key).or_default();
            *count = count.checked_add(1).context("Role field count overflow")?;
        }
        self.by_name.insert(target.full_name.clone(), uuid.clone());
        self.targets.insert(uuid, target);
        Ok(())
    }

    fn target(&self, id: &str) -> Result<&Target> {
        self.targets
            .get(&ObjectUuid::parse(id)?.to_string())
            .context("Role target is not a declared metadata identity")
    }

    fn max_dimensions(&self, target: &Target) -> Option<usize> {
        let chart = self
            .targets
            .get(self.by_name.get(target.chart.as_ref()?)?)?;
        if chart.kind != Layout::CHART_OF_ACCOUNTS {
            return None;
        }
        chart.max_dimensions
    }

    fn field_uuid(&self, owner: &str, field: &str) -> Result<()> {
        let target = self.target(field)?;
        let owner = ObjectUuid::parse(owner)?.to_string();
        ensure!(
            Layout::is_restriction_field(&target.kind)
                && target.parent.as_deref() == Some(owner.as_str()),
            "Role restriction field does not belong to its declared object"
        );
        Ok(())
    }

    fn field_name(&self, owner: &str, target: &Target, name: &str) -> Result<()> {
        let key = (ObjectUuid::parse(owner)?.to_string(), name.to_owned());
        match self.named_fields.get(&key).copied() {
            Some(1) => Ok(()),
            None if restriction_standard_attribute_slot(&target.kind, name).is_some() => Ok(()),
            _ => bail!("Role restriction field name is not uniquely declared by its object"),
        }
    }
}

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
enum BoundMember {
    Object,
    Attribute(&'static str),
    Section(&'static str),
    SectionAttribute(&'static str, &'static str),
    Dimension(isize),
    DimensionType(isize),
}

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
struct BoundReference {
    id: String,
    member: BoundMember,
}

fn typed_slot(value: &NativeValue) -> Result<(isize, &str)> {
    let [slot, family] = exact_list(value, 2, "Role nested slot")? else {
        unreachable!()
    };
    Ok((
        required_token(slot, "Role nested slot index")?.parse()?,
        required_token(family, "Role nested slot family")?,
    ))
}

fn bind_reference<'a>(
    reference: &NativeValue,
    inventory: &'a Inventory,
) -> Result<(BoundReference, &'a Target)> {
    let [marker, id, depth, tail @ ..] = required_list(reference, "Role reference")? else {
        bail!("incomplete Role reference")
    };
    exact_token(marker, Layout::ONE, "Role reference marker")?;
    let id = ObjectUuid::parse(required_token(id, "Role reference identity")?)?.to_string();
    let target = inventory.target(&id)?;
    let count: usize = required_token(depth, "Role nested depth")?.parse()?;
    let Some((flag, slots)) = tail.split_last() else {
        bail!("Role reference has no terminal flag")
    };
    ensure!(count == slots.len(), "Role nested reference count mismatch");
    let bound = match slots {
        [] => {
            exact_token(
                flag,
                Layout::flag(Layout::FIELD_CATEGORIES.contains(&target.kind.as_str())),
                "Role direct reference field flag",
            )?;
            BoundMember::Object
        }
        [slot] => {
            exact_token(flag, Layout::ONE, "Role nested reference flag")?;
            let (code, family) = typed_slot(slot)?;
            // Old and new storage dialects can use different codes for
            // the same attribute. Its name within the owner is stable.
            match family {
                ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY => {
                    role_standard_attribute_descriptor(&target.kind, code, None)
                        .map(|(name, _)| BoundMember::Attribute(name))
                }
                ROLE_RIGHTS_STANDARD_TABULAR_SECTION_FAMILY => {
                    role_standard_tabular_section(&target.kind, code)
                        .map(|(name, _)| BoundMember::Section(name))
                }
                _ => None,
            }
            .context("unknown standard Role slot for the declared family")?
        }
        [outer, inner] => {
            exact_token(flag, Layout::ONE, "Role nested reference flag")?;
            let (outer, family) = typed_slot(outer)?;
            let (inner, inner_family) = typed_slot(inner)?;
            if family == ROLE_RIGHTS_STANDARD_TABULAR_SECTION_FAMILY
                && inner_family == ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY
            {
                let (section, _) = role_standard_tabular_section(&target.kind, outer)
                    .context("unknown Role standard section")?;
                let (field, _) = role_standard_tabular_section_attribute(&target.kind, inner)
                    .context("unknown Role standard section attribute")?;
                BoundMember::SectionAttribute(section, field)
            } else {
                ensure!(
                    target.kind == Layout::ACCOUNTING_REGISTER
                        && family == ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY
                        && outer == inner
                        && usize::try_from(inner)
                            .ok()
                            .zip(inventory.max_dimensions(target))
                            .is_some_and(|(index, count)| index < count),
                    "unknown nested Role slot for the declared family"
                );
                match inner_family {
                    ROLE_RIGHTS_EXT_DIMENSION_FAMILY => BoundMember::Dimension(inner),
                    ROLE_RIGHTS_EXT_DIMENSION_TYPE_FAMILY => BoundMember::DimensionType(inner),
                    _ => bail!("unknown Role dimension family"),
                }
            }
        }
        _ => bail!("unmeasured Role reference depth"),
    };
    Ok((BoundReference { id, member: bound }, target))
}

fn validate_field(
    value: &NativeValue,
    inventory: &Inventory,
    owner: &str,
    target: &Target,
) -> Result<()> {
    if let Some(name) = value.as_text() {
        return inventory.field_name(owner, target, name);
    }
    let fields = required_list(value, "Role restriction field")?;
    if let [marker, name] = fields
        && marker.as_token() == Some(Layout::ONE)
    {
        return inventory.field_name(owner, target, required_text(name, "Role field name")?);
    }
    let [mark, field] = fields else {
        bail!("unrepresented Role restriction field form")
    };
    let [marker] = exact_list(mark, 1, "Role field owner marker")? else {
        unreachable!()
    };
    exact_token(marker, Layout::ZERO, "Role field owner marker")?;
    match required_list(field, "Role field payload")? {
        [marker, id] => {
            exact_token(marker, Layout::ZERO, "Role declared field marker")?;
            inventory.field_uuid(owner, required_token(id, "Role field UUID")?)
        }
        [slot] => {
            let code = required_token(slot, "Role standard field slot")?.parse::<isize>()?;
            ensure!(
                restriction_standard_attribute(&target.kind, code).is_some(),
                "unknown Role restriction standard field"
            );
            Ok(())
        }
        _ => bail!("unrepresented Role restriction field payload"),
    }
}

fn validate_conditions(
    value: &NativeValue,
    inventory: &Inventory,
    owner: &str,
    target: &Target,
) -> Result<()> {
    let [count, blocks @ ..] = required_list(value, "Role condition table")? else {
        bail!("missing Role condition count")
    };
    ensure!(
        required_token(count, "Role condition count")?.parse::<usize>()? == blocks.len(),
        "Role condition count differs from table length"
    );
    for block in blocks {
        let [marker, condition, tail @ ..] = required_list(block, "Role condition block")? else {
            bail!("incomplete Role condition block")
        };
        exact_token(marker, Layout::ONE, "Role condition block marker")?;
        required_text(condition, "Role condition text")?;
        if let Some((count, fields)) = tail.split_first() {
            ensure!(
                required_token(count, "Role restriction field count")? == fields.len().to_string(),
                "Role restriction field count differs from table length"
            );
            for field in fields {
                validate_field(field, inventory, owner, target)?;
            }
        }
    }
    Ok(())
}

fn validate_restriction_table(
    values: &[NativeValue],
    count: usize,
    inventory: &Inventory,
    owner: &str,
    target: &Target,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut validate = |right: &NativeValue, payload: &NativeValue| -> Result<()> {
        let right = ObjectUuid::parse(required_token(right, "Role restriction right")?)?;
        ensure!(seen.insert(right), "duplicate Role restriction right");
        validate_conditions(payload, inventory, owner, target)
    };
    if values.len() == count {
        for pair in values {
            let [right, payload] = exact_list(pair, 2, "Role restriction pair")? else {
                unreachable!()
            };
            validate(right, payload)?;
        }
    } else if let [wrapper] = values {
        let wrapped = required_list(wrapper, "Role restriction wrapper")?;
        if wrapped.len() == count {
            for pair in wrapped {
                let [right, payload] = exact_list(pair, 2, "Role restriction pair")? else {
                    unreachable!()
                };
                validate(right, payload)?;
            }
        } else {
            ensure!(
                wrapped.len()
                    == count
                        .checked_mul(2)
                        .context("Role restriction count overflow")?,
                "Role restriction wrapper count mismatch"
            );
            for pair in wrapped.chunks_exact(2) {
                let [right, payload] = pair else {
                    unreachable!()
                };
                validate(right, payload)?;
            }
        }
    } else {
        bail!("unrepresented Role restriction table")
    }
    Ok(())
}

fn validate_bound_rights(
    value: &NativeValue,
    inventory: &Inventory,
    owner: &str,
    target: &Target,
) -> Result<()> {
    let [marker, rest @ ..] = required_list(value, "Role rights table")? else {
        bail!("missing Role rights marker")
    };
    let marker = required_token(marker, "Role rights marker")?;
    let (rights, restrictions) = if marker == Layout::ZERO {
        (rest, None)
    } else {
        ensure!(marker == Layout::ONE, "unknown Role rights marker");
        ensure!(
            target.kind != Layout::CONFIGURATION,
            "unmeasured restriction on Configuration"
        );
        let [count, rest @ ..] = rest else {
            bail!("missing Role right count")
        };
        let count = required_token(count, "Role right count")?.parse::<usize>()?;
        let end = count.checked_mul(2).context("Role rights count overflow")?;
        let (rights, restrictions) = rest
            .split_at_checked(end)
            .context("truncated Role right table")?;
        let [count, values @ ..] = restrictions else {
            bail!("missing Role restriction count")
        };
        (
            rights,
            Some((
                required_token(count, "Role restriction count")?.parse::<usize>()?,
                values,
            )),
        )
    };
    // Counts and UUID uniqueness were already proved by the common codec.
    let root = target.kind == Layout::CONFIGURATION;
    let mut root_rights = BTreeSet::new();
    for pair in rights.chunks_exact(2) {
        let [id, value] = pair else { unreachable!() };
        let uuid = ObjectUuid::parse(required_token(id, "Role right UUID")?)?.to_string();
        let name = role_right_name(&uuid).context("unrecognized Role right identity")?;
        ensure!(
            CONFIGURATION_RIGHT_ORDER.contains(&name) == root,
            "Role right {name} does not belong to {}",
            target.kind
        );
        if root {
            ensure!(root_rights.insert(name), "duplicate Configuration right");
        }
        let flag = required_token(value, "Role right value")?;
        let base_flag = matches!(flag, Layout::UNSET | Layout::ZERO | Layout::ONE);
        ensure!(
            base_flag,
            "extension-only Role right value in main configuration"
        );
    }
    if root {
        ensure!(
            readable_launch_modes(|name| root_rights.contains(name)),
            "unrepresented Configuration launch mode group"
        );
    }
    if let Some((count, values)) = restrictions {
        validate_restriction_table(values, count, inventory, owner, target)?;
    }
    Ok(())
}

/// Validate the existing plaintext without modifying or reconstructing any
/// value. A complete raw-deflate stream is required by the caller.
pub fn validate_plaintext(plain: &[u8], inventory: &Inventory) -> Result<()> {
    let native = parse_optional_bom(plain)?;
    validate_native(&native, false)?;
    let [_, objects, templates, new, attributes, independent, _] =
        exact_list(&native, 7, "Role Rights root")?
    else {
        unreachable!()
    };
    for flag in [new, attributes, independent] {
        let flag = required_token(flag, "Role root flag")?;
        let base_flag = matches!(flag, Layout::ZERO | Layout::ONE | Layout::FALSE_SENTINEL);
        ensure!(
            base_flag,
            "extension-only Role root flag in main configuration"
        );
    }
    let [_, entries @ ..] = required_list(objects, "Role object table")? else {
        unreachable!()
    };
    let mut bound = BTreeSet::new();
    for entry in entries {
        let [reference, rights] = exact_list(entry, 2, "Role object entry")? else {
            unreachable!()
        };
        let (identity, target) = bind_reference(reference, inventory)?;
        validate_bound_rights(rights, inventory, &identity.id, target)?;
        ensure!(bound.insert(identity), "duplicate Role object reference");
    }
    let [_, templates @ ..] = required_list(templates, "Role restriction templates")? else {
        unreachable!()
    };
    let mut names = BTreeSet::new();
    for template in templates {
        let [name, _] = exact_list(template, 2, "Role restriction template")? else {
            unreachable!()
        };
        let name = required_text(name, "Role restriction template name")?;
        ensure!(
            !name.is_empty() && names.insert(name.to_lowercase()),
            "empty or duplicate Role restriction template name"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = "11111111-1111-4111-8111-111111111111";
    const FIELD: &str = "22222222-2222-4222-8222-222222222222";
    const OTHER: &str = "33333333-3333-4333-8333-333333333333";
    const OTHER_FIELD: &str = "44444444-4444-4444-8444-444444444444";
    const READ: &str = "1c87578f-9e09-4ec0-a991-5629c87b1588";
    const VIEW: &str = "aa6448f2-be0f-42ea-ba26-1af7f52b5b65";

    fn inventory() -> Inventory {
        let mut map = Inventory::default();
        for (id, kind, name, full_name, parent) in [
            (CATALOG, "Catalog", "Owner.Name", "Catalog.Owner.Name", None),
            (
                FIELD,
                "Attribute",
                "Text",
                "Catalog.Owner.Name.Attribute.Text",
                Some(CATALOG),
            ),
            (OTHER, "Catalog", "Other", "Catalog.Other", None),
            (
                OTHER_FIELD,
                "Attribute",
                "Text",
                "Catalog.Other.Attribute.Text",
                Some(OTHER),
            ),
        ] {
            map.insert(
                id,
                Target {
                    kind: kind.into(),
                    name: name.into(),
                    full_name: full_name.into(),
                    parent: parent.map(str::to_owned),
                    chart: None,
                    max_dimensions: None,
                },
            )
            .unwrap();
        }
        map
    }

    fn plain(reference: &str, rights: &str, template: &str) -> String {
        format!("{{10,{{1,{{{reference},{rights}}}}},{template},4294967295,1,0,4294967295}}")
    }

    #[test]
    fn bound_rights_conditions_templates_and_nested_slots_are_preserved() {
        let inventory = inventory();
        let reference = format!("{{1,{CATALOG},0,0}}");
        let rights = format!(
            "{{1,2,{READ},1,{VIEW},1,1,{{{READ},{{3,{{1,\"condition\",0}},{{1,\"condition two\",1,{{{{0}},{{0,{FIELD}}}}}}},{{1,\"condition three\",1,{{{{0}},{{-8}}}}}}}}}}}}"
        );
        let valid = plain(&reference, &rights, r#"{1,{"Template","condition"}}"#);
        validate_plaintext(valid.as_bytes(), &inventory).unwrap();
        for bad in [
            valid.replace(FIELD, OTHER_FIELD), // same attribute name, wrong actual owner
            valid.replace("{-8}", "{-9999}"),
            valid.replace("{3,{1,", "{4,{1,"),
            valid.replace("condition two\",1", "condition two\",2"),
            valid.replace(READ, "00000000-0000-0000-0000-000000000000"),
            valid.replace("{1,\"condition\",0}", "{1,\"condition\",0,1}"),
        ] {
            assert_ne!(valid, bad);
            assert!(
                validate_plaintext(bad.as_bytes(), &inventory).is_err(),
                "{bad}"
            );
        }
        let nested = format!("{{1,{CATALOG},1,{{-8,{ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY}}},1}}");
        let read = format!("{{0,{VIEW},1}}");
        validate_plaintext(plain(&nested, &read, "{0}").as_bytes(), &inventory).unwrap();
        let invalid = nested.replace(
            ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY,
            ROLE_RIGHTS_STANDARD_TABULAR_SECTION_FAMILY,
        );
        assert!(validate_plaintext(plain(&invalid, &read, "{0}").as_bytes(), &inventory).is_err());
        let field = format!("{{1,{FIELD},0,1}}");
        validate_plaintext(plain(&field, &read, "{0}").as_bytes(), &inventory).unwrap();
        assert!(
            validate_plaintext(
                plain(&field.replace(",0,1}", ",0,0}"), &read, "{0}").as_bytes(),
                &inventory
            )
            .is_err()
        );
    }

    #[test]
    fn duplicate_targets_and_extension_only_flags_refuse() {
        let inventory = inventory();
        let entry = format!("{{{{1,{CATALOG},0,0}},{{0,{READ},1}}}}");
        let duplicate = format!("{{10,{{2,{entry},{entry}}},{{0}},4294967295,1,0,4294967295}}");
        assert!(validate_plaintext(duplicate.as_bytes(), &inventory).is_err());
        let invalid = format!("{{10,{{1,{entry}}},{{0}},4294967295,2,0,4294967295}}");
        assert!(validate_plaintext(invalid.as_bytes(), &inventory).is_err());
    }

    #[test]
    fn standard_sections_and_accounting_dimensions_follow_declared_chart() {
        let mut inventory = Inventory::default();
        const CHART: &str = "55555555-5555-4555-8555-555555555555";
        const REGISTER: &str = "66666666-6666-4666-8666-666666666666";
        inventory
            .insert(
                CHART,
                Target {
                    kind: "ChartOfAccounts".into(),
                    name: "Accounts".into(),
                    full_name: "ChartOfAccounts.Accounts".into(),
                    parent: None,
                    chart: None,
                    max_dimensions: Some(2),
                },
            )
            .unwrap();
        inventory
            .insert(
                REGISTER,
                Target {
                    kind: "AccountingRegister".into(),
                    name: "Ledger".into(),
                    full_name: "AccountingRegister.Ledger".into(),
                    parent: None,
                    chart: Some("ChartOfAccounts.Accounts".into()),
                    max_dimensions: None,
                },
            )
            .unwrap();
        let right = format!("{{0,{VIEW},1}}");
        let section = format!(
            "{{1,{CHART},2,{{-12,{ROLE_RIGHTS_STANDARD_TABULAR_SECTION_FAMILY}}},{{-15,{ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY}}},1}}"
        );
        validate_plaintext(plain(&section, &right, "{0}").as_bytes(), &inventory).unwrap();
        let dimension = |outer, inner| {
            format!(
                "{{1,{REGISTER},2,{{{outer},{ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY}}},{{{inner},{ROLE_RIGHTS_EXT_DIMENSION_FAMILY}}},1}}"
            )
        };
        validate_plaintext(
            plain(&dimension(1, 1), &right, "{0}").as_bytes(),
            &inventory,
        )
        .unwrap();
        for invalid in [dimension(1, 2), dimension(2, 2), dimension(-1, -1)] {
            assert!(
                validate_plaintext(plain(&invalid, &right, "{0}").as_bytes(), &inventory).is_err()
            );
        }
    }

    fn target_inventory(id: &str, kind: &str) -> Inventory {
        let mut inventory = Inventory::default();
        inventory
            .insert(
                id,
                Target {
                    kind: kind.to_owned(),
                    name: "Owner".into(),
                    full_name: format!("{kind}.Owner"),
                    parent: None,
                    chart: None,
                    max_dimensions: None,
                },
            )
            .unwrap();
        inventory
    }

    #[test]
    fn equivalent_standard_attribute_slots_identify_one_target() {
        let inventory = target_inventory(OTHER, "InformationRegister");
        let reference =
            |code| format!("{{1,{OTHER},1,{{{code},{ROLE_RIGHTS_STANDARD_ATTRIBUTE_FAMILY}}},1}}");
        let item = |code, flag| format!("{{{},{{0,{VIEW},{flag}}}}}", reference(code));
        let two = |a, b| {
            format!(
                "{{10,{{2,{},{}}},{{0}},4294967295,1,0,4294967295}}",
                item(a, 1),
                item(b, 0)
            )
        };
        for code in [0, -5] {
            validate_plaintext(
                plain(&reference(code), &format!("{{0,{VIEW},1}}"), "{0}").as_bytes(),
                &inventory,
            )
            .unwrap();
        }
        validate_plaintext(two(0, 1).as_bytes(), &inventory).unwrap();
        assert!(validate_plaintext(two(0, -5).as_bytes(), &inventory).is_err());
    }

    fn root_rights(names: &[&str]) -> String {
        let mut rights = "{0".to_owned();
        for name in names {
            let uuid = ibcmd_1c_vocab::role_right_uuid(name).unwrap();
            rights.push_str(&format!(",{uuid},1"));
        }
        rights.push('}');
        plain(&format!("{{1,{OTHER},0,0}}"), &rights, "{0}")
    }

    #[test]
    fn configuration_rights_belong_only_to_the_root() {
        let root = target_inventory(OTHER, "Configuration");
        let catalog = target_inventory(OTHER, "Catalog");
        let admin = root_rights(&["Administration", "SaveUserData"]);
        validate_plaintext(admin.as_bytes(), &root).unwrap();
        assert!(validate_plaintext(root_rights(&["Administration"]).as_bytes(), &catalog).is_err());
        assert!(
            validate_plaintext(root_rights(&["Read", "SaveUserData"]).as_bytes(), &root).is_err()
        );
    }

    #[test]
    fn configuration_launch_modes_have_a_readable_group_or_anchor() {
        use ibcmd_schema::configuration_rights::CONFIGURATION_MODE_RIGHT_NAMES;
        let root = target_inventory(OTHER, "Configuration");
        let valid =
            |modes: &[&str]| validate_plaintext(root_rights(modes).as_bytes(), &root).is_ok();
        let modes = CONFIGURATION_MODE_RIGHT_NAMES;
        assert!(valid(&modes));
        assert!(valid(&modes[..5]));
        assert!(valid(&["SaveUserData"]));
        assert!(!valid(&["MainWindowModeNormal", "SaveUserData"]));
        assert!(!valid(&["Administration"]));
        assert!(!valid(&modes[1..]));
    }
}
