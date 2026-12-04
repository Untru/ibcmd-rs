//! Complete portable S1 inputs and publication of its typed service/schema output.
use super::{CONFIG_ROW_PART_BYTES, check::Rows};
use crate::mssql_config_apply::gate::{
    ComparedRow, ConservativeGate, ConservativeInput, ConservativeRow, ConservativeRows,
};
use crate::restructure::{
    extensions::ExtensionInputs,
    plan::{CacheUpdate, Inputs, NameAllocation, Plan, PlanOptions, StagedImage},
    storage,
};
use crate::snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp, logical_stored_row};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::service_cache::{
    CACHE_ORDER, DB_NAMES, DB_NAMES_EXTENSION_PREFIX, DB_NAMES_VERSION, SI_SUFFIX, SI_VERSIONS,
    configuration_rows,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use uuid::Uuid;

/// Native user/security relation identities and their ordered core columns
/// from the two exact File controls. Names are lowered at SQL boundaries.
pub(crate) const ROLE_SECURITY_RELATIONS: [(&str, &[&str]); 4] = [
    (
        "v8users",
        &[
            "id", "name", "descr", "osname", "changed", "rolesid", "show", "data", "eauth",
            "admrole", "ussprh", "email",
        ],
    ),
    ("v8userpwdplcs", &["name", "data"]),
    ("v8usersmatkeys", &["id", "providersh", "matkeysh", "data"]),
    (
        "_usersworkhistory",
        &[
            "_id",
            "_userid",
            "_url",
            "_date",
            "_urlhash",
            "_ecsactivity",
        ],
    ),
];

#[derive(Clone, Debug)]
pub(crate) struct RoleSecurityCensus {
    counts: [u64; ROLE_SECURITY_RELATIONS.len()],
}
impl RoleSecurityCensus {
    /// The readers must verify actual relation identities and definitions
    /// under their backend lock; a missing table never reads as zero.
    pub(crate) fn read(mut read: impl FnMut(&str, &[&str]) -> Result<u64>) -> Result<Self> {
        let mut counts = [0; ROLE_SECURITY_RELATIONS.len()];
        for (index, (table, columns)) in ROLE_SECURITY_RELATIONS.iter().enumerate() {
            counts[index] = read(table, columns)?;
        }
        Ok(Self { counts })
    }
    pub(crate) fn require_empty(&self) -> Result<()> {
        ensure!(
            self.counts.iter().all(|count| *count == 0),
            "Role lifecycle requires the separate assigned-user security transition"
        );
        Ok(())
    }
}

/// Backend readers construct these facts under the physical publication lock.
/// They cannot be supplied or altered by external callers.
#[derive(Clone, Debug)]
pub(crate) struct StructuralFacts {
    source: [u8; 32],
    binding: String,
    predefined_tables: BTreeSet<String>,
    extensions: ExtensionInputs,
    role_security: Option<RoleSecurityCensus>,
    names_version: Uuid,
}
impl StructuralFacts {
    pub(crate) fn verified(
        source: &ConfigurationSnapshot,
        binding: String,
        predefined_tables: BTreeSet<String>,
        extensions: ExtensionInputs,
    ) -> Result<Self> {
        source.validate()?;
        Ok(Self {
            source: source.fingerprint()?,
            binding,
            predefined_tables,
            extensions,
            role_security: None,
            names_version: Uuid::new_v4(),
        })
    }
    pub(crate) fn with_role_security(mut self, role_security: RoleSecurityCensus) -> Self {
        self.role_security = Some(role_security);
        self
    }
    pub(super) fn require_role_lifecycle_scope(
        &self,
        source: &ConfigurationSnapshot,
        binding: &str,
        preserves_assignments: bool,
    ) -> Result<()> {
        self.require_empty_extension_scope(source, binding, "existing Role lifecycle")?;
        let security = self
            .role_security
            .as_ref()
            .context("Role lifecycle lacks a locked complete user-security census")?;
        // The File writer's held full-generation snapshot and the PostgreSQL
        // preservation inventory independently keep these relations intact.
        if !preserves_assignments {
            security.require_empty()?;
        }
        Ok(())
    }
    pub(super) fn require_source(
        &self,
        source: &ConfigurationSnapshot,
        binding: &str,
    ) -> Result<()> {
        ensure!(
            self.source == source.fingerprint()? && self.binding == binding,
            "structural facts belong to a different publication snapshot"
        );
        Ok(())
    }

    pub(super) fn require_dynamic_help_scope(
        &self,
        source: &ConfigurationSnapshot,
        binding: &str,
    ) -> Result<()> {
        self.require_empty_extension_scope(source, binding, "typed dynamic owner Help")
    }

    pub(super) fn require_ordinary_eds_scope(
        &self,
        source: &ConfigurationSnapshot,
        binding: &str,
    ) -> Result<()> {
        self.require_empty_extension_scope(source, binding, "existing EDS service projection")
    }

    pub(super) fn require_enum_order_scope(
        &self,
        source: &ConfigurationSnapshot,
        binding: &str,
    ) -> Result<()> {
        self.require_empty_extension_scope(source, binding, "existing Enum value order")
    }

    pub(super) fn require_retained_root_leaf_scope(
        &self,
        source: &ConfigurationSnapshot,
        binding: &str,
    ) -> Result<()> {
        self.require_empty_extension_scope(source, binding, "retained registry-only root leaf")
    }

    fn require_empty_extension_scope(
        &self,
        source: &ConfigurationSnapshot,
        binding: &str,
        scope: &str,
    ) -> Result<()> {
        self.require_source(source, binding)?;
        ensure!(
            self.extensions.registered == 0
                && self.extensions.adoptions_read
                && self.extensions.adoptions.is_empty()
                && self.extensions.tables.is_empty()
                && self.extensions.schema_busy.is_none(),
            "{scope} requires settled empty extension state"
        );
        Ok(())
    }
}

struct SnapshotRows<'a> {
    source: &'a ConfigurationSnapshot,
}
impl SnapshotRows<'_> {
    fn pairs(&self, names: impl Fn(&str) -> bool) -> Vec<ComparedRow> {
        let old = self
            .source
            .active
            .iter()
            .filter(|r| r.part == 0)
            .map(|r| (r.name.to_lowercase(), r))
            .collect::<BTreeMap<_, _>>();
        self.source
            .staged
            .iter()
            .filter(|r| r.part == 0 && names(&r.name))
            .filter_map(|row| {
                old.get(&row.name.to_lowercase()).map(|active| ComparedRow {
                    name: row.name.clone(),
                    staged: row.bytes.clone(),
                    active: active.bytes.clone(),
                })
            })
            .collect()
    }
}
impl ConservativeRows for SnapshotRows<'_> {
    fn descriptor_pairs(&self) -> Result<Vec<ComparedRow>> {
        Ok(self
            .pairs(crate::mssql_config_apply::model::is_uuid_text)
            .into_iter()
            .filter(|row| row.staged != row.active)
            .collect())
    }
    fn root_pairs(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        Ok(self
            .pairs(|name| name.eq_ignore_ascii_case(configuration_rows::ROOT))
            .into_iter()
            .map(|row| (row.staged, row.active))
            .collect())
    }
    fn active_root(&self) -> Result<Option<Vec<u8>>> {
        Ok(self
            .source
            .active
            .iter()
            .find(|r| r.part == 0 && r.name.eq_ignore_ascii_case(configuration_rows::ROOT))
            .map(|r| r.bytes.clone()))
    }
    fn active_descriptors(&self) -> Result<Vec<(String, Vec<u8>)>> {
        Ok(self
            .source
            .active
            .iter()
            .filter(|r| r.part == 0 && crate::mssql_config_apply::model::is_uuid_text(&r.name))
            .map(|r| (r.name.clone(), r.bytes.clone()))
            .collect())
    }
    fn body_pairs(&self, names: &[&str]) -> Result<Vec<ComparedRow>> {
        let wanted = names
            .iter()
            .map(|n| n.to_lowercase())
            .collect::<HashSet<_>>();
        Ok(self.pairs(|name| wanted.contains(&name.to_lowercase())))
    }
}

