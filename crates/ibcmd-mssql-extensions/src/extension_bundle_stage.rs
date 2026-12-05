//! Pure complete-bundle staging proposal. No SQL, file writes, creation of
//! registry rows or activation. A physical adapter must supply one held
//! generation and verify its source/semantic and publication gates separately.

use crate::{
    cas::{
        CasGraphError, CasHash, CasManifest, CasStorageRow, cancellation, verify_complete_cas_graph,
    },
    mssql_extension_stage::{
        ExtensionStageError as Error, ExtensionStagePlan, ExtensionStageRow,
        prepare_extension_stage,
    },
    registry::{
        NativeRegistryEntry, all_local_active_roots, empty_file_master_node,
        has_empty_security_profile_marker,
    },
    resources,
};
use ibcmd_schema::extension_registry::ExtensionCreationProfile;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path},
};

/// The same portable child-name rule used by directory bundle export. Never
/// rename an extension to make a filesystem accept it.
pub fn validate_bundle_name(name: &str) -> Result<(), Error> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(*prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if !name.is_empty()
        && name != "."
        && name != ".."
        && name.trim_end_matches([' ', '.']) == name
        && !name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
        && !device
        && matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
        && Path::new(name).components().count() == 1
    {
        Ok(())
    } else {
        Err(gate(format!(
            "extension name {name:?} is not a portable directory name"
        )))
    }
}

fn gate(reason: impl Into<String>) -> Error {
    Error::SafetyGate(reason.into())
}

fn cas_error(error: CasGraphError) -> Error {
    match error {
        CasGraphError::Interrupted(message) => Error::Interrupted(message),
        error @ (CasGraphError::AllocationFailed { .. }
        | CasGraphError::ResourceBudgetExceeded { .. }) => Error::Resource(error.to_string()),
        other => Error::InvalidConfigInfo(other.to_string()),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BundleBackend {
    File,
    Postgres,
    Mssql,
}

/// Exact captured row version; these backend encodings are not interchangeable.
/// No new epoch is allocated by ConfigCASSave staging.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RegistryEpoch {
    File {
        row_version: [u8; 16],
        record_counter: u32,
    },
    Postgres(i32),
    Mssql([u8; 8]),
}

/// Exact captured registry clock. SQL adapters must provide their canonical
/// timestamp projection; this plan neither rewrites nor interprets clocks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RegistryClock {
    File([u8; 7]),
    Postgres(String),
    Mssql(String),
}

/// Complete ordinary registry row and its exact, assembled active CAS graph.
/// The backend must independently admit physical table layout, visibility,
/// multipart framing and the storage lock before constructing this evidence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BundleMemberCapture {
    pub physical_id: [u8; 16],
    pub name: String,
    pub order: i64,
    pub purpose: i64,
    pub scope: i64,
    pub distributed: bool,
    pub epoch: RegistryEpoch,
    pub update_time: RegistryClock,
    pub master_node: String,
    pub zipped_info: Vec<u8>,
    pub active_rows: Vec<CasStorageRow>,
}

/// Complete preimage supplied by one protected backend reader. Generation
/// identities are the backend adapter's independently computed exact target
/// and base preimage SHA-256s, including physical metadata outside the logical
/// CAS assembly. They must be recomputed under the same publication lock;
/// this pure proposal cannot establish that a lock was acquired.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BundleCapture {
    pub backend: BundleBackend,
    pub profile: ExtensionCreationProfile,
    pub target_generation: [u8; 32],
    pub base_generation: [u8; 32],
    /// Exact active stage table row census. The first measured batch scope
    /// is empty; replacing or merging a pre-existing stage remains separate.
    pub staged_rows: usize,
    pub members: Vec<BundleMemberCapture>,
}

/// The complete compiled logical content for one named directory. It contains
/// no `configinfo`: only the target's captured identity can supply that row.
/// The caller still owes complete source comparison and nonstructural/physical
/// transition admission. This type alone is not permission to stage SQL.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BundleChild {
    pub name: String,
    pub content_rows: Vec<ExtensionStageRow>,
}

