//! Locked publication of a measured retained EDS Table Field transition.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::roles::{RowName, parse_row_name};
use ibcmd_metadata_model::metadata_model::{
    external_data_source_children::{
        RetainedTableFieldChange, is_retained_table_descriptor, retained_table_field_change,
        root_children,
    },
    root::export::configuration_service_facts,
};
use ibcmd_module_blob::parse_deleted_plain;
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::{inflate_complete_row, parse_root_plain},
    names::deflate,
    schema::external_data_source_layout as eds,
    service_cache::{CACHE_ORDER, SI_SUFFIX, SI_VERSIONS, configuration_rows as service},
};
use ibcmd_restructure_engine::{
    restructure::bootstrap::{
        BootstrapProfile, ExistingEdsFieldInput, ServiceRow, decode_eds_owner_vector,
        encode_eds_owner_vector, project_existing_eds_field,
    },
    si,
};
use uuid::Uuid;

use super::{
    ExistingStructuralBuild,
    check::{Rows, inventory, is_service},
    structural,
};
use crate::snapshot::{ConfigurationSnapshot, StoredTimestamp};

#[derive(Clone, Debug)]
pub(crate) struct EdsPublication {
    params: Vec<ServiceRow>,
    epoch: Vec<u8>,
    owner: ServiceRow,
    vector: Vec<u8>,
}

fn packed(rows: &Rows<'_>) -> Result<BTreeMap<String, Vec<u8>>> {
    rows.names()
        .map(|name| {
            Ok((
                name.clone(),
                rows.stored(name).context("held EDS row disappeared")?,
            ))
        })
        .collect()
}

impl EdsPublication {
    /// The File backend supplies the physical source under its descriptor lock.
    pub(crate) fn plan(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        build: Option<ExistingStructuralBuild>,
    ) -> Result<Option<Self>> {
        Self::plan_field(source, profile, build, false)
    }

    pub(crate) fn plan_postgres_append(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        build: Option<ExistingStructuralBuild>,
    ) -> Result<Option<Self>> {
        Self::plan_field(source, profile, build, true)
    }