fn inputs(source: &ConfigurationSnapshot, facts: &StructuralFacts) -> Result<Inputs> {
    let active = Rows::new(&source.active);
    let staged = Rows::new(&source.staged);
    let params = Rows::new(&source.params);
    let mut out = Inputs {
        schema: source
            .schema_storage
            .iter()
            .find(|r| r.id == 0)
            .context("main schema missing")?
            .current_schema
            .clone(),
        main_names: params.stored(DB_NAMES).context("Params.DBNames missing")?,
        predefined_tables: facts.predefined_tables.clone(),
        root_row: active
            .stored(configuration_rows::ROOT)
            .context("active root missing")?,
        staged: StagedImage {
            old_files: source
                .active
                .iter()
                .map(|r| r.name.to_lowercase())
                .collect(),
            new_files: source
                .staged
                .iter()
                .map(|r| r.name.to_lowercase())
                .collect(),
            old_descriptors: super::logical_rows(&source.active)
                .into_iter()
                .filter(|(n, _)| crate::mssql_config_apply::model::is_uuid_text(n))
                .collect(),
            new_descriptors: super::logical_rows(&source.staged)
                .into_iter()
                .filter(|(n, _)| crate::mssql_config_apply::model::is_uuid_text(n))
                .collect(),
            deleted: staged.stored(configuration_rows::DELETED),
        },
        extensions: facts.extensions.clone(),
        ..Inputs::default()
    };
    out.objects = out.staged.old_descriptors.clone();
    for row in source.params.iter().filter(|r| r.part == 0) {
        let name = &row.name;
        if name
            .to_ascii_lowercase()
            .starts_with(&DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase())
        {
            out.extension_names.push((
                name.clone(),
                params.stored(name).context("extension DBNames vanished")?,
            ));
        }
        if name.to_ascii_lowercase().ends_with(SI_SUFFIX) || name.eq_ignore_ascii_case(SI_VERSIONS)
        {
            out.cache_rows.push((
                name.clone(),
                params.stored(name).context("service cache vanished")?,
            ));
            out.cache_sizes
                .insert(name.clone(), i64::try_from(row.data_size)?);
        }
    }
    Ok(out)
}

