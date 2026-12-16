//! One independently measured omission of a retained Catalog text template.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    ObjectXml,
    bodies_rows::body_row_suffix,
    common::Template,
    export::{ExportContext, decode_object, names::owned_groups},
    objects::parts::Compat,
    root::export::configuration_service_facts,
};
use ibcmd_module_blob::{DeletedEntryKind, parse_deleted_plain};
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::parse_root_plain,
    service_cache::{CATALOG_KIND, ScalarTemplateKind, configuration_rows as service},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, validate_retained_scalar_template_body,
};
use ibcmd_schema::metadata_kind::TEMPLATE_KIND;
use uuid::Uuid;

use super::check::{Rows, inventory, is_service};
use crate::snapshot::ConfigurationSnapshot;

#[derive(Clone, Debug)]
pub(crate) struct RetainedTemplateOmission {
    body: String,
    source: [u8; 32],
}

impl RetainedTemplateOmission {
    pub(super) fn body(&self) -> &str {
        &self.body
    }

    pub(super) fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            source.fingerprint()? == self.source,
            "retained Template omission proof changed"
        );
        Ok(())
    }
}

/// A dispatch hint only. Publication rederives and binds the actual deleted row.
pub(crate) fn candidate_template_body(marker: &[u8]) -> Result<Option<(String, Uuid)>> {
    let entries = parse_deleted_plain(marker)?;
    let [(body, flag)] = entries.as_slice() else {
        return Ok(None);
    };
    let Some((descriptor, suffix)) = body.rsplit_once('.') else {
        return Ok(None);
    };
    if DeletedEntryKind::from_wire(*flag) != Some(DeletedEntryKind::PhysicalRow)
        || Some(suffix) != body_row_suffix(TEMPLATE_KIND)
    {
        return Ok(None);
    }
    let Ok(descriptor) = Uuid::parse_str(descriptor) else {
        return Ok(None);
    };
    Ok((!descriptor.is_nil()).then(|| (body.to_ascii_lowercase(), descriptor)))
}

pub(crate) fn retained_template_omission(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<RetainedTemplateOmission>> {
    let state = source.validate_for_portable_apply()?;
    let old = Rows::new(&source.active)?;
    let stage = Rows::new(&source.staged)?;
    let Some(marker) = stage.plain(service::DELETED)? else {
        return Ok(None);
    };
    let Some((body, descriptor)) = candidate_template_body(&marker)? else {
        return Ok(None);
    };
    let descriptor_name = descriptor.to_string();
    let root = parse_root_plain(&old.plain(service::ROOT)?.context("missing active root")?)?;
    let root_descriptor = parse_row_strict(
        &old.plain(&root.configuration_uuid)?
            .context("missing active Configuration descriptor")?,
    )?;
    let facts = configuration_service_facts(&root_descriptor)?;
    if facts
        .children
        .iter()
        .any(|(_, ids)| ids.contains(&descriptor_name))
    {
        // Top-level objects such as Catalog ObjectModule retain their own route.
        return Ok(None);
    }
    let mut owners = Vec::new();
    for (kind, ids) in &facts.children {
        for owner in ids {
            let row = old
                .plain(owner)?
                .context("missing declared active object")?;
            for group in owned_groups(&parse_row_strict(&row)?) {
                if group.kind == TEMPLATE_KIND {
                    owners.extend(
                        group
                            .members
                            .iter()
                            .filter(|id| *id == &descriptor_name)
                            .map(|_| (kind, owner)),
                    );
                }
            }
        }
    }
    let [(kind, owner)] = owners.as_slice() else {
        ensure!(owners.is_empty(), "ambiguous retained Template ownership");
        return Ok(None);
    };
    ensure!(
        kind.as_str() == CATALOG_KIND,
        "retained Template is not owned by a Catalog"
    );
    let descriptor_row = parse_row_strict(
        &old.plain(&descriptor_name)?
            .context("missing active Template descriptor")?,
    )?;
    let (version, compat) = match profile {
        BootstrapProfile::Platform83 => ("2.20", Compat(8, 3, 27)),
        BootstrapProfile::Platform85 => ("2.21", Compat(8, 5, 1)),
        BootstrapProfile::Platform854 => ("2.22", Compat(8, 5, 4)),
    };
    let template = decode_object(
        TEMPLATE_KIND,
        &descriptor_row,
        &ExportContext {
            names: Default::default(),
            version: version.to_owned(),
            compat,
        },
    )?;
    let uuid = template
        .attr("uuid")
        .context("missing active Template UUID")?;
    let name = template
        .path(&["Properties", "Name"])
        .context("missing active Template name")?;
    let template = Template::from_xml(&ObjectXml {
        element: &template,
        kind: TEMPLATE_KIND,
        uuid: uuid.to_owned(),
        name: name.text.clone(),
        path: Path::new(""),
    })?;
    ensure!(
        Uuid::parse_str(&template.header.uuid)? == descriptor
            && ScalarTemplateKind::from_native_code(template.template_type)
                == Some(ScalarTemplateKind::Text),
        "retained Catalog Template is not a bound TextDocument"
    );
    let suffix = body_row_suffix(TEMPLATE_KIND).context("missing stored Template body name")?;
    validate_retained_scalar_template_body(
        ScalarTemplateKind::Text,
        suffix,
        &old.stored(&body)
            .context("missing active text template body")?,
    )?;
    ensure!(
        state.active.is_some()
            && state.staged.is_some()
            && old.contains(owner)
            && !stage.contains(&body)
            && stage
                .names()
                .all(|name| is_service(name) || name == service::DELETED)
            && old
                .names()
                .chain(stage.names())
                .all(|name| name != service::DYNAMIC_MARKER
                    && !name.contains(service::DYNAMIC_ALIAS_INFIX)),
        "retained Catalog text template requires an isolated ordinary omission"
    );
    for name in [service::ROOT, service::VERSION] {
        if let Some(restaged) = stage.stored(name) {
            ensure!(
                old.stored(name).as_deref() == Some(restaged.as_slice()),
                "retained Template omission changes a configuration service payload"
            );
        }
    }
    let before = old.versions()?;
    let after = stage.versions()?;
    inventory(&old, None, &before, Some(profile))?;
    inventory(&old, Some(&stage), &after, Some(profile))?;
    let nonnil_stamp = |stamp: &String| Uuid::parse_str(stamp).is_ok_and(|id| !id.is_nil());
    ensure!(
        [&descriptor_name, *owner, &body]
            .iter()
            .all(|name| before.entries.get(name.as_str()).is_some_and(nonnil_stamp))
            && before.entries.len() == after.entries.len() + 1
            && !after.entries.contains_key(&body)
            && before.entries.iter().all(|(name, before)| {
                name == &body
                    || after.entries.get(name).is_some_and(|after| {
                        before == after || (is_service(name) && nonnil_stamp(after))
                    })
            }),
        "retained Catalog text template versions must retain all other object rows"
    );
    Ok(Some(RetainedTemplateOmission {
        body,
        source: source.fingerprint()?,
    }))
}