struct MemberGraph {
    root: CasHash,
    manifest: CasManifest,
}

/// Complete scope admission before the caller begins compiling any child.
/// Construction reads no paths and performs no storage I/O.
pub struct BundlePreflight {
    capture: BundleCapture,
    graphs: Vec<MemberGraph>,
    names: BTreeSet<String>,
}

pub struct BundleStage {
    name: String,
    plan: ExtensionStagePlan,
}

impl BundleStage {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn plan(&self) -> &ExtensionStagePlan {
        &self.plan
    }
}

/// One whole ConfigCASSave proposal; its changed namespaces must never be
/// executed as independent per-extension commits. An empty stages list is
/// a verified no-op proposal and must not create a new physical generation.
pub struct BundleStagePlan {
    preimage: BundleCapture,
    stages: Vec<BundleStage>,
    unchanged: Vec<String>,
    physical: Vec<PhysicalRowLocator>,
}

struct PhysicalRowLocator {
    file_name: String,
    stage: usize,
    row: usize,
}

/// Borrowed rows of the one complete empty-stage postimage. No second copy of
/// the compiled packed payloads is needed by a backend's atomic writer.
pub struct BundlePhysicalStageRow<'a> {
    pub file_name: &'a str,
    pub row: &'a ExtensionStageRow,
}

fn names(values: impl IntoIterator<Item = String>) -> Result<BTreeSet<String>, Error> {
    let mut exact = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for name in values {
        resources::check()?;
        validate_bundle_name(&name)?;
        if !folded.insert(folded_storage_name(&name)) || !exact.insert(name) {
            return Err(gate("duplicate or case-aliased extension bundle names"));
        }
    }
    Ok(exact)
}

/// SQL Server ordinary storage keys compare trailing ASCII spaces as equal.
/// Use the conservative shared comparison on all three physical backends
/// without altering the original name that will actually be published.
fn folded_storage_name(name: &str) -> String {
    name.trim_end_matches(' ').to_lowercase()
}

fn bind_shared_address<'a>(
    known: &mut BTreeMap<CasHash, &'a [u8]>,
    hash: CasHash,
    bytes: &'a [u8],
) -> Result<(), Error> {
    resources::check()?;
    match known.entry(hash) {
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(bytes);
        }
        std::collections::btree_map::Entry::Occupied(entry) => {
            if *entry.get() != bytes {
                return Err(gate(
                    "same CAS address names different packed bytes across bundle peers",
                ));
            }
        }
    }
    Ok(())
}

/// One content address denotes one exact packed stream throughout the
/// protected active census and proposed stages. Borrow existing payloads;
/// don't materialize a duplicate corpus or infer equality from SHA-1 alone.
fn require_shared_addresses(
    active: &[BundleMemberCapture],
    stages: &[BundleStage],
) -> Result<(), Error> {
    let mut known = BTreeMap::new();
    for member in active {
        for row in &member.active_rows {
            bind_shared_address(&mut known, row.hash, &row.packed)?;
        }
    }
    for member in stages {
        for row in member.plan.rows() {
            let hash = CasHash::for_packed_bytes_checked(&row.binary_data, &mut cancellation)
                .map_err(cas_error)?;
            bind_shared_address(&mut known, hash, &row.binary_data)?;
        }
    }
    Ok(())
}

fn require_epoch(backend: BundleBackend, member: &BundleMemberCapture) -> Result<(), Error> {
    let valid = match (backend, &member.epoch, &member.update_time) {
        (
            BundleBackend::File,
            RegistryEpoch::File {
                row_version,
                record_counter,
            },
            RegistryClock::File(_),
        ) => row_version != &[0; 16] && *record_counter != 0,
        (
            BundleBackend::Postgres,
            RegistryEpoch::Postgres(epoch),
            RegistryClock::Postgres(clock),
        ) => *epoch > 0 && !clock.is_empty() && !clock.chars().any(char::is_control),
        (BundleBackend::Mssql, RegistryEpoch::Mssql(epoch), RegistryClock::Mssql(clock)) => {
            epoch != &[0; 8] && !clock.is_empty() && !clock.chars().any(char::is_control)
        }
        _ => false,
    };
    if !valid || !empty_file_master_node(&member.master_node) {
        return Err(gate(format!(
            "unbound or nonlocal registry preimage for {:?}",
            member.name
        )));
    }
    Ok(())
}