fn conservative(
    source: &ConfigurationSnapshot,
) -> Result<crate::mssql_config_apply::gate::GateVerdict> {
    let meta = |rows: &[StoredRow]| -> Result<Vec<ConservativeRow>> {
        rows.iter()
            .map(|row| {
                Ok(ConservativeRow {
                    name: row.name.clone(),
                    part: i32::try_from(row.part)?,
                    sha256: format!("{:x}", Sha256::digest(&row.bytes)),
                })
            })
            .collect()
    };
    let staged = meta(&source.staged)?;
    let active = meta(&source.active)?
        .into_iter()
        .map(|row| (row.key(), row))
        .collect::<HashMap<_, _>>();
    let empty = HashSet::new();
    let kinds = HashMap::new();
    ConservativeGate::default().check_rows(&ConservativeInput {
        rows: &SnapshotRows { source },
        staged: &staged,
        active: &active,
        accepted_new_rows: &empty,
        accepted_owner_descriptors: &empty,
        accepted_palette_version: false,
        accepted_optional_leaf_bodies: &empty,
        new_object_kinds: &kinds,
        consumed_rows: &empty,
        removed_rows: &empty,
    })
}

pub(super) fn decide(
    source: &ConfigurationSnapshot,
    binding: &str,
    facts: &StructuralFacts,
    check: &crate::apply_check::Verdict,
    name_allocation: NameAllocation,
) -> Result<Plan> {
    facts.require_source(source, binding)?;
    let conservative = conservative(source)?;
    let input = inputs(source, facts)?;
    // Exact-build numbering is relevant when the structural transition adds
    // ledger identities. The same typed planner still handles transitions
    // that do not allocate names; unsupported new-name scopes are refused
    // by the exact allocator before publication.
    use crate::apply_check::s1::{S1Operation, classify};
    let name_allocation = if classify(check).operations.iter().any(|operation| {
        matches!(
            operation,
            S1Operation::AddAttribute { .. }
                | S1Operation::AddObject { .. }
                | S1Operation::AddTabularSection { .. }
                | S1Operation::AddSectionAttribute { .. }
        )
    }) {
        name_allocation
    } else {
        NameAllocation::default()
    };
    let options = PlanOptions {
        names_version: Some(facts.names_version.to_string()),
        name_allocation,
        ..PlanOptions::default()
    };
    let (verdict, plan) =
        crate::restructure::s1::decide_plan(conservative, check, &input, &options);
    ensure!(
        !verdict.restructuring_required,
        "shared S1 admission refused: {:?}",
        verdict.blockers
    );
    plan.context("shared S1 decision produced no complete structural plan")
}