    fn plan_field(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        build: Option<ExistingStructuralBuild>,
        postgres_append: bool,
    ) -> Result<Option<Self>> {
        let active = Rows::new(&source.active)?;
        let staged = Rows::new(&source.staged)?;
        let members = staged
            .names()
            .filter(|name| {
                !is_service(name)
                    && (!postgres_append
                        || name.as_str() != service::DELETED && !active.same_bytes(&staged, name))
            })
            .collect::<Vec<_>>();
        let [table] = members.as_slice() else {
            return Ok(None);
        };
        if !matches!(parse_row_name(table), RowName::Descriptor(_)) || !active.contains(table) {
            return Ok(None);
        }
        let old_table = active.stored(table).context("missing active descriptor")?;
        let new_table = staged.stored(table).context("missing staged descriptor")?;
        if old_table == new_table {
            return Ok(None);
        }
        let old_plain = inflate_complete_row(&old_table)?;
        let old_tree = parse_row_strict(&old_plain)?;
        if !is_retained_table_descriptor(&old_tree, table) {
            return Ok(None);
        }
        let new_plain = inflate_complete_row(&new_table)?;
        if old_plain == new_plain {
            return Ok(None);
        }
        if postgres_append {
            let change =
                retained_table_field_change(&old_tree, &parse_row_strict(&new_plain)?, table)?;
            let appended = matches!(change, Some(RetainedTableFieldChange::Append(_)));
            ensure!(
                appended,
                "PostgreSQL EDS publication requires one appended Field"
            );
            if let Some(marker) = staged.plain(service::DELETED)? {
                ensure!(
                    parse_deleted_plain(&marker)?.is_empty(),
                    "PostgreSQL EDS Field append has a nonempty deletion marker"
                );
            }
            for name in staged.names().filter(|name| {
                name.as_str() != table.as_str()
                    && name.as_str() != service::DELETED
                    && !is_service(name)
            }) {
                ensure!(
                    active.same_row_parts(&staged, name),
                    "PostgreSQL EDS Field append changes unrelated row {name}"
                );
            }
        }
        let root = parse_root_plain(
            &active
                .plain(service::ROOT)?
                .context("missing active root")?,
        )?;
        let configuration = parse_row_strict(
            &active
                .plain(&root.configuration_uuid)?
                .context("missing active Configuration descriptor")?,
        )?;
        let facts = configuration_service_facts(&configuration)?;
        let Some((_, owners)) = facts.children.iter().find(|(kind, _)| kind == eds::KIND) else {
            return Ok(None);
        };
        let mut owner = None;
        let mut declared = BTreeSet::new();
        for id in owners {
            let uuid = Uuid::parse_str(id)?;
            ensure!(
                !uuid.is_nil() && declared.insert(uuid),
                "invalid held EDS owner census"
            );
            let descriptor = active
                .plain(id)?
                .context("missing declared EDS descriptor")?;
            let (_, tables) = root_children(std::str::from_utf8(&descriptor)?)?;
            if tables.iter().any(|child| child == *table) {
                ensure!(
                    owner.replace(uuid).is_none(),
                    "held EDS Table has multiple owners"
                );
            }
        }
        let Some(owner) = owner else {
            return Ok(None);
        };
        ensure!(
            build.is_some_and(|build| build.profile() == profile),
            "File EDS Field publication requires an exact target build (8.3.27.2214 or 8.5.1.1529)"
        );
        ensure!(
            root.is_unsigned(),
            "signed EDS publication is not represented"
        );
        ensure!(
            active.same_attributes(&staged, table)
                && [service::ROOT, service::VERSION].iter().all(|name| {
                    if postgres_append {
                        active.same_row_parts(&staged, name)
                    } else {
                        active.same_bytes(&staged, name) && active.same_attributes(&staged, name)
                    }
                })
                && active.same_attributes(&staged, service::VERSIONS),
            "File EDS Field stage changes descriptor or service storage identity"
        );
        let prior = active.versions()?;
        let next = staged.versions()?;
        if postgres_append {
            inventory(&active, None, &prior, Some(profile))?;
            inventory(&active, Some(&staged), &next, Some(profile))?;
        }
        let active_generation = Uuid::parse_str(&prior.generation)?;
        let new_generation = Uuid::parse_str(&next.generation)?;
        ensure!(
            !active_generation.is_nil()
                && !new_generation.is_nil()
                && active_generation != new_generation
                && prior.entries.keys().eq(next.entries.keys()),
            "File EDS Field stage has unrepresented generation or versions membership"
        );
        let changed = prior
            .entries
            .iter()
            .filter(|(name, version)| &next.entries[*name] != *version)
            .map(|(name, _)| name.as_str())
            .collect::<BTreeSet<_>>();
        let expected = prior
            .entries
            .keys()
            .map(String::as_str)
            .filter(|name| *name == table.as_str() || is_service(name))
            .collect::<BTreeSet<_>>();
        ensure!(
            (if postgres_append {
                changed.is_subset(&expected)
            } else {
                changed == expected
            }) && changed.contains(table.as_str())
                && !Uuid::parse_str(&prior.entries[*table])?.is_nil()
                && changed.iter().all(|name| {
                    Uuid::parse_str(&next.entries[*name]).is_ok_and(|id| !id.is_nil())
                }),
            "File EDS Field stage must advance exactly the retained Table and present service stamps"
        );
        let params = Rows::new(&source.params)?;
        let files = Rows::new(&source.files)?;
        let inventory = CACHE_ORDER
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        ensure!(
            params
                .names()
                .filter(|name| name.ends_with(SI_SUFFIX))
                .eq(inventory.iter()),
            "File EDS Field publication requires the complete measured SI cache inventory"
        );
        let epoch = params
            .stored(SI_VERSIONS)
            .context("missing held File SI cache epoch")?;
        let previous = files
            .stored(eds::FILE_OWNER_VECTOR)
            .context("missing held File EDS owner vector")?;
        let (vector_owners, vector_generation) = decode_eds_owner_vector(&previous)?;
        ensure!(
            vector_owners.is_subset(&declared) && vector_generation == active_generation,
            "held File EDS owner vector differs from the active generation or declared owners"
        );
        let before = packed(&active)?;
        let mut effective = before.clone();
        effective.insert((*table).clone(), new_table);
        let projection = project_existing_eds_field(&ExistingEdsFieldInput {
            before: &before,
            effective: &effective,
            params: &packed(&params)?,
            files: &packed(&files)?,
            owner,
            profile,
        })?;
        ensure!(
            projection.field.is_some(),
            "File EDS Field stage has no measured retained Field change"
        );
        let owner_name = format!("{}{owner}_{}", eds::FILE_OWNER_PREFIX, Uuid::nil());
        Ok(Some(Self {
            params: projection.params,
            epoch: si::renew_cache_versions(&epoch)?,
            owner: ServiceRow {
                name: owner_name,
                bytes: deflate(&projection.owner_after)?,
            },
            vector: encode_eds_owner_vector(&BTreeSet::from([owner]), new_generation)?,
        }))
    }

    pub(super) fn publish(
        &self,
        output: &mut ConfigurationSnapshot,
        now: &StoredTimestamp,
    ) -> Result<()> {
        for row in &self.params {
            structural::replace(&mut output.params, &row.name, &row.bytes, true, now)?;
        }
        structural::replace(&mut output.params, SI_VERSIONS, &self.epoch, false, now)?;
        for row in &mut output.params {
            if CACHE_ORDER
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&row.name))
            {
                row.creation = now.clone();
                row.modified = now.clone();
            }
        }
        structural::replace(
            &mut output.files,
            &self.owner.name,
            &self.owner.bytes,
            true,
            now,
        )?;
        structural::replace(
            &mut output.files,
            eds::FILE_OWNER_VECTOR,
            &self.vector,
            false,
            now,
        )?;
        Ok(())
    }
}