fn normalize(capture: &mut BundleCapture) -> Result<(), Error> {
    resources::check()?;
    capture.members.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    for member in &mut capture.members {
        resources::check()?;
        member.active_rows.sort_unstable_by_key(|row| row.hash);
    }
    Ok(())
}

fn active_graph(
    member: &BundleMemberCapture,
    root: CasHash,
    profile: ExtensionCreationProfile,
) -> Result<MemberGraph, Error> {
    let mut rows = BTreeMap::new();
    for row in &member.active_rows {
        resources::check()?;
        if rows.insert(row.hash, row.packed.as_slice()).is_some() {
            return Err(gate("duplicate captured active CAS address"));
        }
    }
    let packed = rows
        .get(&root)
        .ok_or_else(|| gate("captured active CAS root is absent"))?;
    let manifest =
        CasManifest::decode_for_admission(packed, &mut cancellation).map_err(cas_error)?;
    if manifest.identity().configuration_id.is_nil() {
        return Err(gate(
            "captured active CAS manifest has a nil configuration identity",
        ));
    }
    if ExtensionCreationProfile::from_storage_format(manifest.identity().storage_format)
        != Some(profile)
    {
        return Err(gate(
            "captured active CAS profile differs from explicit bundle profile",
        ));
    }
    let mut logical_names = BTreeSet::new();
    for entry in manifest.entries() {
        resources::check()?;
        let folded = folded_storage_name(&entry.logical_name);
        if folded.is_empty() || folded == "configinfo" || !logical_names.insert(folded) {
            return Err(gate("ambiguous active extension logical names"));
        }
    }
    let mut required = manifest.referenced_hashes();
    required.insert(root);
    if !required.iter().eq(rows.keys()) {
        return Err(gate(
            "captured active CAS graph is incomplete or includes unrelated rows",
        ));
    }
    verify_complete_cas_graph(root, |hash| rows.get(&hash).copied(), &mut cancellation)
        .map_err(cas_error)?;
    Ok(MemberGraph { root, manifest })
}

impl BundlePreflight {
    pub fn new(
        mut capture: BundleCapture,
        children: impl IntoIterator<Item = String>,
    ) -> Result<Self, Error> {
        // Bind complete names before decoding a graph or preparing a child.
        let child_names = names(children)?;
        let registry_names = names(capture.members.iter().map(|member| member.name.clone()))?;
        if child_names != registry_names {
            return Err(gate(
                "bundle directory and complete existing registry name census differ",
            ));
        }
        if capture.staged_rows != 0
            || capture.target_generation == [0; 32]
            || capture.base_generation == [0; 32]
        {
            return Err(gate(
                "bundle staging requires a bound settled generation with an empty stage",
            ));
        }
        normalize(&mut capture)?;
        let mut entries = Vec::new();
        resources::reserve(
            &mut entries,
            capture.members.len(),
            "complete bundle registry",
        )?;
        let mut file_counter = None;
        for member in &capture.members {
            resources::check()?;
            require_epoch(capture.backend, member)?;
            if let RegistryEpoch::File { record_counter, .. } = &member.epoch {
                if file_counter.is_some_and(|counter| counter != *record_counter) {
                    return Err(gate(
                        "File registry object generation differs between members",
                    ));
                }
                file_counter = Some(*record_counter);
            }
            entries.push(
                NativeRegistryEntry::from_fields(
                    member.physical_id,
                    member.name.clone(),
                    member.order,
                    member.purpose,
                    member.scope,
                    member.distributed,
                    &member.zipped_info,
                )
                .map_err(|error| gate(error.to_string()))?,
            );
            if !has_empty_security_profile_marker(&member.zipped_info) {
                return Err(gate("named security profile staging is not measured"));
            }
        }
        let roots = all_local_active_roots(&entries).map_err(|error| gate(error.to_string()))?;
        require_shared_addresses(&capture.members, &[])?;
        let mut graphs = Vec::new();
        resources::reserve(
            &mut graphs,
            capture.members.len(),
            "complete bundle graph inventory",
        )?;
        for (member, (name, root)) in capture.members.iter().zip(roots) {
            if member.name != name {
                return Err(gate("registry graph order differs"));
            }
            graphs.push(active_graph(member, root, capture.profile)?);
        }
        if graphs.len() != capture.members.len() {
            return Err(gate("incomplete active graph inventory"));
        }
        Ok(Self {
            capture,
            graphs,
            names: child_names,
        })
    }

