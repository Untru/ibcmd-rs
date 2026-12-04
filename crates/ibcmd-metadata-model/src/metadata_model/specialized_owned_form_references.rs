//! Exact schema-owned reference extraction and projection for specialized
//! owner descriptor families. Non-nil unmeasured roles never disappear.

use super::brace::Brace;
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::service_cache::OwnedFormRole;
use ibcmd_schema::owned_form_references::{Field, Layout, Role, layout};
pub use ibcmd_schema::owned_form_references::{declared_property, measured_property};
use std::collections::BTreeMap;

fn owner_record(row: &Brace) -> Result<&[Brace]> {
    let [version, owner, ..] = row.as_list().context("specialized Form owner envelope")? else {
        anyhow::bail!("specialized Form owner envelope differs");
    };
    ensure!(
        version.as_atom() == Some("1"),
        "unknown specialized Form owner envelope"
    );
    owner.as_list().context("specialized Form owner record")
}

type Values<'a> = Vec<(&'static Field, Option<&'a str>)>;

fn field_values<'a>(kind: &str, row: &'a Brace) -> Result<(Layout, Values<'a>)> {
    let owner = owner_record(row)?;
    let revision = owner
        .first()
        .and_then(Brace::as_atom)
        .context("specialized Form owner revision")?;
    let schema = layout(kind, revision).context("unknown specialized Form owner revision")?;
    ensure!(
        owner.len() == schema.width,
        "specialized Form owner width differs"
    );
    let fields: Values<'a> = schema
        .fields
        .iter()
        .map(|field| {
            let id = owner
                .get(schema.offset + field.slot)
                .and_then(Brace::as_atom)
                .context("specialized Form reference is not an identity")?;
            let parsed = uuid::Uuid::parse_str(id)?;
            ensure!(
                parsed.to_string() == id,
                "noncanonical specialized Form reference"
            );
            ensure!(
                parsed.is_nil() || field.role.is_some(),
                "unmeasured specialized Form role {}",
                field.property
            );
            Ok((field, (!parsed.is_nil()).then_some(id)))
        })
        .collect::<Result<_>>()?;
    for (field, id) in &fields {
        if let (Some(primary), Some(id)) = (field.alias_of, id) {
            ensure!(
                fields
                    .iter()
                    .any(|(field, value)| field.property == primary && *value == Some(*id)),
                "unmeasured isolated or different-identity specialized Form alias {}",
                field.property
            );
        }
    }
    Ok((schema, fields))
}

fn role(role: Role) -> OwnedFormRole {
    match role {
        Role::List => OwnedFormRole::List,
        Role::RegisterRecord => OwnedFormRole::RegisterRecord,
        Role::SettingsLoad => OwnedFormRole::SettingsLoad,
        Role::SettingsSave => OwnedFormRole::SettingsSave,
    }
}

pub fn roles(
    kind: &str,
    row: &Brace,
    declared: &[String],
) -> Result<BTreeMap<String, OwnedFormRole>> {
    let mut roles = BTreeMap::new();
    for (field, id) in field_values(kind, row)?.1 {
        if let Some(id) = id {
            ensure!(
                declared.iter().any(|value| value == id),
                "specialized Form reference is outside its declaring Form collection"
            );
            let actual = role(field.role.context("unmeasured specialized Form role")?);
            ensure!(
                roles
                    .insert(id.to_owned(), actual)
                    .is_none_or(|prior| prior == actual),
                "unmeasured specialized Form role collision"
            );
        }
    }
    Ok(roles)
}

pub fn without_references(kind: &str, row: &Brace) -> Result<Brace> {
    let (schema, _) = field_values(kind, row)?;
    let mut projected = row.clone();
    let [_, owner, ..] = projected
        .as_list_mut()
        .context("specialized Form owner envelope")?
        .as_mut_slice()
    else {
        anyhow::bail!("specialized Form owner envelope differs");
    };
    let owner = owner
        .as_list_mut()
        .context("specialized Form owner record")?;
    for field in schema.fields.iter().filter(|field| field.role.is_some()) {
        owner[schema.offset + field.slot] = Brace::nil_uuid();
    }
    Ok(projected)
}

pub fn references_changed(kind: &str, old: &Brace, new: &Brace) -> Result<bool> {
    let (_, old) = field_values(kind, old)?;
    let (_, new) = field_values(kind, new)?;
    Ok(old != new)
}
