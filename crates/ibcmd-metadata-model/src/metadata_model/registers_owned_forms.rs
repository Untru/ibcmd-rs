//! Typed specialized register/Form collection census. Stored collection
//! order is not the order in the metadata registry; both come from the
//! existing register descriptor model.

use super::super::xml::Element;
use super::{
    IR_ATTRIBUTES, IR_COMMANDS, IR_DIMENSIONS, IR_FORMS, IR_RESOURCES, TEMPLATES, parts::collection,
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    brace::Brace,
    descriptor::OwnedForms,
    service_cache::{FORM_KIND, TEMPLATE_KIND},
};
use std::collections::{BTreeMap, BTreeSet};

const INFORMATION: &str = ibcmd_schema::metadata_storage_facts::INFORMATION_REGISTER_KIND;
#[derive(Clone, Copy)]
struct GroupSpec {
    class: &'static str,
    kind: &'static str,
    separate: bool,
}
const fn inline(class: &'static str, kind: &'static str) -> GroupSpec {
    GroupSpec {
        class,
        kind,
        separate: false,
    }
}
const fn separate(class: &'static str, kind: &'static str) -> GroupSpec {
    GroupSpec {
        class,
        kind,
        separate: true,
    }
}

struct Layout {
    stored: &'static [GroupSpec],
    registry: &'static [&'static str],
    form_class: &'static str,
    references: &'static [&'static str],
}
const INFORMATION_LAYOUT: Layout = Layout {
    stored: &[
        inline(IR_RESOURCES, "Resource"),
        inline(IR_DIMENSIONS, "Dimension"),
        separate(IR_FORMS, FORM_KIND),
        separate(TEMPLATES, TEMPLATE_KIND),
        inline(IR_ATTRIBUTES, "Attribute"),
        inline(IR_COMMANDS, "Command"),
    ],
    registry: &[
        IR_RESOURCES,
        IR_ATTRIBUTES,
        IR_DIMENSIONS,
        IR_FORMS,
        TEMPLATES,
        IR_COMMANDS,
    ],
    form_class: IR_FORMS,
    references: &[
        "DefaultRecordForm",
        "DefaultListForm",
        "AuxiliaryRecordForm",
        "AuxiliaryListForm",
    ],
};
fn layout(kind: &str) -> Option<&'static Layout> {
    match kind {
        INFORMATION => Some(&INFORMATION_LAYOUT),
        _ => None,
    }
}

pub fn supported(kind: &str) -> bool {
    layout(kind).is_some()
}

pub struct DirectGroup {
    pub class: &'static str,
    pub kind: &'static str,
    pub count: usize,
    pub identities: Option<Vec<String>>,
}
pub struct RegisterOwnedForms {
    pub forms: OwnedForms,
    pub direct: Vec<DirectGroup>,
}

pub fn members(kind: &str, row: &Brace) -> Result<RegisterOwnedForms> {
    let schema = layout(kind).context("unknown specialized register Form schema")?;
    let [version, owner, count, groups @ ..] =
        row.as_list().context("register descriptor envelope")?
    else {
        anyhow::bail!("register descriptor envelope differs");
    };
    ensure!(
        version.as_atom() == Some("1")
            && owner.as_list().is_some()
            && count
                .as_atom()
                .and_then(|value| value.parse::<usize>().ok())
                == Some(schema.stored.len())
            && groups.len() == schema.stored.len(),
        "register collection census differs"
    );
    let mut direct = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (group, spec) in groups.iter().zip(schema.stored) {
        let [class, count, values @ ..] =
            group.as_list().context("register collection envelope")?
        else {
            anyhow::bail!("register collection envelope differs");
        };
        ensure!(
            class.as_atom() == Some(spec.class)
                && count
                    .as_atom()
                    .and_then(|value| value.parse::<usize>().ok())
                    == Some(values.len()),
            "register declaring class/count differs"
        );
        let identities = spec
            .separate
            .then(|| {
                values
                    .iter()
                    .map(|value| {
                        let id = value
                            .as_atom()
                            .context("register separate member is not an identity")?;
                        let parsed = uuid::Uuid::parse_str(id)?;
                        ensure!(
                            !parsed.is_nil() && parsed.to_string() == id && seen.insert(id),
                            "invalid or duplicate register separate member identity"
                        );
                        Ok(id.to_owned())
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?;
        ensure!(
            direct
                .insert(
                    spec.class,
                    DirectGroup {
                        class: spec.class,
                        kind: spec.kind,
                        count: values.len(),
                        identities
                    }
                )
                .is_none(),
            "duplicate register class"
        );
    }
    let forms = OwnedForms {
        class: schema.form_class,
        identities: direct
            .get(schema.form_class)
            .and_then(|group| group.identities.clone())
            .context("register Form group missing")?,
    };
    let registry = schema
        .registry
        .iter()
        .map(|class| {
            direct
                .remove(class)
                .context("register registry-order class missing")
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        direct.is_empty(),
        "register registry order omits a stored class"
    );
    Ok(RegisterOwnedForms {
        forms,
        direct: registry,
    })
}

pub fn without_forms(kind: &str, row: &Brace) -> Result<Brace> {
    let owned = members(kind, row)?.forms;
    let mut projected = row.clone();
    let [_, _, _, groups @ ..] = projected
        .as_list_mut()
        .context("register descriptor envelope")?
        .as_mut_slice()
    else {
        anyhow::bail!("register descriptor envelope differs");
    };
    let forms = groups
        .iter_mut()
        .find(|group| {
            group
                .as_list()
                .and_then(|group| group.first())
                .and_then(Brace::as_atom)
                == Some(owned.class)
        })
        .context("register Form group missing")?;
    *forms = collection(owned.class, Vec::new());
    Ok(projected)
}

/// The service's existing unreferenced-form scope, in XML property names.
/// This does not infer wire roles for an unmeasured referent.
pub fn references_empty(kind: &str, properties: &Element) -> Result<bool> {
    Ok(layout(kind)
        .context("unknown specialized register Form schema")?
        .references
        .iter()
        .all(|property| properties.child_text(property).is_some_and(str::is_empty)))
}