    /// Bind every compiled candidate, including explicit unchanged children,
    /// to this single preimage. No partial plan is returned on any failure.
    pub fn finish(self, mut children: Vec<BundleChild>) -> Result<BundleStagePlan, Error> {
        if names(children.iter().map(|child| child.name.clone()))? != self.names {
            return Err(gate("compiled bundle child census differs from preflight"));
        }
        children.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        let mut stages = Vec::new();
        let mut unchanged = Vec::new();
        let mut namespaces = BTreeSet::new();
        for ((member, graph), child) in self.capture.members.iter().zip(self.graphs).zip(children) {
            resources::check()?;
            if member.name != child.name {
                return Err(gate("compiled child is not bound to its registry owner"));
            }
            let mut logical_names = BTreeSet::new();
            for row in &child.content_rows {
                resources::check()?;
                let folded = folded_storage_name(&row.logical_name);
                if row.attributes != 0
                    || row.part_no != 0
                    || folded.is_empty()
                    || folded == "configinfo"
                    || !logical_names.insert(folded)
                {
                    return Err(gate(
                        "unclassified or ambiguous compiled bundle content row",
                    ));
                }
            }
            if exact_active_content(member, &graph, &child.content_rows)? {
                resources::reserve(&mut unchanged, 1, "unchanged bundle children")?;
                unchanged.push(child.name);
                continue;
            }
            let stage = prepare_extension_stage(
                member.physical_id,
                graph.manifest.identity(),
                child.content_rows,
            )?;
            if !namespaces.insert(stage.namespace_prefix().to_owned()) {
                return Err(gate("ambiguous staged extension namespace"));
            }
            require_complete_stage(&stage, &graph)?;
            resources::reserve(&mut stages, 1, "prepared bundle stages")?;
            stages.push(BundleStage {
                name: child.name,
                plan: stage,
            });
        }
        if stages.len().checked_add(unchanged.len()) != Some(self.names.len()) {
            return Err(gate("incomplete atomic bundle proposal"));
        }
        require_shared_addresses(&self.capture.members, &stages)?;
        let physical = physical_postimage(&stages)?;
        Ok(BundleStagePlan {
            preimage: self.capture,
            stages,
            unchanged,
            physical,
        })
    }
}

fn physical_postimage(stages: &[BundleStage]) -> Result<Vec<PhysicalRowLocator>, Error> {
    let mut all = Vec::new();
    let mut folded = BTreeSet::new();
    for (stage_index, member) in stages.iter().enumerate() {
        for (row_index, row) in member.plan.rows().iter().enumerate() {
            resources::check()?;
            let prefix = member.plan.namespace_prefix();
            let bytes = resources::add(resources::add(prefix.len(), 2)?, row.logical_name.len())?;
            let mut file_name = String::new();
            resources::reserve_text(&mut file_name, bytes, "namespaced bundle file name")?;
            file_name.push_str(prefix);
            file_name.push_str("__");
            file_name.push_str(&row.logical_name);
            if !folded.insert(folded_storage_name(&file_name)) {
                return Err(gate("ambiguous complete physical stage row name"));
            }
            resources::reserve(&mut all, 1, "complete physical bundle stage")?;
            all.push(PhysicalRowLocator {
                file_name,
                stage: stage_index,
                row: row_index,
            });
        }
    }
    Ok(all)
}