/// Preserve exact native cache header policy across arbitrary transport parts.
pub(super) fn replace(
    rows: &mut Vec<StoredRow>,
    name: &str,
    bytes: &[u8],
    set_creation: bool,
    now: &StoredTimestamp,
) -> Result<()> {
    let originals = rows
        .iter()
        .filter(|r| r.name.eq_ignore_ascii_case(name))
        .cloned()
        .collect::<Vec<_>>();
    let first = originals
        .iter()
        .find(|r| r.part == 0)
        .with_context(|| format!("planned service row {name} was not read"))?;
    rows.retain(|r| !r.name.eq_ignore_ascii_case(name));
    let chunks = if bytes.is_empty() {
        vec![&[][..]]
    } else {
        bytes.chunks(CONFIG_ROW_PART_BYTES).collect()
    };
    for (part, chunk) in chunks.into_iter().enumerate() {
        let part = u32::try_from(part)?;
        let header = originals.iter().find(|r| r.part == part).unwrap_or(first);
        rows.push(StoredRow {
            name: first.name.clone(),
            part,
            creation: if set_creation {
                now.clone()
            } else {
                header.creation.clone()
            },
            modified: now.clone(),
            attributes: header.attributes,
            data_size: u64::try_from(bytes.len())?,
            bytes: chunk.to_vec(),
        });
    }
    Ok(())
}

pub(super) fn publish(
    output: &mut ConfigurationSnapshot,
    plan: &Plan,
    now: &StoredTimestamp,
) -> Result<()> {
    replace(
        &mut output.params,
        DB_NAMES,
        &plan.new_names_row,
        false,
        now,
    )?;
    replace(
        &mut output.params,
        DB_NAMES_VERSION,
        &plan.names_version_row,
        false,
        now,
    )?;
    for cache in &plan.caches {
        replace(
            &mut output.params,
            &cache.row_name,
            &cache.row,
            cache.set_creation,
            now,
        )?;
    }
    output.published_schema = plan.new_schema.clone();
    let main = output
        .schema_storage
        .iter_mut()
        .find(|r| r.id == 0)
        .context("main schema missing")?;
    main.status = storage::STATUS_IDLE;
    main.current_schema = plan.new_schema.clone();
    main.new_generation_created = storage::EMPTY_GENERATION.to_vec();
    main.new_generation_dropped = storage::EMPTY_GENERATION.to_vec();
    Ok(())
}

/// Synchronize the already source-bound structural plan with the whole
/// publication's final cache epoch. Preserve typed structural cache edits
/// (and their descriptions); unchanged known payloads receive the same new
/// headers as the changed ones. The standalone planner's diagnostic/skip
/// behavior is not modified.
pub(super) fn bind_epoch_caches(plan: &mut Plan, params: &[StoredRow]) -> Result<()> {
    let mut seen = BTreeSet::new();
    ensure!(
        plan.caches
            .iter()
            .all(|c| seen.insert(c.row_name.to_ascii_lowercase())),
        "duplicate structural cache update"
    );
    for name in CACHE_ORDER.iter().copied().chain([SI_VERSIONS]) {
        let bytes = logical_stored_row("Params", params, name)?
            .context("final structural cache missing")?;
        let set_creation = name != SI_VERSIONS;
        if let Some(cache) = plan
            .caches
            .iter_mut()
            .find(|c| c.row_name.eq_ignore_ascii_case(name))
        {
            cache.row = bytes;
            cache.set_creation = set_creation;
        } else {
            plan.caches.push(CacheUpdate {
                row_name: name.into(),
                row: bytes,
                what: "renew native service epoch".into(),
                set_creation,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