fn exact_active_content(
    member: &BundleMemberCapture,
    graph: &MemberGraph,
    rows: &[ExtensionStageRow],
) -> Result<bool, Error> {
    if rows.len() != graph.manifest.entries().len() {
        return Ok(false);
    }
    let hashes = graph
        .manifest
        .entries()
        .iter()
        .map(|entry| (entry.logical_name.as_str(), entry.content_hash))
        .collect::<BTreeMap<_, _>>();
    let active = member
        .active_rows
        .iter()
        .map(|row| (row.hash, row.packed.as_slice()))
        .collect::<BTreeMap<_, _>>();
    for row in rows {
        resources::check()?;
        let Some(hash) = hashes.get(row.logical_name.as_str()) else {
            return Ok(false);
        };
        let bytes = active
            .get(hash)
            .ok_or_else(|| gate("active graph content disappeared from plan"))?;
        if *bytes != row.binary_data.as_slice() {
            return Ok(false);
        }
    }
    Ok(true)
}

fn require_complete_stage(stage: &ExtensionStagePlan, graph: &MemberGraph) -> Result<(), Error> {
    let configinfo = stage
        .rows()
        .iter()
        .find(|row| row.logical_name == "configinfo")
        .ok_or_else(|| gate("stage configinfo absent"))?;
    let root = CasHash::for_packed_bytes_checked(&configinfo.binary_data, &mut cancellation)
        .map_err(cas_error)?;
    let manifest = CasManifest::decode_for_admission(&configinfo.binary_data, &mut cancellation)
        .map_err(cas_error)?;
    if manifest.identity() != graph.manifest.identity() || root == graph.root {
        return Err(gate(
            "changed bundle child failed to retain target identity or disagrees with the active digest",
        ));
    }
    let mut packed = BTreeMap::new();
    for row in stage.rows() {
        resources::check()?;
        let hash = CasHash::for_packed_bytes_checked(&row.binary_data, &mut cancellation)
            .map_err(cas_error)?;
        if let Some(previous) = packed.insert(hash, row.binary_data.as_slice())
            && previous != row.binary_data.as_slice()
        {
            return Err(gate("ambiguous same-digest packed stage rows"));
        }
    }
    let mut required = manifest.referenced_hashes();
    required.insert(root);
    if !required.iter().eq(packed.keys()) {
        return Err(gate("generated stage graph census differs"));
    }
    verify_complete_cas_graph(root, |hash| packed.get(&hash).copied(), &mut cancellation)
        .map_err(cas_error)
}

impl BundleStagePlan {
    pub fn stages(&self) -> &[BundleStage] {
        &self.stages
    }
    pub fn unchanged(&self) -> &[String] {
        &self.unchanged
    }
    pub fn preimage(&self) -> &BundleCapture {
        &self.preimage
    }
    pub fn physical_rows(&self) -> impl ExactSizeIterator<Item = BundlePhysicalStageRow<'_>> {
        self.physical.iter().map(|location| BundlePhysicalStageRow {
            file_name: &location.file_name,
            row: &self.stages[location.stage].plan.rows()[location.row],
        })
    }

    /// Revalidate the complete protected preimage (not just each selected
    /// epoch) before a backend could publish. Physical source and target
    /// admission and actual atomic execution remain the caller's gates.
    pub fn verify_preimage(&self, mut observed: BundleCapture) -> Result<(), Error> {
        normalize(&mut observed)?;
        if observed != self.preimage {
            return Err(gate("complete bundle preimage changed after compilation"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_address_binding_preserves_the_first_exact_payload() {
        // Inject the declared address directly in this unit test; producing
        // an actual SHA collision is neither needed nor appropriate. The
        // production caller also validates the digest of every packed row.
        let address = CasHash::for_packed_bytes(b"first payload");
        let mut known = BTreeMap::new();
        bind_shared_address(&mut known, address, b"first payload").unwrap();
        bind_shared_address(&mut known, address, b"first payload").unwrap();
        assert!(bind_shared_address(&mut known, address, b"different payload").is_err());
        assert_eq!(known[&address], b"first payload");
    }
}
