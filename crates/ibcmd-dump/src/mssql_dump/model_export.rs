//! Every descriptor row of a modelled kind is decoded row -> model -> XML
//! through `metadata_model::export`.
//!
//! Two steps. A [`ModelPlan`], from the rows alone and before any legacy
//! index: the root row's lists give every top-level object's kind, the
//! owners' lists every owned object's (forms, templates, recalculations,
//! nested subsystems). For standalone `.epf`/`.erf` exports without a
//! `Configuration` root, the plan seeds top-level external roots directly.
//! Then the [`ModelExport`]'s [`NameIndex`]: each object row through its
//! kind's `object_names`, owned objects under their owner's name, the
//! predefined items of the predefined-data bodies, plus optional foreign or
//! extended-configuration references.

use super::*;

use ibcmd_ir::md_header::IndexedHeaders;
use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row};
use ibcmd_metadata_model::metadata_model::export::names::{
    IndexComparison, compare, has_decoder, has_names, has_owned_names, may_own_objects,
    owned_objects, predefined_names_from_row, predefined_suffix, root_kinds, visit_root_members,
};
use ibcmd_metadata_model::metadata_model::export::values::UnsupportedDescriptorValue;
use ibcmd_metadata_model::metadata_model::export::{
    CommonCommandDescriptor, DeferredDescriptor, ExportContext, IndexedDescriptor, NameIndex,
    NamePass, ObjectNames, PreparedConfiguration, decode_object, has_ir_codec, is_independent_leaf,
    object_names, owned_object_names, prepare_independent_xml, qualify_prepared_names,
    try_decode_descriptor_ir, try_export_descriptor_xml, write_document,
};
use ibcmd_metadata_model::metadata_model::index::ConfigIndex;
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;
use ibcmd_metadata_model::metadata_model::{
    command_references::{self, Diagnostic, InvalidReferences, ReferenceCode},
    export::{ServiceDescriptor, StyleDescriptor},
};

/// Whether the export keeps its research summaries (the model plan, the
/// name index) off stderr: the drop-in `infobase config export` prints only
/// the platform's own lines. Warnings about single rows still print.
static QUIET_SUMMARIES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_quiet_summaries(quiet: bool) {
    QUIET_SUMMARIES.store(quiet, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn quiet_summaries() -> bool {
    QUIET_SUMMARIES.load(std::sync::atomic::Ordering::Relaxed)
}

fn env_is(name: &str, value: &str) -> bool {
    std::env::var(name).is_ok_and(|set| set.trim() == value)
}

/// Refuse descriptor rows whose model conversion fails.
pub(super) fn fail_on_fallback() -> bool {
    env_is("IBCMD_RS_FAIL_ON_MODEL_FALLBACK", "1")
}

pub(super) fn check_fallbacks(fallbacks: BTreeMap<String, String>) -> Result<()> {
    if fallbacks.is_empty() {
        return Ok(());
    }
    let failures = fallbacks
        .into_iter()
        .map(|(name, reason)| format!("{name}: {reason}"))
        .collect::<Vec<_>>();
    bail!(
        "metadata model refused {} descriptor rows:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Inflates a stored row without applying legacy layout upgrades.
fn raw_row_bytes(stored: &[u8]) -> Result<Vec<u8>> {
    inflate_raw_deflate(stored)
}

/// Only configuration section identities need a compatibility spelling.
/// Attribute bodies retain their stored revision through indexing and export.
fn upgrade_inflated_row(raw: &[u8], file_name: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(raw).ok()?;
    upgrade::upgrade_record_by_shape(text, file_name).map(String::into_bytes)
}

/// A text row's raw row: inflated as stored, with no rewriting.
fn raw_row_text(row: &ConfigRow) -> Result<Vec<u8>> {
    let bytes = row.binary_bytes()?;
    raw_row_bytes(&bytes)
}

/// Runs `op` on the raw inflated bytes first (zero-copy fast path that
/// preserves exact compatibility-mode record tags), falling back to the
/// evidenced legacy record upgrades only when the raw decode fails with a
/// non-value structural error.
fn decode_raw_or_upgraded<T>(
    raw: &[u8],
    file_name: &str,
    op: impl FnMut(&[u8], bool) -> Result<T>,
) -> Result<T> {
    decode_raw_or_upgraded_used(raw, file_name, op).map(|(value, _)| value)
}

fn decode_raw_or_upgraded_used<T>(
    raw: &[u8],
    file_name: &str,
    mut op: impl FnMut(&[u8], bool) -> Result<T>,
) -> Result<(T, bool)> {
    match op(raw, false) {
        Ok(value) => Ok((value, false)),
        Err(error) if error.is::<UnsupportedDescriptorValue>() => Err(error),
        Err(raw_error) => match upgrade_inflated_row(raw, file_name) {
            Some(upgraded) => op(&upgraded, true).map(|value| (value, true)),
            None => Err(raw_error),
        },
    }
}

/// The root kind of a full name (`Catalog.X.Attribute.Y` -> `Catalog`).
fn root_kind(full_name: &str) -> &str {
    full_name.split('.').next().unwrap_or_default()
}

/// The folder a kind's files go to (`Catalog` -> `Catalogs`, `Form` ->
/// `Forms`).
fn kind_folder(kind: &str) -> Option<String> {
    let folder = if kind == "FilterCriterion" {
        "FilterCriteria".to_string()
    } else if let Some(rest) = kind.strip_prefix("ChartOf") {
        format!("ChartsOf{rest}")
    } else if kind.ends_with("ss") {
        format!("{kind}es")
    } else {
        format!("{kind}s")
    };
    (ibcmd_metadata_model::metadata_model::index::kind_of_collection(&folder) == Some(kind))
        .then_some(folder)
}

/// The root row among the text rows: the configuration's own row.
fn root_text_row(texts: &[MetadataTextRow]) -> Option<&MetadataTextRow> {
    texts.iter().find(|row| {
        !row.file_name.contains('.')
            && parse_configuration_reference_text_for_row(&row.text, &row.file_name).is_some()
    })
}

/// Some targeted readers do not build a model. Preserve the identities
/// they actually saw without enabling the full-export absence policy.
pub(super) fn asset_names<'a>(
    model: Option<&'a ModelExport>,
    files: &BTreeSet<String>,
    texts: &[MetadataTextRow],
    eds: Option<&eds_export::EdsExport<'_>>,
    reference_assets: &BTreeSet<String>,
) -> Cow<'a, NameIndex> {
    if let Some(model) = model {
        return Cow::Borrowed(model.names());
    }
    if reference_assets.is_empty() {
        return Cow::Owned(NameIndex::default());
    }
    let mut names = eds
        .map(|export| export.eds_names.clone())
        .unwrap_or_default();
    for id in files.iter().filter(|id| !id.contains('.')) {
        names.note_object(id);
    }
    if let Some(root) = root_text_row(texts)
        && let Ok(tree) = parse_row(root.text.as_bytes())
    {
        visit_root_members(&tree, &mut |_, id| names.note_object(id));
    }
    for row in texts {
        names.note_object(&row.file_name);
        note_unplanned_children(&mut names, row);
    }
    Cow::Owned(names)
}

fn note_unplanned_children(names: &mut NameIndex, row: &MetadataTextRow) {
    if row.header.is_some() {
        for child in nested_metadata_headers_from_text(&row.text, &row.file_name) {
            names.note_object(&child.uuid);
        }
    }
    if may_own_objects(&row.text)
        && let Ok(tree) = parse_row(row.text.as_bytes())
    {
        for (_, id) in owned_objects(&tree) {
            names.note_object(&id);
        }
    }
}

// An unlisted row has no kind from the root. Accept its declarations only
// when the schema reader recognizes the original row and its own identity.
fn detached_members(row: &MetadataTextRow, stored: &ConfigRow) -> Option<ObjectNames> {
    use ibcmd_metadata_model::metadata_model::brace::parse_row_strict;

    let kind = row.kind.as_deref()?;
    let tree = parse_row_strict(&raw_row_text(stored).ok()?).ok()?;
    let names = object_names(kind, &tree).ok()?;
    (names.uuid.eq_ignore_ascii_case(&row.file_name) && names.has_generated_types_for(kind))
        .then_some(names)
}

// ---------------------------------------------------------------------------
// The plan.

/// The audit owns the inflation. Names, ownership and rendering share the
/// original tree, even if the legacy text readers normalize their copy.
pub(super) type DescriptorInputs = HashMap<String, DescriptorInput>;

#[cfg(test)]
mod absent_references;
#[cfg(test)]
mod measurements;

pub(super) struct DescriptorInput {
    #[cfg(test)]
    parses: std::sync::Arc<measurements::Parses>,
    stored: std::sync::Arc<[u8]>,
    raw: String,
    pub(super) selected: bool,
    // Preflight can validate a descriptor before the name pass.
    pub(super) validated_xml: Option<Box<(ObjectNames, String)>>,
    tree: std::sync::OnceLock<Result<std::sync::Arc<Brace>, String>>,
}

impl DescriptorInput {
    pub(super) fn new(stored: Vec<u8>, raw: String, selected: bool) -> Self {
        Self {
            #[cfg(test)]
            parses: Default::default(),
            stored: stored.into(),
            raw,
            selected,
            validated_xml: None,
            tree: Default::default(),
        }
    }

    pub(super) fn matches(&self, stored: &[u8]) -> bool {
        self.stored.as_ref() == stored
    }

    /// Rewritten audit text has its own tree. The stored bytes only identify
    /// the original tree and must not authorize reuse of a different one.
    pub(super) fn stored_for_tree(
        &self,
        tree: &std::sync::Arc<Brace>,
    ) -> Option<std::sync::Arc<[u8]>> {
        let original = self.tree.get()?.as_ref().ok()?;
        std::sync::Arc::ptr_eq(original, tree).then(|| self.stored.clone())
    }

    pub(super) fn tree(&self) -> Result<std::sync::Arc<Brace>> {
        self.tree
            .get_or_init(|| {
                #[cfg(test)]
                self.parses
                    .stored
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                parse_row(self.raw.as_bytes())
                    .map(std::sync::Arc::new)
                    .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .cloned()
            .map_err(|error| anyhow!("{error}"))
    }

    pub(super) fn select_text(&mut self, text: &str) -> bool {
        self.selected = self.raw.trim_start_matches('\u{feff}') == text;
        self.selected
    }

    #[cfg(test)]
    pub(super) fn count_normalized_parse(&self) {
        self.parses
            .normalized
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub(super) fn normalized_tree(&self, text: &str) -> Option<Result<std::sync::Arc<Brace>>> {
        (self.raw.trim_start_matches('\u{feff}') == text).then(|| self.tree())
    }
}

fn raw_for_model<'a>(input: Option<&'a DescriptorInput>, stored: &[u8]) -> Result<Cow<'a, [u8]>> {
    match input {
        Some(input) if input.matches(stored) => Ok(Cow::Borrowed(input.raw.as_bytes())),
        _ => raw_row_bytes(stored).map(Cow::Owned),
    }
}

fn model_tree(
    input: Option<&DescriptorInput>,
    text: &[u8],
    upgraded: bool,
) -> Result<std::sync::Arc<Brace>> {
    match input {
        Some(input) if !upgraded && input.tree.get().is_some() => input.tree(),
        _ => {
            #[cfg(test)]
            if let Some(input) = input {
                let counter = if upgraded {
                    &input.parses.upgraded
                } else {
                    &input.parses.stored
                };
                counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            parse_row(text).map(std::sync::Arc::new)
        }
    }
}

/// What each metadata row is, from the rows alone.
pub(super) struct ModelPlan {
    /// Includes dependencies for names. Only selected rows can render early.
    pub(super) inputs: DescriptorInputs,
    #[cfg(test)]
    descriptor_decodes: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    trace: Option<measurements::Trace>,
    version: String,
    compatibility_mode: Option<String>,
    compat: Compat,
    /// Main configuration rows checked against their own versions inventory.
    full_inventory: Option<std::collections::HashSet<String>>,
    /// The configuration's own row.
    root: Option<String>,
    /// Top-level objects, from the root row's lists.
    kinds: HashMap<String, &'static str>,
    /// Owned objects, owners before what they own: (owner, kind, uuid).
    owned: Vec<(String, &'static str, String)>,
    owned_kinds: HashMap<String, &'static str>,
    /// Declared but not fetched by a partial reader.
    unfetched_owned: Vec<String>,
}

impl ModelPlan {
    #[cfg(test)]
    fn count_decode(&self, id: &str) {
        if let Some(trace) = &self.trace {
            trace.record(id);
        }
        self.descriptor_decodes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub(super) fn from_inputs(
        metadata_rows: &[ConfigRow],
        texts: &[MetadataTextRow],
        source_version: InfobaseConfigSourceVersion,
        seed_external_roots: bool,
        inputs: DescriptorInputs,
    ) -> Self {
        Self::from_rows(
            metadata_rows,
            texts,
            source_version,
            seed_external_roots,
            inputs,
            None,
        )
    }

    pub(super) fn from_rows(
        metadata_rows: &[ConfigRow],
        texts: &[MetadataTextRow],
        source_version: InfobaseConfigSourceVersion,
        seed_external_roots: bool,
        mut inputs: DescriptorInputs,
        full_inventory: Option<&BTreeSet<String>>,
    ) -> Self {
        let raw_by_name = metadata_rows
            .iter()
            .map(|row| (row.file_name.as_str(), row))
            .collect::<HashMap<_, _>>();
        inputs.retain(|uuid, input| {
            raw_by_name
                .get(uuid.as_str())
                .and_then(|row| row.binary_bytes().ok())
                .is_some_and(|bytes| input.matches(&bytes))
        });
        let root = root_text_row(texts);
        let compatibility_mode =
            root.and_then(|row| configuration_modes(&row.text, source_version)?.own);
        // A row that names no compatibility runs in the platform's own: the
        // release the registry maps the XML format to.
        let compat = compatibility_mode
            .as_deref()
            .and_then(Compat::parse)
            .unwrap_or_else(|| {
                let [major, minor, patch] =
                    ibcmd_platform_spec::platform::of_xml_dialect(source_version.as_str())
                        .release();
                Compat(major, minor, patch)
            });
        let mut kinds = root
            .and_then(|row| {
                if let Some(input) = inputs.get(&row.file_name) {
                    return input.tree().ok();
                }
                let raw = raw_row_text(raw_by_name.get(row.file_name.as_str())?).ok()?;
                model_tree(None, &raw, false).ok()
            })
            .map(|tree| root_kinds(&tree))
            .unwrap_or_default();
        if root.is_none() && seed_external_roots {
            let known_root_kinds =
                ibcmd_metadata_model::metadata_model::export::names::root_class_kinds();
            for row in texts {
                if row.file_name.contains('.') {
                    continue;
                }
                if let Some(kind_name) = row.kind.as_deref()
                    && let Some((_, static_kind)) =
                        known_root_kinds.iter().find(|(_, k)| *k == kind_name)
                {
                    kinds.insert(row.file_name.clone(), *static_kind);
                }
            }
        }

        // Owners' lists, top-level owners in parallel, nested subsystems as
        // they come.
        let owned_lists = |uuid: &str, kind: Option<&str>| -> Vec<(&'static str, String)> {
            if kind.is_some_and(is_independent_leaf) {
                return Vec::new();
            }
            let input = inputs.get(uuid);
            let read = || -> Option<_> {
                let raw = match input {
                    Some(input) => Cow::Borrowed(input.raw.as_bytes()),
                    None => Cow::Owned(raw_row_text(raw_by_name.get(uuid)?).ok()?),
                };
                // Ownership is a list of class and object UUIDs. Legacy upgrades
                // change record versions and properties, never those lists.
                // Read the stored tree so descriptor decoding can reuse it.
                if !may_own_objects(std::str::from_utf8(&raw).ok()?) {
                    return None;
                }
                let tree = match input {
                    Some(input) => input.tree().ok()?,
                    None => std::sync::Arc::new(parse_row(&raw).ok()?),
                };
                Some(owned_objects(&tree))
            };
            // An empty fallback is useful for name discovery only. Before
            // dropping any descriptor, verify_ownership checks the lists.
            read().unwrap_or_default()
        };
        let mut pending = parallel::install_memory_bound_or_inline(|| {
            texts
                .par_iter()
                .filter_map(|row| {
                    let kind = *kinds.get(row.file_name.as_str())?;
                    let owned = owned_lists(&row.file_name, Some(kind));
                    (!owned.is_empty()).then(|| (row.file_name.clone(), owned))
                })
                .collect::<Vec<_>>()
        });
        // Without a configuration root, the initial scan also sees nested
        // subsystems as roots. Defer their already parsed lists until the
        // actual owner is visited, even for a child-first input stream.
        let mut nested_lists = HashMap::new();
        if root.is_none() && seed_external_roots {
            let children = pending
                .iter()
                .flat_map(|(_, list)| list.iter().map(|(_, id)| id.clone()))
                .collect::<std::collections::HashSet<_>>();
            pending.sort_by_key(|(id, _)| children.contains(id));
            for (id, list) in &mut pending {
                if children.contains(id) {
                    nested_lists.insert(id.clone(), std::mem::take(list));
                }
            }
        }
        pending.reverse();
        // Keep dotted body names as well as UUIDs, including rows that never
        // reached the decoder. A rootless package has no configuration roster.
        let full_inventory = full_inventory
            .filter(|_| root.is_some())
            .map(|files| files.iter().map(|id| id.to_ascii_lowercase()).collect());
        let mut owned = Vec::new();
        let mut owned_kinds = HashMap::new();
        let mut unfetched_owned = Vec::new();
        while let Some((owner, list)) = pending.pop() {
            let list = nested_lists.remove(&owner).unwrap_or(list);
            for (kind, uuid) in list {
                // Keep missing declarations in a full export. Partial readers
                // only plan the owned rows they actually fetched.
                if full_inventory.is_none() && !raw_by_name.contains_key(uuid.as_str()) {
                    unfetched_owned.push(uuid);
                    continue;
                }
                if owned_kinds.contains_key(&uuid) {
                    continue;
                }
                owned_kinds.insert(uuid.clone(), kind);
                owned.push((owner.clone(), kind, uuid.clone()));
                let nested = nested_lists
                    .remove(&uuid)
                    .unwrap_or_else(|| owned_lists(&uuid, Some(kind)));
                if !nested.is_empty() {
                    pending.push((uuid, nested));
                }
            }
        }
        // Standalone external packages (.epf/.erf) can hold owned forms whose
        // `{0,{13,...}}` wrapper shares object code 0 with top-level kinds;
        // once the owner's child lists identify them as owned, drop them from
        // the provisional top-level set so they decode under their owned kind.
        if root.is_none() && seed_external_roots {
            kinds.retain(|uuid, _| !owned_kinds.contains_key(uuid));
        }
        Self {
            inputs,
            #[cfg(test)]
            descriptor_decodes: Default::default(),
            #[cfg(test)]
            trace: None,
            version: source_version.as_str().to_string(),
            compatibility_mode,
            compat,
            full_inventory,
            root: root.map(|row| row.file_name.clone()),
            kinds,
            owned,
            owned_kinds,
            unfetched_owned,
        }
    }

    pub(super) fn stored_text(&self, id: &str) -> Option<&str> {
        self.inputs
            .get(id)
            .map(|input| input.raw.trim_start_matches('\u{feff}'))
    }

    pub(super) fn has_root(&self) -> bool {
        self.root.is_some()
    }

    /// The tolerant name reader can recover some children from a damaged
    /// descriptor. Only a complete traversal can establish non-membership.
    /// Pay for this check only when a stored descriptor would be dropped.
    pub(super) fn verify_ownership(&self, texts: &[MetadataTextRow]) -> Result<()> {
        use ibcmd_metadata_model::metadata_model::brace::parse_row_strict;
        use ibcmd_metadata_model::metadata_model::export::names::owned_objects_strict;

        // The cached tree accepts empty fields for name recovery. A missing
        // member must not turn into evidence of an empty list.
        let strict_tree = |row: &MetadataTextRow| {
            let raw = self
                .inputs
                .get(&row.file_name)
                .map_or(row.text.as_str(), |input| input.raw.as_str());
            parse_row_strict(raw.as_bytes())
        };
        let root = self.root.as_deref().context("no configuration root")?;
        let mut roots = texts
            .iter()
            .filter(|row| is_configuration_metadata_row(row));
        let configuration = roots.next().context("missing configuration descriptor")?;
        if roots.next().is_some() {
            bail!("multiple configuration descriptors");
        }
        strict_tree(configuration).with_context(|| format!("unreadable configuration {root}"))?;
        let layout = parse_configuration_root_layout(&configuration.text, root)
            .with_context(|| format!("unreadable configuration lists in {root}"))?;
        for family in layout.child_families {
            for id in family.children {
                if family.kind.is_none() || self.kinds.get(&id).copied() != family.kind {
                    bail!("unresolved declaration {id} in configuration {root}");
                }
            }
        }

        let mut pending = self
            .kinds
            .iter()
            .chain(&self.owned_kinds)
            .filter(|(_, kind)| !is_independent_leaf(kind))
            .map(|(id, _)| id.as_str())
            .collect::<std::collections::HashSet<_>>();
        for row in texts {
            let id = row.file_name.as_str();
            if !pending.remove(id) {
                continue;
            }
            if row.header.is_none() {
                bail!("unreadable owner header {id}");
            }
            let tree = strict_tree(row).with_context(|| format!("unreadable owner {id}"))?;
            let children = owned_objects_strict(&tree)
                .with_context(|| format!("unreadable child list in owner {id}"))?;
            for (kind, child) in children {
                if self.owned_kinds.get(&child) != Some(&kind) {
                    bail!("unresolved {kind} {child} in owner {id}");
                }
            }
        }
        if let Some(id) = pending.into_iter().min() {
            bail!("missing or unreadable owner {id}");
        }
        Ok(())
    }

    pub(super) fn has_descriptors(&self) -> bool {
        self.root.is_some() || !self.kinds.is_empty()
    }

    /// The kind of a metadata row: the configuration's own row, a top-level
    /// object or an owned object.
    pub(super) fn kind_of(&self, file_name: &str) -> Option<&'static str> {
        if self.root.as_deref() == Some(file_name) {
            return Some("Configuration");
        }
        self.kinds
            .get(file_name)
            .or_else(|| self.owned_kinds.get(file_name))
            .copied()
    }

    /// A shared form has no owning metadata object. Use its root-list identity,
    /// not the descriptor layout shared with owned forms; conflicting ownership
    /// remains uncertain and must keep its diagnostic.
    pub(super) fn is_unowned_common_form(&self, file_name: &str) -> bool {
        self.kinds.get(file_name) == Some(&"CommonForm")
            && !self.owned_kinds.contains_key(file_name)
    }

    /// Whether the rows alone name everything: every top-level kind has
    /// `object_names`, every owned kind `owned_object_names`, and the plan
    /// places every descriptor row. Then the index takes nothing from the
    /// legacy indexes.
    pub(super) fn names_from_rows_alone(&self, texts: &[MetadataTextRow]) -> bool {
        self.kinds.values().all(|kind| has_names(kind))
            && self.owned.iter().all(|(_, kind, _)| has_owned_names(kind))
            && texts
                .iter()
                .filter(|row| !row.file_name.contains('.') && row.header.is_some())
                .all(|row| self.kind_of(&row.file_name).is_some())
    }

    fn name_pass(
        &self,
        decoded: &std::collections::HashSet<&str>,
        value_owners: std::collections::HashSet<String>,
        raw: &HashMap<&str, &ConfigRow>,
    ) -> Result<NamePass> {
        let mut missing = self
            .root
            .iter()
            .chain(self.kinds.keys())
            .chain(self.owned.iter().map(|(_, _, id)| id))
            .filter(|id| !decoded.contains(id.as_str()));
        let Some(first) = missing.next() else {
            return Ok(NamePass::Complete(value_owners));
        };
        let count = 1 + missing.count();
        let mut first_uuid = first.clone();
        // The top-level map is unordered. Only on failure, consult the
        // original declarations to report the first one in stored order.
        if count > 1 && self.kinds.contains_key(first) {
            let root = self.root.as_deref().context("missing configuration root")?;
            let row = raw.get(root).context("missing configuration row")?;
            let tree = parse_row(&raw_row_text(row)?)?;
            let mut found = None;
            visit_root_members(&tree, &mut |_, id| {
                if found.is_none() {
                    let id = id.to_ascii_lowercase();
                    if !decoded.contains(id.as_str()) {
                        found = Some(id);
                    }
                }
            });
            if let Some(id) = found {
                first_uuid = id;
            }
        }
        Ok(NamePass::Incomplete {
            first_kind: self.kind_of(&first_uuid).context("missing declared kind")?,
            first_uuid,
            count,
        })
    }

    /// The predefined-data bodies the index reads: `<owner>.<suffix>` of every
    /// top-level object whose kind stores predefined items.
    pub(super) fn predefined_body_file_names(&self) -> BTreeSet<String> {
        self.kinds
            .iter()
            .filter_map(|(uuid, kind)| Some(format!("{uuid}.{}", predefined_suffix(kind)?)))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// The index and the export.

/// The legacy indexes the row-built index borrows names from, for the kinds
/// without `object_names`.
pub(super) struct LegacyNames<'a> {
    pub(super) orphans: &'a OrphanDescriptors,
    pub(super) include_config_save: bool,
    pub(super) object_refs: &'a BTreeMap<String, String>,
    pub(super) type_index: &'a BTreeMap<String, String>,
    pub(super) form_refs: &'a BTreeMap<String, FormSourceReference>,
    pub(super) template_refs: &'a BTreeMap<String, TemplateSourceReference>,
}

/// What the index was built from.
#[derive(Debug, Default, Clone, Serialize)]
pub(super) struct ModelIndexReport {
    /// Rows read through `object_names`, by kind.
    pub(super) rows_by_kind: BTreeMap<String, usize>,
    /// Top-level rows of kinds without `object_names`, named from their
    /// header and the legacy indexes.
    pub(super) legacy_rows_by_kind: BTreeMap<String, usize>,
    /// Rows `object_names` failed on (kind: first error line -> count).
    pub(super) failures: BTreeMap<String, usize>,
    pub(super) names: usize,
    pub(super) types: usize,
    pub(super) predefined: usize,
    /// Owned objects (forms, templates, recalculations, nested subsystems)
    /// named through their owner's row, and those only the legacy path
    /// indexes named.
    pub(super) owned_names: usize,
    pub(super) legacy_owned_names: usize,
    /// Of `names`/`types`, what the legacy indexes gave.
    pub(super) legacy_names: usize,
    pub(super) legacy_types: usize,
    pub(super) predefined_bodies: usize,
    pub(super) compatibility_mode: Option<String>,
    /// The legacy indexes were consulted (some kind's rows cannot name
    /// themselves yet).
    pub(super) used_legacy_indexes: bool,
}

/// Reuse a result only for the exact stored bytes seen by the name pass.
struct PreparedRow {
    stored: std::sync::Arc<[u8]>,
    descriptor: PreparedDescriptor,
}

fn is_style_value(kind: &str) -> bool {
    matches!(
        kind,
        ibcmd_schema::metadata_kind::STYLE_ITEM_KIND
            | ibcmd_schema::metadata_kind::PALETTE_COLOR_KIND
    )
}

enum PreparedDescriptor {
    Style(usize, Box<StyleDescriptor>),
    Invalid(UnsupportedDescriptorValue),
    CommonCommand(usize, Box<CommonCommandDescriptor>),
    Service(usize, Box<ServiceDescriptor>),
    References(Vec<Diagnostic>),
    Deferred(Box<DeferredDescriptor>),
    Indexed(Box<IndexedDescriptor>),
    Configuration(Box<PreparedConfiguration>),
    Malformed(String),
    Unresolved(String),
    Tree(std::sync::Arc<Brace>, IndexedHeaders),
    Xml(String),
}

impl PreparedDescriptor {
    fn checked(kind: &str) -> bool {
        kind == ibcmd_schema::metadata_kind::COMMON_COMMAND_KIND
            || ServiceDescriptor::supports(kind)
            || DeferredDescriptor::requires_reference_validation(kind)
            || is_style_value(kind)
    }

    fn prepare(
        kind: &str,
        tree: &Brace,
        version: &str,
        position: usize,
    ) -> Result<Option<(ObjectNames, Self)>> {
        if kind == ibcmd_schema::metadata_kind::COMMON_COMMAND_KIND {
            let (names, command) = CommonCommandDescriptor::prepare(tree, version)?;
            return Ok(Some((
                names,
                Self::CommonCommand(position, Box::new(command)),
            )));
        }
        if ServiceDescriptor::supports(kind) {
            let (names, service) = ServiceDescriptor::prepare(kind, tree, version)?;
            return Ok(Some((names, Self::Service(position, Box::new(service)))));
        }
        if is_style_value(kind) {
            let (names, style) = StyleDescriptor::prepare(kind, tree, version)?;
            return Ok(Some((names, Self::Style(position, Box::new(style)))));
        }
        if DeferredDescriptor::requires_reference_validation(kind) {
            let (names, object) = DeferredDescriptor::try_prepare(kind, tree, version)
                .with_context(|| format!("invalid stored descriptor {kind}"))?
                .ok_or_else(|| anyhow!("unsupported stored descriptor {kind}"))?;
            return Ok(Some((names, Self::Deferred(Box::new(object)))));
        }
        Ok(Self::prepare_other(kind, tree, version))
    }

    fn prepare_other(kind: &str, tree: &Brace, version: &str) -> Option<(ObjectNames, Self)> {
        if kind == ibcmd_schema::metadata_kind::CONFIGURATION_KIND {
            let (names, root) = PreparedConfiguration::prepare(tree).ok()?;
            return Some((names, Self::Configuration(Box::new(root))));
        }
        if let Some((names, xml)) = prepare_independent_xml(kind, tree, version) {
            return Some((names, Self::Xml(xml)));
        }
        if let Some((names, object)) = IndexedDescriptor::prepare(kind, tree, version) {
            return Some((names, Self::Indexed(Box::new(object))));
        }
        let (names, object) = DeferredDescriptor::prepare(kind, tree, version)?;
        Some((names, Self::Deferred(Box::new(object))))
    }

    fn diagnostics(&self, index: &NameIndex) -> Vec<Diagnostic> {
        let mut errors = match self {
            Self::CommonCommand(row, command) => command.diagnostics(index, *row),
            Self::Service(row, service) => service.diagnostics(index, *row),
            // Style XML always needs the resolved name, even for extensions.
            Self::Style(row, style) => return style.diagnostics(index, *row),
            _ => return Vec::new(),
        };
        // Extensions may inherit targets outside the local name index.
        if index.raw_unresolved_refs() {
            errors.retain(|d| d.code != ReferenceCode::MissingTarget);
        }
        errors
    }

    fn resolve(self, context: &ExportContext) -> Self {
        let failures = self.diagnostics(&context.names);
        if !failures.is_empty() {
            return Self::References(failures);
        }
        let xml = match self {
            Self::Indexed(object) => object.into_xml(context),
            Self::Deferred(object) if object.validate_before_publication() => {
                object.render(&context.names)
            }
            Self::CommonCommand(_, command) => command.into_xml(context),
            Self::Service(_, service) => service.into_xml(context),
            Self::Style(_, style) => style.into_xml(context),
            other => return other,
        };
        match xml {
            Ok(xml) => Self::Xml(xml),
            Err(error) => match error.downcast_ref::<UnsupportedDescriptorValue>() {
                Some(value) => Self::Invalid(value.clone()),
                None => Self::Unresolved(format!("{error:#}")),
            },
        }
    }
}

enum RenderedRow {
    Xml(String),
    Element(ibcmd_metadata_model::metadata_model::xml::Element),
}

pub(super) struct ModelExport {
    context: ExportContext,
    plan: ModelPlan,
    source_directories: HashMap<String, PathBuf>,
    extension: bool,
    pub(super) report: ModelIndexReport,
    reference_positions: HashMap<String, usize>,
    prepared_rows: HashMap<String, PreparedRow>,
    absent_default_style: bool,
    #[cfg(test)]
    rows_reusing_headers: std::sync::atomic::AtomicUsize,
}

/// The metadata root and owner graph already establish every path boundary.
/// A logical name can itself contain dots, so splitting its display form on
/// dots loses valid names and can even mistake a name for an owner kind.
fn descriptor_directories(plan: &ModelPlan, names: &NameIndex) -> Result<HashMap<String, PathBuf>> {
    let mut paths = HashMap::with_capacity(plan.kinds.len() + plan.owned.len());
    let mut claimed = HashMap::with_capacity(paths.capacity());
    fn record(
        paths: &mut HashMap<String, PathBuf>,
        claimed: &mut HashMap<String, String>,
        id: &str,
        parent: &Path,
        folder: &str,
        name: &str,
    ) -> Result<()> {
        anyhow::ensure!(
            ibcmd_1c_text::is_source_path_segment(name),
            "metadata descriptor has a nonportable source name: {id}"
        );
        let path = parent.join(folder).join(name);
        // Preserve exact spelling for output, but refuse ambiguous portable
        // paths before any descriptor is written.
        let key = path.to_string_lossy().to_lowercase();
        anyhow::ensure!(
            claimed.insert(key, id.to_owned()).is_none(),
            "metadata descriptors have an ambiguous source path: {}",
            path.display()
        );
        paths.insert(id.to_owned(), path);
        Ok(())
    }
    for (id, kind) in &plan.kinds {
        if let (Some(folder), Some(full)) = (kind_folder(kind), names.name(id))
            && let Some(name) = full.strip_prefix(&format!("{kind}."))
        {
            record(&mut paths, &mut claimed, id, Path::new(""), &folder, name)?;
        }
    }
    // The plan explicitly orders owners before the descriptors they own.
    for (owner, kind, id) in &plan.owned {
        if paths.contains_key(id) {
            continue;
        }
        if let (Some(parent), Some(folder), Some(parent_name), Some(full)) = (
            paths.get(owner),
            kind_folder(kind),
            names.name(owner),
            names.name(id),
        ) && let Some(name) = full.strip_prefix(&format!("{parent_name}.{kind}."))
        {
            let parent = parent.clone();
            record(&mut paths, &mut claimed, id, &parent, &folder, name)?;
        }
    }
    Ok(paths)
}

// An unchanged subsystem can still supply its children's path. The schema
// can verify its own header on the same tree even if a property is invalid.
fn subsystem_owner_name(kind: &str, tree: &Brace, id: &str) -> Option<String> {
    if kind != ibcmd_format_schema::subsystem::KIND {
        return None;
    }
    let names = object_names(kind, tree).ok()?;
    names
        .uuid
        .eq_ignore_ascii_case(id)
        .then_some(names.full_name)
}

fn bind_extension_names(index: &mut NameIndex, ext: &extension::ExtensionContext) {
    index.set_raw_unresolved_refs(true);
    for uuid in ext.inherited_tabular_line_lengths() {
        index.insert_inherited_tabular_line_length(uuid);
    }
    if let Some(base) = ext.base_indexes() {
        for key in base.object_refs.keys() {
            if let Some((_, candidate)) = metadata_owner_value_reference_key_parts(key) {
                index.insert_base_known_id(candidate);
            } else {
                index.insert_base_known_id(key);
            }
        }
        for key in base.type_index.keys() {
            index.insert_base_known_id(key);
        }
        let mut base_enum_owners = std::collections::HashSet::new();
        for (type_id, type_name) in &base.type_index {
            if let Some(owner) = parse_generated_metadata_reference_owner(type_name) {
                let owner_ref = owner.owner_reference();
                index.insert_base_design_time_owner(type_id, &owner_ref);
                if owner.kind() == GeneratedMetadataReferenceOwnerKind::Enum {
                    index.insert_base_enum_owner(type_id, &owner_ref);
                    base_enum_owners.insert(owner_ref);
                }
            }
        }
        for (key, value) in &base.object_refs {
            if let Some((owner, value_uuid)) = metadata_owner_value_reference_key_parts(key) {
                if value.starts_with(owner) {
                    index.insert_base_enum_value(value_uuid, owner, value);
                }
            } else {
                index.insert_base_design_time_owner(key, value);
                if let Some(owner) = base_enum_owners.iter().find(|owner| {
                    value.starts_with(owner.as_str())
                        && value.as_bytes().get(owner.len()) == Some(&b'.')
                }) {
                    index.insert_base_enum_value(key, owner, value);
                }
            }
        }
    }
}

impl ModelExport {
    /// Form replacement already has the forward export indexes. Reuse
    /// their bindings and the plan's ownership edges without decoding
    /// every descriptor's properties or producing any XML.
    pub(super) fn for_overlay(
        plan: ModelPlan,
        texts: &[MetadataTextRow],
        references: &BTreeMap<String, String>,
        ordered_aliases: &BTreeMap<String, Vec<String>>,
        types: &BTreeMap<String, String>,
        extension: Option<&extension::ExtensionContext>,
    ) -> Self {
        let mut names = NameIndex::default();
        let mut source_directories = HashMap::new();
        let mut reference_positions = HashMap::new();
        let mut headers = HashMap::new();
        // Form type lookup deliberately omits some categories (for
        // example EnumManager). Descriptor values can reference them.
        let partial_types = ibcmd_format_schema::generated_types::OWNERS
            .iter()
            .filter(|owner| owner.types.iter().any(|ty| !owner.indexes(ty.category)))
            .map(|owner| owner.kind.xml_name())
            .collect::<BTreeSet<_>>();
        for (position, row) in texts.iter().enumerate() {
            let id = &row.file_name;
            let Some(kind) = plan.kind_of(id) else {
                continue;
            };
            names.note_object(id);
            if PreparedDescriptor::checked(kind) {
                reference_positions.insert(id.clone(), position);
            }
            if let Some(header) = &row.header
                && header.uuid == *id
                && ibcmd_1c_text::is_source_path_segment(&header.name)
            {
                headers.insert(id.as_str(), header.name.as_str());
                let defines_pattern = matches!(
                    kind,
                    ibcmd_schema::metadata_kind::DEFINED_TYPE_KIND
                        | ibcmd_schema::metadata_kind::CHART_OF_CHARACTERISTIC_TYPES_KIND
                );
                if (defines_pattern || partial_types.contains(kind))
                    && let Ok(tree) = metadata::descriptor_tree(&row.text, plan.inputs.get(id))
                    && let Ok(identity) = object_names(kind, &tree)
                    && identity.uuid == *id
                {
                    if defines_pattern {
                        names.add(&identity);
                    }
                    for ty in identity.types {
                        if !types.contains_key(&ty.type_id) {
                            names.insert_type(&ty.type_id, &ty.name);
                        }
                    }
                }
                if plan.kinds.contains_key(id)
                    && let Some(folder) = kind_folder(kind)
                {
                    names.insert_name(id, &format!("{kind}.{}", header.name));
                    source_directories.insert(id.clone(), PathBuf::from(folder).join(&header.name));
                }
            }
        }
        if let Some(root) = &plan.root {
            names.insert_name(root, "Configuration");
        }
        // Names may contain dots. Traverse owners in declaration order,
        // without splitting a display name to recover a source path.
        for (owner, kind, id) in &plan.owned {
            if let (Some(parent), Some(folder), Some(name), Some(full)) = (
                source_directories.get(owner),
                kind_folder(kind),
                headers.get(id.as_str()),
                names.name(owner),
            ) {
                let path = parent.join(folder).join(name);
                let qualified = format!("{full}.{kind}.{name}");
                source_directories.insert(id.clone(), path);
                names.insert_name(id, &qualified);
            }
        }
        // The forward map can keep the last copy. Match NameIndex::add
        // before filling gaps from that map, including the primary name.
        for (id, paths) in ordered_aliases {
            for path in paths {
                names.add_named_child(path, id);
            }
        }
        for (key, value) in references {
            if let Some((owner, id)) = metadata_owner_value_reference_key_parts(key) {
                if let Some(item) = value.strip_prefix(owner).and_then(|s| s.strip_prefix('.')) {
                    names.insert_predefined(owner, id, item);
                }
            } else {
                names.insert_name(key, value);
            }
        }
        for (id, name) in types {
            names.insert_type(id, name.strip_prefix("cfg:").unwrap_or(name));
        }
        if let Some(ext) = extension {
            bind_extension_names(&mut names, ext);
        }
        Self {
            context: ExportContext {
                names,
                version: plan.version.clone(),
                compat: plan.compat,
            },
            plan,
            source_directories,
            extension: extension.is_some(),
            report: Default::default(),
            reference_positions,
            prepared_rows: HashMap::new(),
            absent_default_style: false,
            #[cfg(test)]
            rows_reusing_headers: Default::default(),
        }
    }

    /// Only the descriptor decoder depends on this spelling. The
    /// ownership graph and names are shared by all forms in the batch.
    pub(super) fn overlay_version(&mut self, version: InfobaseConfigSourceVersion) {
        if self.plan.version == version.as_str() {
            return;
        }
        let mode = self
            .plan
            .root
            .as_deref()
            .and_then(|id| self.plan.stored_text(id))
            .and_then(|text| configuration_modes(text, version)?.own);
        let [major, minor, patch] =
            ibcmd_platform_spec::platform::of_xml_dialect(version.as_str()).release();
        self.context.compat = mode
            .as_deref()
            .and_then(Compat::parse)
            .unwrap_or(Compat(major, minor, patch));
        self.plan.version = version.as_str().to_owned();
        self.context.version.clone_from(&self.plan.version);
    }

    /// The name index and the decoders' context for one export.
    pub(super) fn build(
        mut plan: ModelPlan,
        metadata_rows: &[ConfigRow],
        texts: &[MetadataTextRow],
        predefined_rows: &[ConfigRow],
        legacy: Option<&LegacyNames<'_>>,
        foreign: Option<&ForeignReferences>,
        extension_context: Option<&extension::ExtensionContext>,
    ) -> Result<Self> {
        let raw_by_name = metadata_rows
            .iter()
            .map(|row| (row.file_name.as_str(), row))
            .collect::<HashMap<_, _>>();
        let mut report = ModelIndexReport {
            compatibility_mode: plan.compatibility_mode.clone(),
            ..ModelIndexReport::default()
        };

        let mut inputs = std::mem::take(&mut plan.inputs);
        // Move each top-level input to its worker. Release its raw text and
        // syntax tree as soon as the prepared object has captured its fields.
        // Indexed parallel iteration keeps the original diagnostic order.
        // Retain original positions even if a changed row must be parsed again.
        let mut reference_positions = HashMap::new();
        let top_level = texts
            .iter()
            .enumerate()
            .filter_map(|(position, row)| {
                let id = &row.file_name;
                let kind = plan.kind_of(id)?;
                if PreparedDescriptor::checked(kind) {
                    reference_positions.insert(id.clone(), position);
                }
                // Owned rows take part in validation and re-reads but get
                // their qualified names in the owner pass below.
                if plan.owned_kinds.contains_key(id) {
                    return None;
                }
                has_names(kind).then(|| (position, row, kind, inputs.remove(id)))
            })
            .collect::<Vec<_>>();
        let (named, mut prepared_children) = parallel::install_memory_bound_or_inline(|| {
            rayon::join(
                || {
                    top_level
                        .into_par_iter()
                        .map(|(position, row, kind, input)| {
                            let mut owner_name = None;
                            let result =
                                (|| -> Result<(ObjectNames, Option<(String, PreparedRow)>)> {
                                    let stored = raw_by_name
                                        .get(row.file_name.as_str())
                                        .ok_or_else(|| anyhow!("no stored row"))?
                                        .binary_bytes()?;
                                    let input =
                                        input.as_ref().filter(|input| input.matches(&stored));
                                    let selected = input.is_some_and(|input| input.selected);
                                    if kind == ibcmd_schema::interface::InterfaceLayout::KIND
                                        && selected
                                        && let Some(input) = input
                                        && let Some((names, xml)) = input.validated_xml.as_deref()
                                    {
                                        #[cfg(test)]
                                        plan.count_decode(&row.file_name);
                                        return Ok((
                                            names.clone(),
                                            Some((
                                                row.file_name.clone(),
                                                PreparedRow {
                                                    stored: input.stored.clone(),
                                                    descriptor: PreparedDescriptor::Xml(
                                                        xml.clone(),
                                                    ),
                                                },
                                            )),
                                        ));
                                    }
                                    let raw = raw_for_model(input, &stored)?;
                                    let ((names, descriptor), upgraded) =
                                        decode_raw_or_upgraded_used(
                                            &raw,
                                            &row.file_name,
                                            |text, upgraded| {
                                                let tree = model_tree(input, text, upgraded)?;
                                                // Incremental export has no retained inputs until
                                                // selection. Bind references against the same full
                                                // index as in an ordinary export.
                                                let checked_without_input = input.is_none()
                                                    && PreparedDescriptor::checked(kind);
                                                // The enum list and the default style affect
                                                // references in other rows of a full export.
                                                let check_references = plan.full_inventory.is_some()
                                                    && matches!(
                                                        kind,
                                                        ibcmd_format_schema::enum_object::KIND
                                                            | ibcmd_schema::metadata_kind::CONFIGURATION_KIND
                                                    );
                                                if (selected
                                                    || checked_without_input
                                                    || check_references)
                                                    && !upgraded
                                                    && let Some((names, descriptor)) =
                                                        PreparedDescriptor::prepare(
                                                            kind,
                                                            &tree,
                                                            &plan.version,
                                                            position,
                                                        )
                                                        .inspect_err(|_| {
                                                            owner_name = subsystem_owner_name(
                                                                kind,
                                                                &tree,
                                                                &row.file_name,
                                                            );
                                                        })?
                                                {
                                                    #[cfg(test)]
                                                    plan.count_decode(&row.file_name);
                                                    return Ok((names, Some(descriptor)));
                                                }
                                                #[cfg(test)]
                                                plan.count_decode(&row.file_name);
                                                if upgraded
                                                    || !(selected
                                                        || (input.is_none() && has_ir_codec(kind)))
                                                {
                                                    return Ok((object_names(kind, &tree)?, None));
                                                }
                                                let (names, headers) =
                                                    IndexedHeaders::capture(|| {
                                                        object_names(kind, &tree)
                                                    });
                                                Ok((
                                                    names?,
                                                    Some(PreparedDescriptor::Tree(tree, headers)),
                                                ))
                                            },
                                        )?;
                                    let prepared = if upgraded {
                                        None
                                    } else {
                                        descriptor.map(|descriptor| {
                                            let stored = input.map_or_else(
                                                || std::sync::Arc::from(stored.as_ref()),
                                                |input| input.stored.clone(),
                                            );
                                            (
                                                row.file_name.clone(),
                                                PreparedRow { stored, descriptor },
                                            )
                                        })
                                    };
                                    Ok((names, prepared))
                                })();
                            (
                                kind,
                                row.file_name.as_str(),
                                result.map_err(|error| (error, owner_name)),
                            )
                        })
                        .collect::<Vec<_>>()
                },
                || {
                    // Only the qualified name needs the owner. Parse the stored child
                    // while the other workers are preparing the top-level objects.
                    plan.owned
                        .par_iter()
                        .filter_map(|(_, kind, id)| {
                            let input = inputs.get(id).filter(|_| has_owned_names(kind))?;
                            // Keep errors for the ordinary, ordered name pass.
                            let tree = input.tree().ok()?;
                            if !input.selected {
                                return None;
                            }
                            // Only the output path of an owned form or template
                            // needs the owner's name. Its XML does not.
                            let prepared =
                                PreparedDescriptor::prepare_other(kind, &tree, &plan.version)?;
                            Some((id.as_str(), prepared))
                        })
                        .collect::<HashMap<_, _>>()
                },
            )
        });
        let mut index = NameIndex::default();
        // Only successful decodes of the row itself contribute to the proof.
        // Recovered headers, inline child names and legacy indexes still
        // resolve references, but cannot vouch for a row's generated types.
        let mut decoded = std::collections::HashSet::new();
        let mut enum_owners = Vec::new();
        let check_detached_members = extension_context.is_none()
            && plan.full_inventory.is_none()
            && legacy.is_some_and(|names| {
                names.include_config_save
                    && names.orphans.uncertainty.is_none()
                    && !names.orphans.unclaimed.is_empty()
            });
        let proves_identity = |id: &str, kind: &str, names: &ObjectNames| {
            (plan.full_inventory.is_some() || check_detached_members)
                && names.uuid.eq_ignore_ascii_case(id)
                && names.has_generated_types_for(kind)
        };
        let mut prepared_rows = HashMap::new();
        for (kind, file_name, result) in named {
            match result {
                Ok((names, prepared)) => {
                    if proves_identity(file_name, kind, &names) {
                        decoded.insert(file_name);
                        if plan.full_inventory.is_some()
                            && kind == ibcmd_format_schema::enum_object::KIND
                        {
                            enum_owners.push(file_name);
                        }
                    }
                    *report.rows_by_kind.entry(kind.to_string()).or_default() += 1;
                    index.add(&names);
                    if let Some((file_name, row)) = prepared {
                        prepared_rows.insert(file_name, row);
                    }
                }
                Err((error, owner_name)) => {
                    if let Some(name) = owner_name {
                        index.insert_name(file_name, &name);
                    }
                    // The name pass can reject a present value before a relative
                    // path exists. Keep that refusal with the affected row only.
                    let line = format!("{error:#}");
                    let refusal = match error.downcast_ref::<UnsupportedDescriptorValue>() {
                        Some(value) => Some(PreparedDescriptor::Invalid(value.clone())),
                        None if PreparedDescriptor::checked(kind) => {
                            Some(PreparedDescriptor::Malformed(line.clone()))
                        }
                        None => None,
                    };
                    if let Some(descriptor) = refusal
                        && let Some(row) = raw_by_name.get(file_name)
                    {
                        prepared_rows.insert(
                            file_name.to_owned(),
                            PreparedRow {
                                stored: row.binary_bytes()?.into_owned().into(),
                                descriptor,
                            },
                        );
                    }
                    let line = line.lines().next().unwrap_or_default();
                    *report
                        .failures
                        .entry(format!("{kind}: {line}"))
                        .or_default() += 1;
                }
            }
        }
        if let Some(root) = &plan.root {
            index.insert_name(root, "Configuration");
        }

        // Top-level objects of the other kinds: the root row's kind and the
        // row's own name.
        for row in texts {
            if let Some(kind) = plan.kinds.get(row.file_name.as_str())
                && !has_names(kind)
            {
                *report
                    .legacy_rows_by_kind
                    .entry(kind.to_string())
                    .or_default() += 1;
                if let Some(header) = row.header.as_ref()
                    && index.insert_name(&row.file_name, &format!("{kind}.{}", header.name))
                {
                    report.legacy_names += 1;
                }
            }
        }

        // Owned objects under their owner's name, owners first.
        let texts_by_name = texts
            .iter()
            .map(|row| (row.file_name.as_str(), row))
            .collect::<HashMap<_, _>>();
        for (owner, kind, uuid) in &plan.owned {
            let Some(owner_name) = index.name(owner).map(str::to_string) else {
                continue;
            };
            // A kind that reads its owned rows gives the object, its children
            // and its generated types; the others their own name.
            if has_owned_names(kind) {
                let names = (|| -> Result<ObjectNames> {
                    let stored = raw_by_name
                        .get(uuid.as_str())
                        .ok_or_else(|| anyhow!("no stored row"))?
                        .binary_bytes()?;
                    let input = inputs.get(uuid).filter(|input| input.matches(&stored));
                    if let Some(input) = input
                        && let Some((names, descriptor)) = prepared_children.remove(uuid.as_str())
                    {
                        let names = qualify_prepared_names(kind, names, &owner_name)?;
                        #[cfg(test)]
                        plan.count_decode(uuid);
                        prepared_rows.insert(
                            uuid.clone(),
                            PreparedRow {
                                stored: input.stored.clone(),
                                descriptor,
                            },
                        );
                        return Ok(names);
                    }
                    let raw = raw_for_model(input, &stored)?;
                    if DeferredDescriptor::requires_reference_validation(kind)
                        && input.is_none_or(|input| input.selected)
                    {
                        // Incremental exports do not retain the selected inputs yet.
                        let tree = model_tree(input, &raw, false)?;
                        let (names, descriptor) = PreparedDescriptor::prepare(
                            kind,
                            &tree,
                            &plan.version,
                            *reference_positions.get(uuid).ok_or_else(|| {
                                anyhow!("missing source position for {kind} {uuid}")
                            })?,
                        )?
                        .ok_or_else(|| anyhow!("invalid stored descriptor {kind}"))?;
                        let names = qualify_prepared_names(kind, names, &owner_name)?;
                        #[cfg(test)]
                        plan.count_decode(uuid);
                        prepared_rows.insert(
                            uuid.clone(),
                            PreparedRow {
                                stored: stored.into_owned().into(),
                                descriptor,
                            },
                        );
                        return Ok(names);
                    }
                    let ((names, tree, headers), upgraded) =
                        decode_raw_or_upgraded_used(&raw, uuid, |text, upgraded| {
                            let tree = model_tree(input, text, upgraded)?;
                            let (names, headers) = IndexedHeaders::capture(|| {
                                owned_object_names(kind, &tree, &owner_name)
                            });
                            Ok((names?, tree, headers))
                        })?;
                    if !upgraded && let Some(input) = input.filter(|input| input.selected) {
                        prepared_rows.insert(
                            uuid.clone(),
                            PreparedRow {
                                stored: input.stored.clone(),
                                descriptor: PreparedDescriptor::Tree(tree, headers),
                            },
                        );
                    }
                    Ok(names)
                })();
                match names {
                    Ok(names) => {
                        if proves_identity(uuid, kind, &names) {
                            decoded.insert(uuid.as_str());
                        }
                        index.set_name(&names.uuid, &names.full_name);
                        index.add(&names);
                        *report.rows_by_kind.entry(kind.to_string()).or_default() += 1;
                        report.owned_names += 1;
                        continue;
                    }
                    Err(error) => {
                        let line = format!("{error:#}");
                        if DeferredDescriptor::requires_reference_validation(kind)
                            && let Some(row) = raw_by_name.get(uuid.as_str())
                        {
                            prepared_rows.insert(
                                uuid.clone(),
                                PreparedRow {
                                    stored: row.binary_bytes()?.into_owned().into(),
                                    descriptor: PreparedDescriptor::Malformed(line.clone()),
                                },
                            );
                        }
                        let line = line.lines().next().unwrap_or_default();
                        *report
                            .failures
                            .entry(format!("{kind}: {line}"))
                            .or_default() += 1;
                    }
                }
            }
            let Some(header) = texts_by_name
                .get(uuid.as_str())
                .and_then(|row| row.header.as_ref())
            else {
                continue;
            };
            index.set_name(uuid, &format!("{owner_name}.{kind}.{}", header.name));
            report.owned_names += 1;
        }
        // While some kind's rows cannot name themselves: what the owners'
        // lists did not name from the legacy path indexes, and the children
        // and generated types of those kinds from the legacy object
        // references and type index.
        drop(inputs);
        // A row outside the plan forces names_from_rows_alone to return false.
        // Keep the template accounting exception out of the reference index.
        let detached = |id: &str| legacy.is_some_and(|names| names.orphans.contains_row(id));
        if let Some(legacy) = legacy {
            report.used_legacy_indexes = true;
            for (uuid, form_ref) in legacy.form_refs {
                if let Some(name) = form_source_reference_name(form_ref)
                    && index.insert_name(uuid, &name)
                {
                    report.legacy_owned_names += 1;
                }
            }
            for (uuid, template_ref) in legacy.template_refs {
                if !detached(uuid)
                    && let Some(name) = template_source_reference_name(template_ref)
                    && index.insert_name(uuid, &name)
                {
                    report.legacy_owned_names += 1;
                }
            }
            for (uuid, name) in legacy.object_refs {
                if detached(uuid)
                    || root_kind(name) == ibcmd_schema::metadata_kind::CONFIGURATION_KIND
                {
                    continue;
                }
                if index.insert_name(uuid, name) {
                    report.legacy_names += 1;
                }
            }
            for (type_id, name) in legacy.type_index {
                let name = name.strip_prefix("cfg:").unwrap_or(name);
                if index.insert_type(type_id, name) {
                    report.legacy_types += 1;
                }
            }
        }

        if let Some(foreign) = foreign {
            for (uuid, name) in &foreign.objects {
                index.insert_name(uuid, name);
            }
            if let Some(legacy) = legacy {
                for (type_id, reference, _) in &foreign.types {
                    if legacy.type_index.contains_key(type_id) {
                        index.insert_type_override(type_id, reference);
                    }
                }
            }
        }
        if let Some(ext) = extension_context {
            bind_extension_names(&mut index, ext);
        }

        // Header-only recovery can skip an absent collection. Only the
        // indexed decoder required every enum value. Resolve deferred colors
        // now that the names are available regardless of descriptor order.
        let mut value_owners = std::collections::HashSet::new();
        for id in enum_owners {
            if let Some(row) = prepared_rows.get_mut(id)
                && let PreparedDescriptor::Indexed(descriptor) = &mut row.descriptor
                && descriptor.finish_enum_values(&index)
                && let Some(owner) = index.name(id)
            {
                value_owners.insert(owner.to_owned());
            }
        }

        // Predefined items, from the bodies, under their owner's full name.
        let items = parallel::install_memory_bound_or_inline(|| {
            predefined_rows
                .par_iter()
                .filter_map(|row| {
                    let (owner, suffix) = row.file_name.split_once('.')?;
                    let kind = *plan.kinds.get(owner)?;
                    (predefined_suffix(kind) == Some(suffix)).then_some(())?;
                    let names =
                        raw_row_text(row).and_then(|text| predefined_names_from_row(kind, &text));
                    Some((owner, names))
                })
                .collect::<Vec<_>>()
        });
        for (owner, result) in items {
            let Ok(names) = result else {
                // An unreadable body contributes no proof of absence.
                continue;
            };
            report.predefined_bodies += 1;
            let Some(owner) = index.name(owner).map(str::to_string) else {
                continue;
            };
            for (uuid, name) in names.items {
                index.insert_predefined(&owner, &uuid, &name);
            }
            if names.complete && plan.full_inventory.is_some() {
                value_owners.insert(owner);
            }
        }

        // A missing declaration can be the second (or later) failed row.
        // Keep its identity independently of the first failure diagnostic.
        for id in plan
            .kinds
            .keys()
            .chain(plan.owned_kinds.keys())
            .chain(&plan.unfetched_owned)
        {
            index.note_object(id);
        }
        if extension_context.is_none()
            && let Some(mut inventory) = plan.full_inventory.take()
        {
            // The physical row is real, but no longer a reference target.
            if let Some(names) = legacy {
                for id in names.orphans.unclaimed.keys() {
                    if detached(id) {
                        inventory.remove(&id.to_ascii_lowercase());
                    }
                }
            }
            // Only a verified inventory distinguishes an empty list
            // from a body that was present but skipped or unreadable.
            for (uuid, kind) in &plan.kinds {
                if let Some(suffix) = predefined_suffix(kind)
                    && !inventory.contains(&format!("{uuid}.{suffix}"))
                    && let Some(owner) = index.name(uuid)
                {
                    value_owners.insert(owner.to_owned());
                }
            }
            let pass = plan.name_pass(&decoded, value_owners, &raw_by_name)?;
            index.set_absent_targets(inventory, pass);
        } else {
            for id in raw_by_name.keys().filter(|id| !id.contains('.')) {
                if extension_context.is_none() && detached(id) {
                    index.note_detached_object(id);
                } else {
                    index.note_object(id);
                }
            }
            // A failed live decoder could hide a second declaration of the
            // same attribute or type. Never infer absence from that gap.
            let complete = check_detached_members
                && plan.unfetched_owned.is_empty()
                && plan
                    .root
                    .iter()
                    .chain(plan.kinds.keys())
                    .chain(plan.owned_kinds.keys())
                    .all(|id| decoded.contains(id.as_str()));
            for row in texts {
                if detached(&row.file_name) {
                    if complete
                        && let Some(stored) = raw_by_name.get(row.file_name.as_str())
                        && let Some(names) = detached_members(row, stored)
                    {
                        index.note_detached_members(&names);
                    }
                } else if plan.kind_of(&row.file_name).is_none() {
                    note_unplanned_children(&mut index, row);
                }
            }
        }

        drop(decoded);
        let (names, types, predefined) = index.sizes();
        report.names = names;
        report.types = types;
        report.predefined = predefined;
        let source_directories = descriptor_directories(&plan, &index)?;
        let context = ExportContext {
            names: index,
            version: plan.version.clone(),
            compat: plan.compat,
        };
        #[cfg(test)]
        if let Some(trace) = &mut plan.trace {
            trace.capture(&prepared_rows);
        }
        // Root preflight can replace the parsed descriptor with cached XML.
        // Keep the style decision available for subsequent body exports.
        let absent_default_style = plan
            .root
            .as_ref()
            .and_then(|id| prepared_rows.get(id))
            .and_then(|row| match &row.descriptor {
                PreparedDescriptor::Configuration(root) => root.default_style_uuid(),
                _ => None,
            })
            .is_some_and(|uuid| context.names.absent_object(uuid) == Some(true));
        // Resolve and serialize each selected descriptor in one
        // worker, freeing the IR before the next job. Keep any errors local
        // to this descriptor for the normal ordered validation/output pass.
        let prepared_rows = parallel::install_memory_bound_or_inline(|| {
            prepared_rows
                .into_par_iter()
                .map(|(id, mut row)| {
                    row.descriptor = row.descriptor.resolve(&context);
                    (id, row)
                })
                .collect()
        });

        Ok(Self {
            context,
            plan,
            source_directories,
            extension: extension_context.is_some(),
            report,
            reference_positions,
            prepared_rows,
            absent_default_style,
            #[cfg(test)]
            rows_reusing_headers: Default::default(),
        })
    }

    pub(super) fn configuration_id(&self) -> Option<&str> {
        self.plan.root.as_deref()
    }

    /// A rejected value can leave the root without a child name. If root
    /// preflight stops the batches, report the same stored value errors
    /// that export_row would have returned before looking up a path.
    pub(super) fn invalid_values(&self, selected: &BTreeSet<String>) -> BTreeMap<String, String> {
        selected
            .iter()
            .filter_map(|id| match &self.prepared_rows.get(id)?.descriptor {
                PreparedDescriptor::Invalid(value) => Some((id.clone(), value.to_string())),
                _ => None,
            })
            .collect()
    }

    /// Render the selected main root before an overwrite or sync can change
    /// any files. The batch reader reuses this XML only for identical bytes.
    pub(super) fn prepare_configuration(
        &mut self,
        selected: &BTreeSet<String>,
        rows: &[ConfigRow],
        texts: &BTreeMap<&str, &MetadataTextRow>,
    ) -> Result<()> {
        let Some(id) = self.plan.root.as_deref() else {
            return Ok(());
        };
        if self.extension || !selected.contains(id) {
            return Ok(());
        }
        let row = rows
            .iter()
            .find(|row| row.file_name == id)
            .context("configuration descriptor row is missing")?;
        let stored = row.binary_bytes()?;
        let text = texts
            .get(id)
            .context("configuration descriptor text is missing")?;
        let descriptor = self
            .export_row(text, &stored)
            .context("no configuration descriptor decoder")??;
        self.prepared_rows.insert(
            id.to_owned(),
            PreparedRow {
                stored: std::sync::Arc::from(stored.as_ref()),
                descriptor: PreparedDescriptor::Xml(String::from_utf8(descriptor.xml)?),
            },
        );
        Ok(())
    }

    pub(super) fn has_checked_references(&self, id: &str) -> bool {
        self.plan
            .kind_of(id)
            .is_some_and(PreparedDescriptor::checked)
    }

    /// Refuse a failed projection before writing any selected descriptor.
    /// A dependency or an unchanged descriptor is not part of this batch.
    pub(super) fn validate_reference_publication(&self, selected: &BTreeSet<String>) -> Result<()> {
        self.validate_references_with(selected, std::convert::identity)
    }

    /// A wider inventory can help only after a successful decode. Keep
    /// malformed rows, invalid values and command diagnostics unchanged.
    pub(super) fn validate_references_with(
        &self,
        selected: &BTreeSet<String>,
        on_unresolved: impl FnOnce(anyhow::Error) -> anyhow::Error,
    ) -> Result<()> {
        let failures = selected
            .iter()
            .filter_map(|id| self.prepared_rows.get(id))
            .filter_map(|row| match &row.descriptor {
                PreparedDescriptor::References(errors) => Some(errors.as_slice()),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        command_references::finish(failures)?;
        for id in selected {
            if !self.has_checked_references(id) {
                continue;
            }
            if let Some(row) = self.prepared_rows.get(id) {
                match &row.descriptor {
                    PreparedDescriptor::Malformed(message) => bail!("{id}: {message}"),
                    PreparedDescriptor::Unresolved(message) => {
                        return Err(on_unresolved(anyhow!("{id}: {message}")));
                    }
                    PreparedDescriptor::Invalid(value) => {
                        return Err(anyhow!(value.clone())).context(id.clone());
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub(super) fn absent_default_style(&self) -> bool {
        self.absent_default_style
    }

    pub(super) fn names(&self) -> &NameIndex {
        &self.context.names
    }

    pub(super) fn declared_kind(&self, id: &str) -> Option<&'static str> {
        self.plan.kind_of(id)
    }

    /// A ready XML descriptor has already passed the IR decoder. Its path
    /// and collisions are still checked alongside all other descriptors.
    fn with_stored_row<T>(
        &self,
        file_name: &str,
        stored: &[u8],
        kind: &str,
        ready: impl FnOnce(Cow<'_, str>) -> T,
        mut op: impl FnMut(&Brace, bool) -> Result<T>,
    ) -> Result<T> {
        if let Some(prepared) = self
            .prepared_rows
            .get(file_name)
            .filter(|prepared| prepared.stored.as_ref() == stored)
        {
            let result = match &prepared.descriptor {
                PreparedDescriptor::Malformed(message)
                | PreparedDescriptor::Unresolved(message) => Err(anyhow!("{message}")),
                PreparedDescriptor::References(errors) => {
                    Err(InvalidReferences(errors.clone()).into())
                }
                PreparedDescriptor::Indexed(_)
                | PreparedDescriptor::CommonCommand(..)
                | PreparedDescriptor::Service(..)
                | PreparedDescriptor::Style(..) => {
                    unreachable!("each indexed row is resolved before export")
                }
                PreparedDescriptor::Configuration(root) => {
                    root.render(&self.context).map(|xml| ready(Cow::Owned(xml)))
                }
                PreparedDescriptor::Invalid(value) => Err(anyhow!(value.clone())),
                PreparedDescriptor::Xml(xml) => Ok(ready(Cow::Borrowed(xml))),
                PreparedDescriptor::Deferred(object) => {
                    Ok(ready(Cow::Owned(object.render(&self.context.names)?)))
                }
                PreparedDescriptor::Tree(tree, headers) => {
                    let (result, _hits) = headers.reuse(|| op(tree, false));
                    #[cfg(test)]
                    self.rows_reusing_headers
                        .fetch_add(usize::from(_hits > 0), std::sync::atomic::Ordering::Relaxed);
                    result
                }
            };
            return match result {
                Err(error) if !has_ir_codec(kind) && !error.is::<UnsupportedDescriptorValue>() => {
                    // A legacy descriptor can name itself in the original
                    // layout but require an upgrade to render its values.
                    let raw = raw_row_bytes(stored)?;
                    let Some(upgraded) = upgrade_inflated_row(&raw, file_name) else {
                        return Err(error);
                    };
                    op(&parse_row(&upgraded)?, true)
                }
                result => result,
            };
        }
        let input = self
            .plan
            .inputs
            .get(file_name)
            .filter(|input| input.matches(stored));
        let raw = raw_for_model(input, stored)?;
        decode_raw_or_upgraded(&raw, file_name, |text, upgraded| {
            let tree = model_tree(input, text, upgraded)?;
            op(&tree, upgraded)
        })
    }

    fn validate_parsed_row(
        &self,
        kind: &str,
        file_name: &str,
        tree: &ibcmd_metadata_model::metadata_model::brace::Brace,
        upgraded: bool,
    ) -> Result<()> {
        #[cfg(test)]
        self.plan.count_decode(file_name);
        if PreparedDescriptor::checked(kind) {
            return self.checked_xml(kind, file_name, tree).map(|_| ());
        }
        if try_decode_descriptor_ir(kind, tree, &self.context)?.is_some() {
            return Ok(());
        }
        self.decode_object_for_row(kind, file_name, tree, upgraded)
            .map(|_| ())
    }

    fn checked_xml(&self, kind: &str, file_name: &str, tree: &Brace) -> Result<String> {
        let &position = self
            .reference_positions
            .get(file_name)
            .ok_or_else(|| anyhow!("missing source position for {kind} {file_name}"))?;
        let (_, prepared) = PreparedDescriptor::prepare(kind, tree, &self.plan.version, position)?
            .ok_or_else(|| anyhow!("unsupported descriptor {kind}"))?;
        match prepared.resolve(&self.context) {
            PreparedDescriptor::References(errors) => Err(InvalidReferences(errors).into()),
            PreparedDescriptor::Invalid(value) => Err(value.into()),
            PreparedDescriptor::Unresolved(message) => bail!("{message}"),
            PreparedDescriptor::Xml(xml) => Ok(xml),
            _ => bail!("unresolved descriptor {kind}"),
        }
    }

    fn render_parsed_row(
        &self,
        kind: &str,
        file_name: &str,
        tree: &ibcmd_metadata_model::metadata_model::brace::Brace,
        upgraded: bool,
    ) -> Result<RenderedRow> {
        #[cfg(test)]
        self.plan.count_decode(file_name);
        if PreparedDescriptor::checked(kind) {
            return self
                .checked_xml(kind, file_name, tree)
                .map(RenderedRow::Xml);
        }
        if let Some(xml) = try_export_descriptor_xml(kind, tree, &self.context)? {
            return Ok(RenderedRow::Xml(xml));
        }
        Ok(RenderedRow::Element(
            self.decode_object_for_row(kind, file_name, tree, upgraded)?,
        ))
    }

    /// Validate known scalar domains without requiring a model output path.
    /// A generic decoder coverage gap still belongs to the legacy writer;
    /// a typed invalid value must never become that writer's guessed default.
    pub(super) fn validate_descriptor_values(&self, file_name: &str, stored: &[u8]) -> Result<()> {
        let Some(kind) = self
            .plan
            .kind_of(file_name)
            .filter(|kind| has_decoder(kind))
        else {
            return Ok(());
        };
        let result = self.with_stored_row(
            file_name,
            stored,
            kind,
            |_| (),
            |tree, upgraded| self.validate_parsed_row(kind, file_name, tree, upgraded),
        );
        if let Err(error) = result
            && (PreparedDescriptor::checked(kind)
                || kind == ibcmd_schema::interface::InterfaceLayout::KIND
                || error.is::<UnsupportedDescriptorValue>())
        {
            return Err(error).context("stored descriptor has an unsupported value");
        }
        Ok(())
    }

    fn decode_object_for_row(
        &self,
        kind: &str,
        file_name: &str,
        tree: &ibcmd_metadata_model::metadata_model::brace::Brace,
        upgraded: bool,
    ) -> Result<ibcmd_metadata_model::metadata_model::xml::Element> {
        let retry_legacy_upgraded = |error: anyhow::Error| -> Result<_> {
            if !upgraded
                || self.plan.root.as_deref() == Some(file_name)
                || self.context.compat < Compat(8, 3, 27)
                || error.is::<UnsupportedDescriptorValue>()
            {
                return Err(error);
            }
            let legacy_context = ExportContext {
                names: self.context.names.clone(),
                version: self.context.version.clone(),
                compat: Compat(8, 3, 24),
            };
            decode_object(kind, tree, &legacy_context)
        };
        match decode_object(kind, tree, &self.context) {
            Ok(object) => Ok(object),
            Err(error) if error.is::<UnsupportedDescriptorValue>() => Err(error),
            Err(error) if self.plan.root.as_deref() != Some(file_name) => {
                let [major, minor, patch] =
                    ibcmd_platform_spec::platform::of_xml_dialect(&self.context.version).release();
                let platform_compat = Compat(major, minor, patch);
                if platform_compat != self.context.compat {
                    let platform_context = ExportContext {
                        names: self.context.names.clone(),
                        version: self.context.version.clone(),
                        compat: platform_compat,
                    };
                    match decode_object(kind, tree, &platform_context) {
                        Ok(object) => return Ok(object),
                        Err(platform_error)
                            if platform_error.is::<UnsupportedDescriptorValue>() =>
                        {
                            return Err(platform_error);
                        }
                        Err(platform_error) => return retry_legacy_upgraded(platform_error),
                    }
                }
                retry_legacy_upgraded(error)
            }
            Err(error) => Err(error),
        }
    }

    /// The descriptor XML of a row through the model, or `None` when its kind
    /// has no decoder: the legacy converter writes it then.
    pub(super) fn export_row(
        &self,
        row: &MetadataTextRow,
        stored: &[u8],
    ) -> Option<Result<ExtractedMetadataSourceXml>> {
        let kind = self.plan.kind_of(&row.file_name)?;
        if !has_decoder(kind) {
            return None;
        }
        // Extension root `Configuration.xml` uses `extension::root::extension_root_xml`
        // (controlled properties, `NamePrefix`, `ConfigurationExtensionPurpose`).
        if self.extension && self.plan.root.as_deref() == Some(row.file_name.as_str()) {
            return None;
        }
        if let Some(prepared) = self.prepared_rows.get(&row.file_name)
            && let PreparedDescriptor::Invalid(value) = &prepared.descriptor
            && prepared.stored.as_ref() == stored
        {
            return Some(Err(anyhow!(value.clone())));
        }
        let relative_path = self.relative_path(&row.file_name, kind)?;
        Some((|| {
            let decoded = self.with_stored_row(
                &row.file_name,
                stored,
                kind,
                |xml| RenderedRow::Xml(xml.into_owned()),
                |tree, upgraded| self.render_parsed_row(kind, &row.file_name, tree, upgraded),
            )?;
            let xml = match decoded {
                RenderedRow::Xml(xml) => xml,
                RenderedRow::Element(object) => {
                    if self.extension
                        && kind == ibcmd_schema::common_attribute::SessionParameterLayout::KIND
                        && let Some(ext) = extension::active()
                        && let Some(header) = ext.adopted(&row.file_name)
                        && object
                            .children
                            .first()
                            .and_then(|props| props.children.get(3))
                            .is_some_and(|t| t.children.is_empty() && t.text.is_empty())
                        && header
                            .properties
                            .iter()
                            .any(|(guid, _)| extension::properties::is_type_property(guid))
                    {
                        bail!("adopted SessionParameter controls Type with an empty pattern");
                    }
                    write_document(&object, &self.context.version)
                }
            };
            Ok(ExtractedMetadataSourceXml {
                relative_path,
                xml: xml.into_bytes(),
            })
        })())
    }

    /// A bad field can prevent the IR decoder from contributing a name.
    /// Its verified top-level header still identifies the requested file.
    /// This path is only for validation, never for output or references.
    pub(super) fn validation_path(
        &self,
        file_name: &str,
        header: Option<&MetadataHeader>,
    ) -> Option<PathBuf> {
        let kind = self.plan.kind_of(file_name)?;
        self.relative_path(file_name, kind).or_else(|| {
            let header = header?;
            if !self.plan.kinds.contains_key(file_name)
                || header.uuid != file_name
                || !ibcmd_1c_text::is_source_path_segment(&header.name)
            {
                return None;
            }
            Some(PathBuf::from(kind_folder(kind)?).join(format!("{}.xml", header.name)))
        })
    }

    /// Exports a pre-inflated [`MetadataTextRow`] through the model.
    /// The IR decodes form descriptors at their stored revision.
    pub(super) fn export_text_row(
        &self,
        row: &MetadataTextRow,
    ) -> Option<Result<ExtractedMetadataSourceXml>> {
        let kind = self.plan.kind_of(&row.file_name)?;
        if !has_decoder(kind) {
            return None;
        }
        let relative_path = self.relative_path(&row.file_name, kind)?;
        Some((|| {
            let tree = parse_row(row.text.as_bytes())?;
            let xml = match self.render_parsed_row(kind, &row.file_name, &tree, false)? {
                RenderedRow::Xml(xml) => xml,
                RenderedRow::Element(object) => write_document(&object, &self.context.version),
            };
            Ok(ExtractedMetadataSourceXml {
                relative_path,
                xml: xml.into_bytes(),
            })
        })())
    }

    /// `Configuration.xml`, `Catalogs/X.xml`, `Catalogs/X/Forms/F.xml`,
    /// `Subsystems/A/Subsystems/B.xml`: the folders follow the full name.
    fn relative_path(&self, file_name: &str, kind: &str) -> Option<PathBuf> {
        if kind == "Configuration" {
            return Some(PathBuf::from(CONFIGURATION_XML));
        }
        let mut path = self.source_directories.get(file_name)?.clone();
        path.as_mut_os_string().push(".xml");
        Some(path)
    }

    /// One line on stderr: what the index holds and where it came from.
    pub(super) fn log_summary(&self, elapsed_ms: u64) {
        if quiet_summaries() {
            return;
        }
        let report = &self.report;
        let rows = report.rows_by_kind.values().sum::<usize>();
        let failed = report.failures.values().sum::<usize>();
        eprintln!(
            "model export: name index of {} names, {} types, {} predefined items in {elapsed_ms} ms; \
             object_names read {rows} rows ({failed} failed) of {} kinds, {} owned objects named \
             through their owner; the legacy indexes {} ({} names, {} types)",
            report.names,
            report.types,
            report.predefined,
            report.rows_by_kind.len(),
            report.owned_names,
            if report.used_legacy_indexes {
                "consulted"
            } else {
                "not consulted"
            },
            report.legacy_names + report.legacy_owned_names,
            report.legacy_types,
        );
        for (failure, count) in report.failures.iter().take(10) {
            eprintln!("model export: object_names failed {count}x: {failure}");
        }
    }
}

// ---------------------------------------------------------------------------
// The platform an export is for.

/// Whether the configuration of `mssql-dump-config`'s source -- the database,
/// or the `--rows-dir` folder -- is kept in compatibility 8.5 or later: its
/// Configuration row stores the `{76,...}` tuple. Such a configuration can
/// only be 8.5.1's (the settings' export rule); an older one says nothing
/// about the platform, since 8.5 runs 8.3.27-compatible configurations too.
/// Resolves the export's published storage view, including a completed stage
/// for the main configuration, then reads the root service row and its Configuration row.
pub fn configuration_compatibility_8_5_or_later(args: &MssqlDumpConfigArgs) -> Result<bool> {
    configuration_compatibility_with_snapshot(args).map(|(compatible, _)| compatible)
}

/// Return any PostgreSQL probe rows to the resolving operation, never a global cache.
#[doc(hidden)]
pub fn configuration_compatibility_with_snapshot(
    args: &MssqlDumpConfigArgs,
) -> Result<(bool, Option<PostgresExportSnapshot>)> {
    if args.rows_dir.is_none()
        && args.file_infobase.is_none()
        && let Some(target) = &args.postgres
    {
        let (rows, snapshot) = super::postgres_infobase::load_for_probe(target)?;
        // An empty effective main configuration has no compatibility row.
        // Retain the same snapshot for the default-format query/export.
        // Nonempty views with a missing root remain errors.
        let headers = rows.headers(
            &args.database,
            MssqlConfigurationTableRole::Current.sql_name(),
            &BTreeSet::new(),
        )?;
        if headers.is_empty() {
            return Ok((false, Some(snapshot)));
        }
        let read = |name: &str| -> Result<ibcmd_metadata_model::metadata_model::brace::Brace> {
            let names = BTreeSet::from([name.to_owned()]);
            let row = rows
                .rows_named(
                    &args.database,
                    MssqlConfigurationTableRole::Current.sql_name(),
                    &names,
                )?
                .into_iter()
                .find(|row| row.file_name == name)
                .ok_or_else(|| anyhow!("the Config table has no `{name}` row"))?;
            let text = inflate_raw_deflate(&row.binary)
                .with_context(|| format!("failed to inflate the `{name}` row"))?;
            parse_row(&text).with_context(|| format!("failed to parse the `{name}` row"))
        };
        return Ok((configuration_compatibility_from_read(read)?, Some(snapshot)));
    }
    let _offline = match (&args.rows_dir, &args.file_infobase) {
        (Some(dir), _) => Some(offline_rows::activate(dir)?),
        (None, Some(path)) => Some(offline_rows::activate_shared(
            super::file_infobase::read_rows(path)?,
        )?),
        (None, None) => None,
    };
    let password = sql_password(
        args.sql_user.as_deref(),
        args.sql_pwd.as_deref(),
        &args.sql_pwd_env,
    );
    // `--rows-dir` answers every read from its folder; no login is needed.
    let sql = if args.rows_dir.is_some() || args.file_infobase.is_some() || args.postgres.is_some()
    {
        crate::sql::SqlExec::detached("the rows come from a folder, a file infobase or PostgreSQL")
    } else {
        super::sql_for_export(args, password.as_deref())?
    };
    Ok((
        configuration_compatibility_from_storage(&sql, &args.database, args.main_configuration)?,
        None,
    ))
}

#[doc(hidden)]
pub fn configuration_compatibility_from_storage(
    sql: &crate::sql::SqlExec,
    database: &str,
    main_configuration: bool,
) -> Result<bool> {
    let _views = dynamic_generation::StorageViewScope::begin(database);
    let read = |name: &str| -> Result<ibcmd_metadata_model::metadata_model::brace::Brace> {
        let names = BTreeSet::from([name.to_string()]);
        let rows = fetch_binary_rows(
            sql,
            database,
            MssqlConfigurationTableRole::Current.sql_name(),
            &names,
            false,
        )?;
        let row = rows
            .into_iter()
            .find(|row| row.file_name == name)
            .ok_or_else(|| anyhow!("the Config table has no `{name}` row"))?;
        let text = inflate_raw_deflate(&row.binary)
            .with_context(|| format!("failed to inflate the `{name}` row"))?;
        parse_row(&text).with_context(|| format!("failed to parse the `{name}` row"))
    };
    // No row at all: the default configuration of an empty infobase
    // (#469), which keeps no compatibility mode to tell.
    let table = MssqlConfigurationTableRole::Current.sql_name();
    let selected = BTreeSet::new();
    let headers = fetch_row_headers(sql, database, table, &selected)?;
    let headers =
        install_storage_overlay(sql, database, table, &selected, headers, main_configuration)?;
    if headers.is_empty() {
        return Ok(false);
    }
    configuration_compatibility_from_read(read)
}

fn configuration_compatibility_from_read(
    read: impl Fn(&str) -> Result<ibcmd_metadata_model::metadata_model::brace::Brace>,
) -> Result<bool> {
    use ibcmd_metadata_model::metadata_model::root::export::{
        root_configuration_uuid, stored_shape,
    };

    let uuid = read("root")
        .and_then(|row| root_configuration_uuid(&row))
        .context("cannot locate Configuration.xml")?;
    let shape = read(&uuid)
        .and_then(|row| stored_shape(&row))
        .with_context(|| format!("cannot read Configuration.xml ({uuid})"))?;
    Ok(shape == ibcmd_metadata_model::metadata_model::root::ConfigurationShape::V76)
}

// ---------------------------------------------------------------------------
// Diagnostics.

/// A descriptor row the model could not write: reported once per row on stderr
/// (the first twenty).
pub(super) fn report_fallback(file_name: &str, error: &anyhow::Error) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static REPORTED: AtomicUsize = AtomicUsize::new(0);
    let text = format!("{error:#}");
    let line = text.lines().next().unwrap_or_default();
    if let Some(ext) = extension::active() {
        ext.note_diagnostic(file_name, line.to_owned());
    }
    if REPORTED.fetch_add(1, Ordering::Relaxed) < 20 {
        eprintln!("model export: {file_name}: {line}");
    }
}

// ---------------------------------------------------------------------------
// The audit: the row-built index against the tree's.

#[derive(Debug, Serialize)]
pub struct NameIndexAudit {
    pub tree_compatibility_mode: Option<String>,
    pub rows_compatibility_mode: Option<String>,
    pub rows: serde_json::Value,
    pub comparison: IndexComparison,
    pub equal: bool,
    pub build_rows_ms: u64,
    pub build_tree_ms: u64,
    /// Of `build_rows_ms`: reading the rows, the legacy indexes, the model's
    /// own plan and index.
    pub fetch_ms: u64,
    pub legacy_ms: u64,
    pub model_ms: u64,
    /// The legacy object references and type index against the row-built
    /// index: whether the body writers could read the latter instead.
    pub object_refs: LegacyMapComparison,
    pub type_index: LegacyMapComparison,
}

/// Builds the index from a folder of stored rows the way the export does and
/// compares it with the one the source tree gives.
pub fn audit_name_index(
    tree: &Path,
    rows_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    max_samples: usize,
) -> Result<NameIndexAudit> {
    let _offline = offline_rows::activate(rows_dir)?;
    let started = Instant::now();
    // The offline rows answer every read; nothing may reach a database.
    let sql = crate::sql::SqlExec::detached("the name-index audit reads a rows folder only");
    let metadata_rows = fetch_metadata_rows(&sql, "", "Config")?;
    let (audit, mut inputs) = audit_for_model(&metadata_rows, true);
    for input in inputs.values_mut() {
        input.selected = false;
    }
    let texts = audit.rows;
    let fetch_ms = elapsed_ms(started);
    let legacy_started = Instant::now();
    let object_refs =
        build_metadata_object_reference_indexes_with_inputs(&texts, &inputs).references;
    let type_index = build_metadata_type_indexes_from_texts(&texts).references;
    let form_refs = build_complete_form_source_reference_index(&texts);
    let template_refs = build_template_source_reference_index_from_texts(&metadata_rows, &texts);
    let legacy_ms = elapsed_ms(legacy_started);
    let model_started = Instant::now();
    let plan = ModelPlan::from_inputs(&metadata_rows, &texts, source_version, false, inputs);
    let predefined_rows =
        fetch_config_rows(&sql, "", "Config", &plan.predefined_body_file_names())?;
    let legacy = LegacyNames {
        include_config_save: false,
        orphans: &OrphanDescriptors::default(),
        object_refs: &object_refs,
        type_index: &type_index,
        form_refs: &form_refs,
        template_refs: &template_refs,
    };
    let complete = plan.names_from_rows_alone(&texts);
    let model = ModelExport::build(
        plan,
        &metadata_rows,
        &texts,
        &predefined_rows,
        (!complete).then_some(&legacy),
        None,
        None,
    )?;
    let model_ms = elapsed_ms(model_started);
    let build_rows_ms = elapsed_ms(started);
    let started = Instant::now();
    let config_index = ConfigIndex::build(tree)?;
    let expected = NameIndex::from_config_index(&config_index);
    let build_tree_ms = elapsed_ms(started);
    let comparison = compare(&expected, model.names(), max_samples);
    let object_refs_comparison = compare_legacy_map(
        "object refs",
        &object_refs,
        model.names().name_entries(),
        max_samples,
    );
    let type_index_comparison = compare_legacy_map(
        "type index",
        &type_index
            .iter()
            .map(|(id, name)| {
                (
                    id.clone(),
                    name.strip_prefix("cfg:").unwrap_or(name).to_string(),
                )
            })
            .collect(),
        model.names().type_entries(),
        max_samples,
    );
    Ok(NameIndexAudit {
        tree_compatibility_mode: config_index.compatibility_mode.clone(),
        rows_compatibility_mode: model.report.compatibility_mode.clone(),
        rows: serde_json::to_value(&model.report)?,
        equal: comparison.is_equal(),
        comparison,
        build_rows_ms,
        build_tree_ms,
        fetch_ms,
        legacy_ms,
        model_ms,
        object_refs: object_refs_comparison,
        type_index: type_index_comparison,
    })
}

/// How a legacy uuid -> name map relates to the row-built index: the keys
/// both hold with the same or another name, and what each holds alone, by
/// the kind the name starts with and its second-to-last segment
/// (`Catalog/Attribute`).
#[derive(Debug, Default, Serialize)]
pub struct LegacyMapComparison {
    pub legacy: usize,
    pub index: usize,
    pub equal: usize,
    pub different: BTreeMap<String, usize>,
    pub legacy_only: BTreeMap<String, usize>,
    pub index_only: BTreeMap<String, usize>,
    pub samples: Vec<String>,
}

fn name_shape(name: &str) -> String {
    let parts = name.split('.').collect::<Vec<_>>();
    match parts.len() {
        0 | 1 => name.to_string(),
        2 => parts[0].to_string(),
        n => format!("{}/{}", parts[0], parts[n - 2]),
    }
}

fn compare_legacy_map<'a>(
    what: &str,
    legacy: &BTreeMap<String, String>,
    index: impl Iterator<Item = (&'a str, &'a str)>,
    max_samples: usize,
) -> LegacyMapComparison {
    let index = index.collect::<HashMap<_, _>>();
    let mut out = LegacyMapComparison {
        legacy: legacy.len(),
        index: index.len(),
        ..LegacyMapComparison::default()
    };
    let sample = |text: String, samples: &mut Vec<String>| {
        if samples.len() < max_samples * 8 {
            samples.push(format!("{what}: {text}"));
        }
    };
    for (uuid, name) in legacy {
        match index.get(uuid.as_str()) {
            Some(found) if *found == name.as_str() => out.equal += 1,
            Some(found) => {
                *out.different.entry(name_shape(name)).or_default() += 1;
                sample(
                    format!("{uuid}: legacy {name}, index {found}"),
                    &mut out.samples,
                );
            }
            None => {
                *out.legacy_only.entry(name_shape(name)).or_default() += 1;
                sample(format!("{uuid}: legacy only {name}"), &mut out.samples);
            }
        }
    }
    for (uuid, name) in &index {
        if !legacy.contains_key(*uuid) {
            *out.index_only.entry(name_shape(name)).or_default() += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsystem_revisions_route_and_export_as_stored_without_a_root() {
        use ibcmd_format_schema::{ProfileId, SUBSYSTEM_CHILD_COLLECTION_ID};
        use ibcmd_ir::brace_codec::encode_subsystem_row;

        let id = "40000000-0000-4000-8000-000000000001";
        let header = format!(r#"{{0,{{0,0,{id}}},"Ops",{{0}},""}}"#);
        let picture = r#"{4,0,{0},"",-1,-1,1,0,""}"#;
        let context = ExportContext {
            names: NameIndex::default(),
            version: "2.20".to_owned(),
            compat: Compat(8, 3, 27),
        };
        for (code, tail) in [(20, ""), (21, ""), (21, ",1"), (22, ",1")] {
            let text = format!(
                "{{1,{{{code},{header},1,{{0,0}},0,{picture},{{0}},{{0,0}}{tail}}},1,{{{SUBSYSTEM_CHILD_COLLECTION_ID},0}}}}"
            );
            let binary = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
            let audit =
                build_metadata_text_rows_audited(&[config_row_from_binary(BinaryConfigRow {
                    file_name: id.to_owned(),
                    part_no: 0,
                    data_size: binary.len() as i64,
                    binary,
                })]);
            assert!(audit.misses.is_empty(), "rev {code}: {:?}", audit.misses);
            let row = &audit.rows[0];
            assert_eq!(row.kind.as_deref(), Some("Subsystem"));
            assert_eq!(row.folder, Some("Subsystems"));
            assert_eq!(row.object_code, Some(code));
            assert_eq!(row.text, text);
            assert_eq!(upgrade_inflated_row(text.as_bytes(), id), None);

            let tree = parse_row(row.text.as_bytes()).unwrap();
            let ir = try_decode_descriptor_ir("Subsystem", &tree, &context)
                .unwrap()
                .unwrap();
            let encoded =
                encode_subsystem_row(&ir, ProfileId::V8_3_27, &ibcmd_ir::MapResolver::default())
                    .unwrap();
            let xml = try_export_descriptor_xml("Subsystem", &tree, &context)
                .unwrap()
                .unwrap();
            assert!(xml.contains("<Name>Ops</Name>"));
            assert!(xml.contains("<IncludeHelpInContents>true</IncludeHelpInContents>"));
            assert_eq!(
                xml.contains("<UseOneCommand>true</UseOneCommand>"),
                !tail.is_empty()
            );
            assert_eq!(
                try_export_descriptor_xml("Subsystem", &encoded, &context).unwrap(),
                Some(xml)
            );
        }
    }

    #[test]
    fn overlay_indexes_headers_without_exporting_descriptor_values() -> Result<()> {
        let rows = [("Reader", 1, 0), ("Broken", 2, 1)].map(|(name, end, terminal)| {
            let id = format!("11111111-1111-4111-8111-11111111111{end}");
            let header = owner_header(&id, name);
            let text = format!("{{1,{{6,{header},1,0,0}},{terminal}}}");
            descriptor_row(id, &parse_row(text.as_bytes()).unwrap())
        });
        let (audit, inputs) = audit_for_model(&rows, true);
        let plan = ModelPlan::from_inputs(
            &rows,
            &audit.rows,
            InfobaseConfigSourceVersion::V2_20,
            true,
            inputs,
        );
        let model = ModelExport::for_overlay(
            plan,
            &audit.rows,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
        );
        assert!(model.prepared_rows.is_empty());
        assert_eq!(model.names().name(&rows[1].file_name), Some("Role.Broken"));
        assert_eq!(
            model
                .plan
                .descriptor_decodes
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        let valid = model
            .export_row(&audit.rows[0], &rows[0].binary_bytes()?)
            .context("role")??;
        assert_eq!(valid.relative_path, Path::new("Roles/Reader.xml"));
        assert!(
            model
                .export_row(&audit.rows[1], &rows[1].binary_bytes()?)
                .context("role")?
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn combined_descriptors_reuse_the_indexed_rows_and_match_reference_xml() {
        measurements::check_combined();
    }

    fn common_module_row(xml: &[u8], profile: ibcmd_format_schema::ProfileId) -> ConfigRow {
        let object = ibcmd_ir::xml_codec::decode_metadata_xml(
            xml,
            ibcmd_format_schema::ObjectKind::CommonModule,
            profile,
            true,
        )
        .unwrap();
        let tree = ibcmd_ir::brace_codec::encode_common_module_row(
            &object,
            profile,
            &ibcmd_ir::ir::MapResolver::default(),
        )
        .unwrap();
        descriptor_row(object.uuid, &tree)
    }

    pub(super) fn descriptor_row(file_name: String, tree: &Brace) -> ConfigRow {
        let bytes = ibcmd_metadata_model::metadata_model::brace::serialize_row(tree);
        let binary = ibcmd_module_blob::deflate_raw(&bytes).unwrap();
        config_row_from_binary(BinaryConfigRow {
            file_name,
            part_no: 0,
            data_size: binary.len() as i64,
            binary,
        })
    }

    fn owner_header(id: &str, name: &str) -> String {
        format!(
            r#"{{3,{{1,0,{id}}},"{name}",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
        )
    }

    fn owner_fields(id: &str, tag: &str, arity: usize, header: usize) -> Vec<String> {
        let mut fields = vec![tag.to_owned()];
        fields.extend((1..header).map(|i| format!("22222222-2222-4222-8222-{i:012}")));
        let head = owner_header(id, "Sample");
        fields.push(if header == 9 {
            format!("{{0,{head}}}")
        } else {
            head
        });
        fields.resize(arity, "0".into());
        fields
    }

    #[test]
    fn historical_attribute_wrappers_reach_the_ir_and_name_index_as_stored() -> Result<()> {
        use ibcmd_format_schema::{
            ObjectKind::{AddressingAttribute, TabularSectionAttribute},
            ProfileId, basic_db_object, task,
        };
        use ibcmd_ir::{
            db_object_codec::decode_attribute_item, ir::MapResolver, typed_value::OwnerContext,
        };

        let owner = OwnerContext {
            kind: "Task",
            full_name: "Task.Sample",
        };
        let owner_id = "11111111-1111-4111-8111-111111111111";
        let id = "22222222-2222-4222-8222-222222222222";
        let nil = "00000000-0000-0000-0000-000000000000";
        let head = owner_header(id, "Item");
        let body = format!(
            r#"{{2,{head},{{"Pattern",{{"B"}}}}}},0,{{0}},{{0}},0,"",0,{{"U"}},{{"U"}},0,{nil},2,0,{{5006,0}},{{3,0,0}},{{0,0}},0,{{0}},{{"U"}},0"#
        );
        let resolver = MapResolver::default();
        // Exercise the retired layout guard through the actual IR decoder.
        for malformed in [
            format!("{body},0"),
            body.replacen("{2,", "{3,", 1),
            body.replacen(r#",{"Pattern",{"B"}}"#, "", 1),
        ] {
            let item = format!("{{{{6,{{25,{malformed}}},0,1}},0}}");
            let stored = parse_row(item.as_bytes())?;
            assert!(
                decode_attribute_item(
                    &stored,
                    TabularSectionAttribute,
                    ProfileId::V8_3_27,
                    owner,
                    &resolver,
                )
                .is_err()
            );
        }
        for raw_body in [format!("{{25,{body}}}"), format!("{{27,{body},0,0}}")] {
            for (kind, tag, tail, history) in [
                (TabularSectionAttribute, "6", "0,1", Some("Use")),
                (TabularSectionAttribute, "7", "0,1,0", Some("DontUse")),
                (TabularSectionAttribute, "7", "0,1", None),
                (
                    AddressingAttribute,
                    "3",
                    "0,00000000-0000-0000-0000-000000000000,1",
                    Some("Use"),
                ),
                (
                    AddressingAttribute,
                    "3",
                    "0,00000000-0000-0000-0000-000000000000",
                    None,
                ),
            ] {
                let class = if kind == AddressingAttribute {
                    task::ADDRESSING_ATTRIBUTES_COLLECTION_CLASS
                } else {
                    basic_db_object::TS_ATTRIBUTES_COLLECTION_CLASS
                };
                let item = format!("{{{{{tag},{raw_body},{tail}}},0}}");
                let collection = format!("{{{class},1,{item}}}");
                let audited = metadata_text_row_from_text(owner_id, collection.clone()).unwrap();
                assert_eq!(audited.text, collection);
                assert!(upgrade_inflated_row(collection.as_bytes(), owner_id).is_none());
                let decode =
                    |row| decode_attribute_item(row, kind, ProfileId::V8_3_27, owner, &resolver);
                let stored = parse_row(item.as_bytes())?;
                let Some(expected) = history else {
                    assert!(decode(&stored).is_err());
                    continue;
                };
                let raw = decode(&stored)?;
                let adapted = parse_row(audited.text.as_bytes())?;
                let indexed_item = adapted.at(&[2]).unwrap();
                assert_eq!(raw, decode(indexed_item)?);
                assert_eq!(
                    raw.get(basic_db_object::F_DATA_HISTORY)
                        .and_then(|v| v.as_str()),
                    Some(expected)
                );
                if kind == AddressingAttribute {
                    let child = parse_metadata_header_from_text(&audited.text, id).unwrap();
                    let offset = audited.text.find(&format!("{{1,0,{id}}}")).unwrap();
                    let name = standalone_child_reference(
                        owner.kind,
                        "Sample",
                        &audited.text,
                        offset,
                        &child,
                        &BTreeMap::new(),
                        &BTreeMap::new(),
                    );
                    assert_eq!(
                        name.as_deref(),
                        Some("Task.Sample.AddressingAttribute.Item")
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn historical_owner_references_reach_the_dcs_index() {
        let id = "11111111-1111-4111-8111-111111111111";
        for (tag, arity, header, kind) in [
            ("53", 58, 9, "Catalog"),
            ("38", 51, 9, "Document"),
            ("37", 50, 9, "Document"),
            ("35", 49, 12, "ExchangePlan"),
        ] {
            let fields = owner_fields(id, tag, arity, header);
            let text = format!("{{1,{{{}}},0}}", fields.join(","));
            let row = metadata_text_row_from_text(id, text).unwrap();
            let indexes = build_metadata_type_indexes_from_texts(&[row]);
            let expected = format!("cfg:{kind}Ref.Sample");
            assert_eq!(indexes.references.get(&fields[3]), Some(&expected), "{tag}");
            assert!(matches!(
                indexes.dcs.get(&fields[3]),
                Some(DcsTypeResolution::Type { qname }) if qname == &expected
            ));
            assert!(!indexes.references.contains_key(&fields[4]));
        }
    }

    #[test]
    fn historical_owner_plan_names_root_and_owned_declarations() -> Result<()> {
        use ibcmd_format_schema::{
            basic_db_object::TEMPLATES_COLLECTION_CLASS, exchange_plan::FORMS_COLLECTION_CLASS,
        };
        let id = "11111111-1111-4111-8111-111111111111";
        let form = "33333333-3333-4333-8333-333333333333";
        let template = "44444444-4444-4444-8444-444444444444";
        let row = |uuid: &str, text: String| -> Result<ConfigRow> {
            Ok(descriptor_row(
                uuid.to_owned(),
                &parse_row(text.as_bytes())?,
            ))
        };
        for (tag, arity) in [("32", 45), ("33", 46), ("34", 47), ("35", 49), ("31", 45)] {
            let fields = owner_fields(id, tag, arity, 12);
            let owner = format!(
                "{{1,{{{}}},2,{{{TEMPLATES_COLLECTION_CLASS},1,{template}}},{{{FORMS_COLLECTION_CLASS},1,{form}}}}}",
                fields.join(",")
            );
            let rows = [
                row(id, owner)?,
                row(
                    form,
                    format!(
                        "{{1,{{0,{{13,{},0,1,{{0}}}}}},0}}",
                        owner_header(form, "Edit")
                    ),
                )?,
                row(
                    template,
                    format!("{{1,{{2,6,{}}},0}}", owner_header(template, "Note")),
                )?,
            ];
            let (audit, inputs) = audit_for_model(&rows, true);
            let plan = ModelPlan::from_inputs(
                &rows,
                &audit.rows,
                InfobaseConfigSourceVersion::V2_20,
                true,
                inputs,
            );
            let model = ModelExport::build(plan, &rows, &audit.rows, &[], None, None, None)?;
            assert_eq!(model.names().name(id), Some("ExchangePlan.Sample"), "{tag}");
            if tag == "31" {
                let stored = rows[0].binary_bytes()?;
                assert!(matches!(
                    model.export_row(&audit.rows[0], &stored),
                    Some(Err(error)) if error.to_string().contains("unsupported owner revision")
                ));
            }
            for (index, kind, name, child) in [
                (1, "Form", "Edit", "Forms/Edit.xml"),
                (2, "Template", "Note", "Templates/Note.xml"),
            ] {
                let uuid = &rows[index].file_name;
                let qualified = format!("ExchangePlan.Sample.{kind}.{name}");
                assert_eq!(model.names().name(uuid), Some(qualified.as_str()), "{tag}");
                let stored = rows[index].binary_bytes()?;
                let output = model
                    .export_row(&audit.rows[index], &stored)
                    .expect("child declaration")?;
                assert_eq!(
                    output.relative_path,
                    PathBuf::from("ExchangePlans/Sample").join(child),
                    "{tag}"
                );
                let xml = std::str::from_utf8(&output.xml)?;
                assert!(
                    xml.contains(&format!(r#"<{kind} uuid="{uuid}""#)),
                    "{tag}: {xml}"
                );
                assert!(
                    xml.contains(&format!("<Name>{name}</Name>")),
                    "{tag}: {xml}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn historical_owner_rejects_unrecognized_shapes() -> Result<()> {
        let id = "11111111-1111-4111-8111-111111111111";
        for (tag, arity, header, kind) in [
            ("53", 57, 9, "Catalog"),
            ("38", 51, 10, "Document"),
            ("31", 46, 12, "ExchangePlan"),
            ("32", 45, 11, "ExchangePlan"),
            ("33", 45, 12, "ExchangePlan"),
            ("34", 46, 12, "ExchangePlan"),
        ] {
            let fields = owner_fields(id, tag, arity, header);
            let text = format!("{{1,{{{}}},0}}", fields.join(","));
            assert!(
                object_names(kind, &parse_row(text.as_bytes())?).is_err(),
                "{tag}"
            );
            let row = metadata_text_row_from_text(id, text).unwrap();
            let indexes = build_metadata_type_indexes_from_texts(&[row]);
            assert!(!indexes.dcs.contains_key(&fields[3]), "{tag}");
        }
        Ok(())
    }

    #[test]
    fn prepared_recalculation_qualifies_dimensions_and_types_with_its_register() -> Result<()> {
        use ibcmd_format_schema::{
            ObjectKind as Kind, ProfileId, ResolvedSchema, ValueKind, md_object::F_NAME,
        };
        use ibcmd_ir::db_object_codec::{db_wire_spec, encode_db_object_row};
        use ibcmd_ir::ir::{DbWriteCompat, IrObject, IrValue, MapResolver, OwnedChildRefIr};

        let profile = ProfileId::V8_3_27;
        let id = |n: usize| format!("10000000-0000-4000-8000-{n:012}");
        let object = |kind, n| -> Result<IrObject> {
            let schema = ResolvedSchema::resolve_cached(kind, profile);
            let mut obj = IrObject::new(kind, id(n));
            obj.set(F_NAME, IrValue::Str(format!("Example{n}")));
            for (index, produced) in schema.produced_types.iter().enumerate() {
                let key = 100 * n + 2 * index;
                obj.set_generated_type(produced.category, id(key), id(key + 1));
            }
            for field in schema.xml_fields_iter() {
                if let Some(default) = field.xml.default_xml
                    && matches!(
                        field.value_kind,
                        ValueKind::Bool | ValueKind::Int | ValueKind::UInt | ValueKind::Enum(_)
                    )
                {
                    obj.set(
                        field.id,
                        IrValue::parse_text(field.value_kind, Some(default))?,
                    );
                }
            }
            Ok(obj)
        };
        let mut register = object(Kind::CalculationRegister, 3)?;
        let mut recalc = object(Kind::Recalculation, 4)?;
        recalc
            .children
            .push(object(Kind::RecalculationDimension, 5)?);
        let mut resolver = MapResolver::default();
        resolver.insert(
            "CalculationRegister.Example3.Recalculation.Example4",
            &recalc.uuid,
        );
        register.owned_refs.push(OwnedChildRefIr {
            kind: recalc.kind,
            xml_tag: recalc.kind.xml_name().to_owned(),
            short_name: recalc.name().to_owned(),
            uuid: recalc.uuid.clone(),
        });
        let encode = |obj: &IrObject| -> Result<ConfigRow> {
            let tree = encode_db_object_row(
                obj,
                db_wire_spec(obj.kind).unwrap(),
                profile,
                DbWriteCompat::Modern8_3_27,
                &resolver,
            )?;
            Ok(descriptor_row(obj.uuid.clone(), &tree))
        };
        let rows = [encode(&recalc)?, encode(&register)?];
        let (audit, inputs) = audit_for_model(&rows, true);
        let texts = audit.rows;
        let plan = ModelPlan::from_inputs(
            &rows,
            &texts,
            InfobaseConfigSourceVersion::V2_20,
            true,
            inputs,
        );
        let model = ModelExport::build(plan, &rows, &texts, &[], None, None, None)?;
        assert_eq!(
            model.names().name(&recalc.uuid),
            Some("CalculationRegister.Example3.Recalculation.Example4")
        );
        assert_eq!(
            model.names().name(&id(5)),
            Some("CalculationRegister.Example3.Recalculation.Example4.Dimension.Example5")
        );
        for ty in &recalc.generated_types {
            let expected = format!("Recalculation{}.Example3.Example4", ty.category);
            assert_eq!(
                model.names().type_name(&ty.type_id),
                Some(expected.as_str())
            );
        }
        assert!(matches!(
            model.prepared_rows[&recalc.uuid].descriptor,
            PreparedDescriptor::Xml(_)
        ));
        Ok(())
    }

    #[test]
    fn partial_eds_paths_use_descriptor_inputs_before_the_reference_index() {
        let root = "35f0f3eb-6bc6-455e-8200-2a8c1664122b";
        let cube = "959bb0a7-39af-49f7-97cd-b9702bcf6cf0";
        let rows = [
            descriptor_row(
                root.into(),
                &parse_row(include_bytes!(
                    "../../../../tests/fixtures/eds-matrix/root.txt"
                ))
                .unwrap(),
            ),
            descriptor_row(
                cube.into(),
                &parse_row(include_bytes!(
                    "../../../../tests/fixtures/eds-matrix/cube.txt"
                ))
                .unwrap(),
            ),
        ];
        let (audit, mut inputs) = audit_for_model(&rows, true);
        let export = eds_export::build(&audit.rows, "2.20", &inputs);
        assert!(export.is_none());
        // Start with cold cells so a direct parse bypassing the inputs is observable.
        for input in inputs.values_mut() {
            input.tree.take();
        }
        let sources = eds_export::SourceRows::new(&audit.rows, export.as_ref());
        sources.prepare_owner_index(&inputs);
        assert!(sources.owner_dirs().contains_key(cube));
        for id in [root, cube] {
            assert!(matches!(inputs[id].tree.get(), Some(Ok(_))), "{id}");
        }
        // Diagnostics for a selected root share the trees, never the wider owner map.
        let selected = eds_export::SourceRows::new(&audit.rows[..1], None);
        selected.prepare_owner_index(&inputs);
        assert!(selected.owner_dirs().contains_key(root));
        assert!(!selected.owner_dirs().contains_key(cube));
    }

    #[test]
    fn eds_root_audit_reuses_the_stored_tree_and_requires_its_own_uuid() {
        use ibcmd_schema::external_data_source as eds;

        let id = "35f0f3eb-6bc6-455e-8200-2a8c1664122b";
        let other = "11111111-1111-4111-8111-111111111111";
        let tree = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/root.txt"
        ))
        .unwrap();
        let rows = [
            descriptor_row(id.to_owned(), &tree),
            descriptor_row(other.to_owned(), &tree),
        ];
        let (audit, inputs) = audit_for_model(&rows, true);
        assert_eq!(audit.rows[0].kind.as_deref(), Some(eds::KIND));
        assert_eq!(audit.rows[1].kind, None);
        assert_eq!(audit.misses[other], MetadataExtractionMissReason::Header);

        let input = &inputs[id];
        let Some(Ok(audited)) = input.tree.get() else {
            panic!("EDS root classification discarded the stored tree");
        };
        let indexed = model_tree(Some(input), input.raw.as_bytes(), false).unwrap();
        assert!(std::sync::Arc::ptr_eq(audited, &indexed));
    }

    #[test]
    fn eds_audit_shares_the_stored_tree_and_preserves_family_rejections() {
        use ibcmd_schema::external_data_source_children as eds;

        let id = "11111111-1111-4111-8111-111111111111";
        let mut service = owner_fields(id, "0", 5, 1);
        service[2] = "22222222-2222-4222-8222-222222222222".into();
        service[3] = "33333333-3333-4333-8333-333333333333".into();
        service[4] = r#""""#.into();
        // A cube-shaped row without the header wrapper must not fall through
        // to IntegrationService, which shares the code and header position.
        let malformed = owner_fields(id, "0", eds::CUBE_BODY_ARITY, 1);
        let mut cube = malformed.clone();
        cube[1] = format!("{{0,{}}}", cube[1]);
        let mut table = owner_fields(id, "11", eds::TABLE_BODY_ARITY, 1);
        table[1] = format!("{{0,{}}}", table[1]);

        for (fields, expected) in [
            (service, Some("IntegrationService")),
            (cube, Some(eds::CUBE_KIND)),
            (table, Some(eds::TABLE_KIND)),
            (malformed, None),
        ] {
            let text = format!("{{1,{{{}}},0}}", fields.join(","));
            let tree = parse_row(text.as_bytes()).unwrap();
            let rows = [descriptor_row(id.to_owned(), &tree)];
            let (audit, inputs) = audit_for_model(&rows, true);
            assert_eq!(audit.rows[0].kind.as_deref(), expected);
            if expected.is_none() {
                assert_eq!(audit.misses[id], MetadataExtractionMissReason::Family);
            }
            let input = &inputs[id];
            let Some(Ok(audited)) = input.tree.get() else {
                panic!("EDS classification discarded the stored tree for {expected:?}");
            };
            let indexed = model_tree(Some(input), input.raw.as_bytes(), false).unwrap();
            assert!(std::sync::Arc::ptr_eq(audited, &indexed));
        }
    }

    #[test]
    fn index_reuses_the_selection_only_for_identical_stored_rows() {
        let xml = include_str!("../../../ibcmd-ir/tests/golden/common_module_2_20.xml");
        let profile = ibcmd_format_schema::ProfileId::V8_3_27;
        let selected = [common_module_row(xml.as_bytes(), profile)];
        let audited = build_metadata_text_rows(&selected);
        assert!(matches!(
            metadata_for_index(
                &selected.clone(),
                &selected,
                &audited,
                &mut DescriptorInputs::new()
            ),
            Cow::Borrowed(_)
        ));

        let renamed = xml.replace("Модуль", "ДругоеИмя");
        let fetched = [common_module_row(renamed.as_bytes(), profile)];
        assert_eq!(selected[0].file_name, fetched[0].file_name);
        let refreshed =
            metadata_for_index(&fetched, &selected, &audited, &mut DescriptorInputs::new());
        assert_eq!(refreshed[0].header.as_ref().unwrap().name, "ДругоеИмя");
    }

    #[test]
    fn common_module_is_ready_before_reference_resolution() {
        use InfobaseConfigSourceVersion::{V2_20, V2_21};
        use ibcmd_format_schema::ProfileId;

        for (version, profile, golden) in [
            (
                V2_20,
                ProfileId::V8_3_27,
                include_bytes!("../../../ibcmd-ir/tests/golden/common_module_2_20.xml").as_slice(),
            ),
            (
                V2_21,
                ProfileId::V8_5_1,
                include_bytes!("../../../ibcmd-ir/tests/golden/common_module_2_21.xml").as_slice(),
            ),
        ] {
            let rows = [common_module_row(golden, profile)];
            let (audit, inputs) = audit_for_model(&rows, true);
            let texts = audit.rows;
            let plan = ModelPlan::from_inputs(&rows, &texts, version, true, inputs);
            let id = &rows[0].file_name;
            let commands = build_metadata_command_reference_index_from_texts(&texts);
            let command = &commands[id];
            assert_eq!(command.kind, "CommonModule");
            assert_eq!(command.name, "Модуль");
            assert!(command.use_standard_commands);
            assert!(eds_export::build(&texts, version.as_str(), &plan.inputs).is_none());
            assert!(eds_export::owner_names(&texts, &DescriptorInputs::default()).is_empty());
            let stored = rows[0].binary_bytes().unwrap();
            assert!(plan.inputs[id].matches(&stored));
            assert!(matches!(
                raw_for_model(plan.inputs.get(id), &stored).unwrap(),
                Cow::Borrowed(_)
            ));
            let model = ModelExport::build(plan, &rows, &texts, &[], None, None, None).unwrap();
            assert_eq!(model.names().name(id), Some("CommonModule.Модуль"));
            let decodes = || {
                model
                    .plan
                    .descriptor_decodes
                    .load(std::sync::atomic::Ordering::Relaxed)
            };
            assert_eq!(decodes(), 1);
            model.validate_descriptor_values(id, &stored).unwrap();
            let exported = model.export_row(&texts[0], &stored).unwrap().unwrap();
            assert_eq!(
                exported.relative_path,
                PathBuf::from("CommonModules/Модуль.xml")
            );
            assert_eq!(exported.xml, golden);
            assert_eq!(decodes(), 1);

            let changed = std::str::from_utf8(golden)
                .unwrap()
                .replace("Комментарий", "Правка");
            let updated = common_module_row(changed.as_bytes(), profile);
            let bytes = updated.binary_bytes().unwrap();
            let (_, inputs) = audit_for_model(&rows, true);
            let raw = raw_for_model(inputs.get(id), &bytes).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert_eq!(raw.as_ref(), raw_row_bytes(&bytes).unwrap());
            let fresh = model.export_row(&texts[0], &bytes).unwrap().unwrap();
            assert_ne!(fresh.xml, exported.xml);
            assert_eq!(fresh.xml, changed.as_bytes());
            assert_eq!(decodes(), 2);
        }
    }

    #[test]
    fn constant_choice_parameter_round_trips_foreign_enum_pair() -> Result<()> {
        use crate::test_scratch::TestScratch;
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native");
        let version = InfobaseConfigSourceVersion::V2_21;
        let mut context = DescriptorContext::standalone(version.as_str());
        context.index = ConfigIndex::build(&root)?;
        let index = &context.index;
        let violet = "Enum.CovPaletteEnum.EnumValue.Violet";
        let value = index.uuid_of(violet).unwrap();
        let other = index
            .generated_types
            .keys()
            .filter(|name| name.starts_with("EnumRef.") && *name != "EnumRef.CovPaletteEnum")
            .min()
            .expect("second enum in combined");
        let second = other.strip_prefix("EnumRef.").unwrap();
        let constant = "Constants/CovExtendedEdit_true.xml";
        let template = std::fs::read_to_string(root.join(constant))?;
        let correct = index.generated_type_id("EnumRef.CovPaletteEnum").unwrap();
        let foreign = index.generated_type_id(other).unwrap();
        let pair = format!("{correct}.{value}");
        let xml = template.replace("<ChoiceParameters/>", &format!(
            r#"<ChoiceParameters><app:item name="Filter.Status"><app:value xsi:type="xr:DesignTimeRef">{pair}</app:value></app:item></ChoiceParameters>"#
        ));
        assert!(xml.contains(&pair));
        let foreign_pair = format!("{foreign}.{value}");
        for (valid, missing_type) in [(true, false), (false, false), (false, true)] {
            let source = if valid {
                xml.clone()
            } else {
                xml.replace(&pair, &foreign_pair)
            };
            let mut rows = Vec::new();
            let mut members = Vec::new();
            for (kind, name, source) in [
                ("Constant", "CovExtendedEdit_true", source),
                (
                    "Enum",
                    "CovPaletteEnum",
                    std::fs::read_to_string(root.join("Enums/CovPaletteEnum.xml"))?,
                ),
                (
                    "Enum",
                    second,
                    std::fs::read_to_string(root.join(format!("Enums/{second}.xml")))?,
                ),
            ] {
                if missing_type && kind == "Enum" && name == second {
                    continue;
                }
                let path = root.join(format!("{kind}s/{name}.xml"));
                let bytes = compile_descriptor(kind, &path, source.as_bytes(), &context)?;
                let id = index.uuid_of(&format!("{kind}.{name}")).unwrap();
                members.push((kind, name, id));
                rows.push(descriptor_row(id.into(), &parse_row(&bytes)?));
            }
            rows.push(absent_references::configuration(version, &members)?);
            let out = TestScratch::new("ir-1481-publication");
            let report = absent_references::dump_full_rows(&out, rows, version)?;
            assert_eq!(report.metadata_xml_rows, members.len() + 1);
            let written = std::fs::read_to_string(out.join(constant))?;
            let expected = if valid { violet } else { foreign_pair.as_str() };
            assert!(
                written.contains(&format!(">{expected}</app:value>")),
                "{written}"
            );
        }
        Ok(())
    }

    #[test]
    fn deferred_attribute_resolves_nested_choice_value_like_indexed_export() {
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native");
        let version = InfobaseConfigSourceVersion::V2_21.as_str();
        let mut context = DescriptorContext::standalone(version);
        context.index = ConfigIndex::build(&root).unwrap();
        let path = root.join("Constants/CovExtendedEdit_true.xml");
        let xml = std::fs::read_to_string(&path).unwrap().replace(
            "<ChoiceParameters/>",
            concat!(
                r#"<ChoiceParameters><app:item name="Filter.Status">"#,
                r#"<app:value xsi:type="xr:DesignTimeRef">Enum.CovPaletteEnum.EnumValue.Violet"#,
                "</app:value></app:item></ChoiceParameters>",
            ),
        );
        let bytes = compile_descriptor("Constant", &path, xml.as_bytes(), &context).unwrap();
        let tree = parse_row(&bytes).unwrap();
        let export = ExportContext {
            names: NameIndex::from_config_index(&context.index),
            version: version.to_owned(),
            compat: Compat(8, 3, 27),
        };
        let expected = try_export_descriptor_xml("Constant", &tree, &export)
            .unwrap()
            .unwrap();
        assert!(expected.contains("Enum.CovPaletteEnum.EnumValue.Violet"));
        let (_, prepared) = DeferredDescriptor::prepare("Constant", &tree, version).unwrap();
        assert_eq!(prepared.render(&export.names).unwrap(), expected);
    }

    #[test]
    fn incremental_publication_preserves_the_subsystem_child_count_error() -> Result<()> {
        use ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID;

        let id = "40000000-0000-4000-8000-000000000001";
        let header = format!(r#"{{0,{{0,0,{id}}},"Root",{{0}},""}}"#);
        let picture = r#"{4,0,{0},"",-1,-1,1,0,""}"#;
        // The complete revision 22 descriptor declares two children but stores neither.
        let text = format!(
            "{{1,{{22,{header},1,{{0,0}},0,{picture},{{0}},{{0,0}},1}},1,{{{SUBSYSTEM_CHILD_COLLECTION_ID},2}}}}"
        );
        let rows = [descriptor_row(id.into(), &parse_row(text.as_bytes())?)];
        let audit = build_metadata_text_rows_audited(&rows);
        assert!(audit.misses.is_empty());
        let plan = ModelPlan::from_inputs(
            &rows,
            &audit.rows,
            InfobaseConfigSourceVersion::V2_21,
            true,
            Default::default(),
        );
        assert_eq!(plan.kind_of(id), Some("Subsystem"));
        let model = ModelExport::build(plan, &rows, &audit.rows, &[], None, None, None)?;
        model.validate_reference_publication(&BTreeSet::new())?;
        let error = model
            .validate_references_with(&BTreeSet::from([id.to_owned()]), |_| {
                panic!("an invalid child count cannot be repaired by a larger inventory")
            })
            .unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains(id)
                && message.contains("Subsystem child collection declares 2 items, holds 0"),
            "{message}"
        );
        Ok(())
    }

    #[test]
    fn incremental_publication_rejects_a_sibling_claimed_as_a_nested_child() -> Result<()> {
        use ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID;

        let root = "40000000-0000-4000-8000-000000000001";
        let branch = "40000000-0000-4000-8000-000000000002";
        let leaf = "40000000-0000-4000-8000-000000000003";
        let subsystem = |id: &str, name: &str, children: &[&str]| -> Result<ConfigRow> {
            let header = format!(r#"{{0,{{0,0,{id}}},"{name}",{{0}},""}}"#);
            let picture = r#"{4,0,{0},"",-1,-1,1,0,""}"#;
            let mut nested = format!("{SUBSYSTEM_CHILD_COLLECTION_ID},{}", children.len());
            for child in children {
                nested.push(',');
                nested.push_str(child);
            }
            let text = format!(
                "{{1,{{22,{header},1,{{0,0}},0,{picture},{{0}},{{0,0}},1}},1,{{{nested}}}}}"
            );
            Ok(descriptor_row(id.into(), &parse_row(text.as_bytes())?))
        };
        // The root already owns both children. The branch still lists the leaf
        // in its own stored row, even though the plan assigned the leaf once.
        let rows = [
            subsystem(root, "Root", &[branch, leaf])?,
            subsystem(branch, "Branch", &[leaf])?,
            subsystem(leaf, "Leaf", &[])?,
        ];
        let audit = build_metadata_text_rows_audited(&rows);
        assert!(audit.misses.is_empty());
        // Incremental selection happens after indexing. No retained inputs
        // are available to the parallel child preparation pass.
        let plan = ModelPlan::from_inputs(
            &rows,
            &audit.rows,
            InfobaseConfigSourceVersion::V2_21,
            true,
            Default::default(),
        );
        assert_eq!(plan.owned_kinds.get(branch), Some(&"Subsystem"));
        let model = ModelExport::build(plan, &rows, &audit.rows, &[], None, None, None)?;
        assert_eq!(
            model
                .plan
                .descriptor_decodes
                .load(std::sync::atomic::Ordering::Relaxed),
            rows.len(),
            "one decode for the root and one for each owned subsystem"
        );
        assert_eq!(
            model.names().name(leaf),
            Some("Subsystem.Root.Subsystem.Leaf")
        );
        let mut selected = BTreeSet::from([root.to_owned(), leaf.to_owned()]);
        model.validate_reference_publication(&selected)?;
        selected.insert(branch.to_owned());
        let error = model.validate_reference_publication(&selected).unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains(branch) && message.contains("not owned by"),
            "{message}"
        );
        Ok(())
    }

    #[test]
    fn functional_option_publication_rejects_missing_content_uuid() -> Result<()> {
        use crate::test_scratch::TestScratch;
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native");
        let version = InfobaseConfigSourceVersion::V2_21;
        let mut context = DescriptorContext::standalone(version.as_str());
        context.index = ConfigIndex::build(&root)?;
        let flag = context.index.uuid_of("Constant.CovFlag").unwrap();
        let option = context
            .index
            .uuid_of("FunctionalOption.CovTemplate_FO")
            .unwrap();
        let relative = "FunctionalOptions/CovTemplate_FO.xml";
        let path = root.join(relative);
        let template = std::fs::read_to_string(&path)?;
        assert!(template.contains("<Location>Constant.CovFlag</Location>"));
        let flag_path = root.join("Constants/CovFlag.xml");
        let constant = compile_descriptor(
            "Constant",
            &flag_path,
            &std::fs::read(&flag_path)?,
            &context,
        )?;
        let missing = "8247f624-3ad0-4eaa-a95b-dcb09fc3e7f2";
        assert!(
            NameIndex::from_config_index(&context.index)
                .name(missing)
                .is_none()
        );

        // The Boolean location is present in both batches. Only the content target changes.
        for target in [flag, missing] {
            let item = format!("<xr:Object>{target}</xr:Object>");
            let xml = template.replace("<Content/>", &format!("<Content>{item}</Content>"));
            assert!(xml.contains(&item));
            let bytes = compile_descriptor("FunctionalOption", &path, xml.as_bytes(), &context)?;
            let rows = vec![
                descriptor_row(option.into(), &parse_row(&bytes)?),
                descriptor_row(flag.into(), &parse_row(&constant)?),
            ];
            let out = TestScratch::new("ir-1480-publication");
            let result = dump_table_rows_with_options(
                &out, "Config", rows, false, false, false, true, version,
            );
            let output = out.join(relative);
            if target == flag {
                assert_eq!(result?.metadata_xml_rows, 2);
                let written = std::fs::read_to_string(output)?;
                assert!(written.contains("<xr:Object>Constant.CovFlag</xr:Object>"));
            } else {
                let error = result.err().expect("missing content must stop publication");
                assert!(format!("{error:#}").contains(missing), "{error:#}");
                assert!(!output.exists());
                assert!(!out.join("Constants/CovFlag.xml").exists());
            }
        }
        Ok(())
    }

    pub(super) fn palette_tree(owner: &str, target: &str) -> Brace {
        let header = format!(
            r#"{{3,{{1,0,{owner}}},"Example",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
        );
        let wire = format!("{{1,{{0,{header},{{4,3,{{0,{target}}},3}}}},0}}");
        parse_row(wire.as_bytes()).unwrap()
    }

    #[test]
    fn selected_palette_refuses_a_missing_style_before_publication() {
        let owner = "11111111-2222-4333-8444-555555555555";
        let target = "11111111-2222-4333-8444-666666666666";
        let tree = palette_tree(owner, target);
        let rows = [descriptor_row(owner.to_owned(), &tree)];
        let selected = BTreeSet::from([owner.to_owned()]);
        for retain in [true, false] {
            let (audit, mut inputs) = audit_for_model(&rows, true);
            if !retain {
                inputs.clear();
            }
            let mut plan = ModelPlan::from_inputs(
                &rows,
                &audit.rows,
                InfobaseConfigSourceVersion::V2_21,
                true,
                inputs,
            );
            plan.kinds.insert(owner.to_owned(), "PaletteColor");
            let model =
                ModelExport::build(plan, &rows, &audit.rows, &[], None, None, None).unwrap();
            model
                .validate_reference_publication(&BTreeSet::new())
                .unwrap();
            let err = model.validate_reference_publication(&selected).unwrap_err();
            let failures = &err.downcast_ref::<InvalidReferences>().unwrap().0;
            assert_eq!(failures.len(), 1);
            assert_eq!((failures[0].row, failures[0].owner.as_str()), (0, owner));
            let message = format!("{err:#}");
            assert!(
                message.contains("MissingTarget") && message.contains(target),
                "{message}"
            );
            assert!(
                model
                    .validate_descriptor_values(owner, &rows[0].binary_bytes().unwrap())
                    .is_err()
            );
            assert!(
                model
                    .render_parsed_row("PaletteColor", owner, &tree, false)
                    .is_err()
            );
        }
    }

    #[test]
    fn referenced_descriptors_use_one_decode_for_qualified_names_and_xml() {
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
        let kinds = [
            "CommonCommand",
            "CommandGroup",
            "Bot",
            "WebService",
            "Subsystem",
            "StyleItem",
            "PaletteColor",
        ];
        for (platform, version) in [
            ("8.3.27.2214", InfobaseConfigSourceVersion::V2_20),
            ("8.5.1.1529", InfobaseConfigSourceVersion::V2_21),
        ] {
            let (set, archive) = measurements::combined_archive(platform);
            let root = set.join("native");
            let mut context = DescriptorContext::standalone(version.as_str());
            context.index = ConfigIndex::build(&root).unwrap();
            let mut objects = context
                .index
                .objects
                .values()
                .filter(|entry| kinds.contains(&entry.kind.as_str()))
                .collect::<Vec<_>>();
            for kind in kinds {
                if kind == "PaletteColor" && version == InfobaseConfigSourceVersion::V2_20 {
                    continue;
                }
                assert!(
                    objects.iter().any(|entry| entry.kind == kind),
                    "{platform}/{kind}"
                );
            }
            // Put nested children before their owners and commands before groups.
            objects.sort_by(|a, b| {
                b.full_name
                    .matches('.')
                    .count()
                    .cmp(&a.full_name.matches('.').count())
                    .then_with(|| b.full_name.cmp(&a.full_name))
            });
            let mut rows = Vec::new();
            for entry in &objects {
                let xml = std::fs::read(&entry.path).unwrap();
                let raw = compile_descriptor(&entry.kind, &entry.path, &xml, &context).unwrap();
                let binary = ibcmd_module_blob::deflate_raw(&raw).unwrap();
                rows.push(config_row_from_binary(BinaryConfigRow {
                    file_name: entry.uuid.clone(),
                    part_no: 0,
                    data_size: binary.len() as i64,
                    binary,
                }));
            }
            let rows = measurements::combined_rows(&archive, rows);
            let (mut plan, texts, items) = measurements::combined_plan(&rows, version);
            assert!(
                objects
                    .iter()
                    .any(|entry| plan.owned_kinds.contains_key(&entry.uuid))
            );
            let ids = plan
                .root
                .iter()
                .chain(plan.kinds.keys())
                .chain(plan.owned_kinds.keys())
                .cloned()
                .collect::<BTreeSet<_>>();
            plan.trace = Some(measurements::Trace::default());
            let model = ModelExport::build(plan, &rows, &texts, &items, None, None, None).unwrap();
            for ((row, text), entry) in rows.iter().zip(&texts[..objects.len()]).zip(&objects) {
                assert_eq!(row.file_name, entry.uuid);
                assert_eq!(text.file_name, entry.uuid);
                let name = &entry.full_name;
                assert_eq!(
                    model.names().name(&row.file_name),
                    Some(name.as_str()),
                    "{platform}/{name}"
                );
                let stored = row.binary_bytes().unwrap();
                let out = model.export_row(text, &stored).unwrap().unwrap();
                assert_eq!(root.join(out.relative_path), entry.path);
                assert_eq!(
                    std::str::from_utf8(&out.xml).unwrap(),
                    std::fs::read_to_string(&entry.path).unwrap(),
                    "{platform}/{name}"
                );
            }
            assert_eq!(
                model
                    .plan
                    .descriptor_decodes
                    .load(std::sync::atomic::Ordering::Relaxed),
                ids.len(),
                "{platform}"
            );
            let trace = model.plan.trace.as_ref().unwrap();
            trace.assert_decodes(platform, &ids);

            // Keep the commands but remove their user-defined groups.
            // A valid system command must not leak as a partial batch.
            let commands: Vec<_> = rows
                .into_iter()
                .zip(&objects)
                .filter_map(|(row, entry)| (entry.kind == "CommonCommand").then_some(row))
                .collect();
            let (audit, inputs) = audit_for_model(&commands, true);
            let mut plan = ModelPlan::from_inputs(&commands, &audit.rows, version, true, inputs);
            let mut stored = BTreeMap::new();
            for command in &commands {
                plan.kinds
                    .insert(command.file_name.clone(), "CommonCommand");
                stored.insert(command.file_name.as_str(), command.binary_bytes().unwrap());
            }
            let ids = plan.kinds.keys().cloned().collect();
            let incomplete =
                ModelExport::build(plan, &commands, &audit.rows, &[], None, None, None).unwrap();
            assert!(
                incomplete
                    .prepared_rows
                    .values()
                    .any(|row| matches!(row.descriptor, PreparedDescriptor::Xml(_)))
            );
            let selected: BTreeSet<_> = commands.iter().map(|row| row.file_name.clone()).collect();
            model.validate_reference_publication(&selected).unwrap();
            let ready_only = incomplete
                .prepared_rows
                .iter()
                .filter(|(_, row)| matches!(row.descriptor, PreparedDescriptor::Xml(_)))
                .map(|(id, _)| id.clone())
                .collect();
            incomplete
                .validate_reference_publication(&ready_only)
                .unwrap();
            let error = incomplete
                .validate_reference_publication(&selected)
                .unwrap_err();
            let diagnostic = &error.downcast_ref::<InvalidReferences>().unwrap().0[0];
            assert_eq!(
                diagnostic.expected,
                ibcmd_format_schema::command_group::KIND
            );
            let id = diagnostic.owner.as_str();
            let refusal = incomplete
                .validate_descriptor_values(id, &stored[id])
                .unwrap_err();
            assert!(refusal.is::<InvalidReferences>());
            let err =
                extension::render_base_descriptors(Some(&incomplete), &audit.rows, &ids, &stored)
                    .unwrap_err();
            assert!(
                format!("{err:#}").contains("expected CommandGroup"),
                "{platform}: {err:#}"
            );
        }
    }

    #[test]
    fn independent_descriptors_publish_names_types_and_xml_in_one_decode() {
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
        for (platform, version) in [
            ("8.3.27.2214", InfobaseConfigSourceVersion::V2_20),
            ("8.5.1.1529", InfobaseConfigSourceVersion::V2_21),
        ] {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(platform)
                .join("combined/native");
            let mut files = Vec::new();
            for folder in [
                "Interfaces",
                "CommonModules",
                "CommonForms",
                "HTTPServices",
                "IntegrationServices",
                "WebSocketClients",
                "WSReferences",
                "XDTOPackages",
                "CommonPictures",
                "CommonTemplates",
                "Styles",
                "Roles",
                "Languages",
            ] {
                let before = files.len();
                for entry in std::fs::read_dir(root.join(folder)).unwrap() {
                    let path = entry.unwrap().path();
                    if path.extension().is_some_and(|ext| ext == "xml") {
                        let xml = std::sync::Arc::new(std::fs::read(&path).unwrap());
                        files.push((path, xml));
                    }
                }
                assert!(files.len() > before, "{platform}/{folder}");
            }
            files.sort_by(|a, b| a.0.cmp(&b.0));
            let mut context = DescriptorContext::standalone(version.as_str());
            context.index = ConfigIndex::build_from_files(&root, &files).unwrap();
            let mut rows = Vec::new();
            let mut names = Vec::new();
            for (path, xml) in &files {
                let folder = path
                    .parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap();
                let kind = ibcmd_metadata_model::metadata_model::index::kind_of_collection(folder)
                    .unwrap();
                let full_name = format!("{kind}.{}", path.file_stem().unwrap().to_str().unwrap());
                let entry = &context.index.objects[&full_name];
                let raw = compile_descriptor(kind, path, xml, &context).unwrap();
                let binary = ibcmd_module_blob::deflate_raw(&raw).unwrap();
                rows.push(config_row_from_binary(BinaryConfigRow {
                    file_name: entry.uuid.clone(),
                    part_no: 0,
                    data_size: binary.len() as i64,
                    binary,
                }));
                names.push(full_name);
            }
            let (audit, inputs) = audit_for_model(&rows, true);
            let texts = audit.rows;
            let mut plan = ModelPlan::from_inputs(&rows, &texts, version, true, inputs);
            // Real exports know the kinds from the configuration's lists.
            for (row, name) in rows.iter().zip(&names) {
                let kind = ibcmd_metadata_model::metadata_model::index::kind_of_collection(
                    root_family_folder(root_kind(name)).unwrap(),
                )
                .unwrap();
                plan.kinds.insert(row.file_name.clone(), kind);
            }
            let model = ModelExport::build(plan, &rows, &texts, &[], None, None, None).unwrap();
            assert_eq!(texts.len(), rows.len());
            assert!(!context.index.generated_types.is_empty());
            for ty in context.index.generated_types.values() {
                assert_eq!(
                    model.names().type_name(&ty.type_id),
                    Some(ty.name.as_str()),
                    "{platform}"
                );
            }
            for (name, id) in &context.index.children {
                assert_eq!(model.names().name(id), Some(name.as_str()), "{platform}");
            }
            for (((row, text), (path, xml)), name) in
                rows.iter().zip(&texts).zip(&files).zip(&names)
            {
                let id = &row.file_name;
                assert_eq!(
                    model.names().name(id),
                    Some(name.as_str()),
                    "{platform}/{name}"
                );
                assert!(
                    matches!(
                        model.prepared_rows[id].descriptor,
                        PreparedDescriptor::Xml(_)
                    ),
                    "{platform}/{name}"
                );
                let stored = row.binary_bytes().unwrap();
                model.validate_descriptor_values(id, &stored).unwrap();
                let out = model.export_row(text, &stored).unwrap().unwrap();
                assert_eq!(root.join(out.relative_path), *path);
                assert_eq!(
                    std::str::from_utf8(&out.xml).unwrap(),
                    std::str::from_utf8(xml).unwrap(),
                    "{platform}/{name}"
                );
            }
            assert_eq!(
                model
                    .plan
                    .descriptor_decodes
                    .load(std::sync::atomic::Ordering::Relaxed),
                rows.len()
            );
        }
    }

    #[test]
    fn selected_service_references_fail_in_source_order_before_publication() {
        use ibcmd_format_schema::{ObjectKind, ProfileId, md_object::F_NAME, scheduled_job};
        use ibcmd_ir::{IrObject, IrValue, MapResolver, brace_codec::encode_scheduled_job_row};
        use ibcmd_metadata_model::metadata_model::command_references::{
            InvalidReferences, ReferenceCode,
        };
        let first = "ffffffff-0000-4000-8000-000000000001";
        let last = "11111111-0000-4000-8000-000000000002";
        let missing = "aaaaaaaa-0000-4000-8000-000000000003";
        for (profile, version) in [
            (ProfileId::V8_3_27, InfobaseConfigSourceVersion::V2_20),
            (ProfileId::V8_5_1, InfobaseConfigSourceVersion::V2_21),
        ] {
            let job = |id: &str, name: &str, target: &str| {
                let mut object = IrObject::new(ObjectKind::ScheduledJob, id);
                object.set(F_NAME, IrValue::Str(name.into()));
                object.set(
                    scheduled_job::F_METHOD_NAME,
                    IrValue::Handler {
                        module: target.into(),
                        method: "Run".into(),
                    },
                );
                let tree =
                    encode_scheduled_job_row(&object, profile, &MapResolver::default()).unwrap();
                descriptor_row(id.into(), &tree)
            };
            // Source order deliberately opposes the sorted selection.
            let rows = [job(first, "First", missing), job(last, "Last", first)];
            let (audit, inputs) = audit_for_model(&rows, true);
            let mut plan = ModelPlan::from_inputs(&rows, &audit.rows, version, true, inputs);
            for row in &rows {
                plan.kinds
                    .insert(row.file_name.clone(), scheduled_job::KIND);
            }
            let model =
                ModelExport::build(plan, &rows, &audit.rows, &[], None, None, None).unwrap();
            let original = rows[0].binary_bytes().unwrap();
            let missing_error = model
                .validate_descriptor_values(first, &original)
                .unwrap_err();
            assert_eq!(
                missing_error.downcast_ref::<InvalidReferences>().unwrap().0[0].code,
                ReferenceCode::MissingTarget
            );
            let retry = job(first, "First", last);
            let retry_bytes = retry.binary_bytes().unwrap();
            let refusal = model
                .validate_descriptor_values(first, &retry_bytes)
                .unwrap_err();
            assert_eq!(
                refusal.downcast_ref::<InvalidReferences>().unwrap().0[0].code,
                ReferenceCode::WrongKind
            );
            let changed_row = job(last, "Last", missing);
            let changed = changed_row.binary_bytes().unwrap();
            for refusal in [
                model
                    .validate_descriptor_values(last, &changed)
                    .unwrap_err(),
                model
                    .export_row(&audit.rows[1], &changed)
                    .unwrap()
                    .err()
                    .unwrap(),
            ] {
                let failures = &refusal.downcast_ref::<InvalidReferences>().unwrap().0;
                assert_eq!(failures.len(), 1);
                assert_eq!(
                    (
                        failures[0].row,
                        failures[0].owner.as_str(),
                        failures[0].code
                    ),
                    (1, last, ReferenceCode::MissingTarget)
                );
            }
            let selected = BTreeSet::from([first.to_owned(), last.to_owned()]);
            let err = model.validate_reference_publication(&selected).unwrap_err();
            let failures = &err.downcast_ref::<InvalidReferences>().unwrap().0;
            assert_eq!(failures.len(), 2);
            assert_eq!(
                (
                    failures[0].row,
                    failures[0].owner.as_str(),
                    failures[0].code
                ),
                (0, first, ReferenceCode::MissingTarget)
            );
            assert_eq!(
                (
                    failures[1].row,
                    failures[1].owner.as_str(),
                    failures[1].code
                ),
                (1, last, ReferenceCode::WrongKind)
            );
            let one = model
                .validate_reference_publication(&BTreeSet::from([last.to_owned()]))
                .unwrap_err();
            assert_eq!(
                one.downcast_ref::<InvalidReferences>().unwrap().0,
                failures[1..]
            );
            model
                .validate_reference_publication(&BTreeSet::new())
                .unwrap();
            let stored = rows
                .iter()
                .map(|r| (r.file_name.as_str(), r.binary_bytes().unwrap()))
                .collect();
            assert!(
                extension::render_base_descriptors(Some(&model), &audit.rows, &selected, &stored)
                    .is_err()
            );
        }
    }

    #[test]
    fn invalid_service_reference_preserves_previous_export_on_overwrite() {
        use ibcmd_format_schema::{DESIGN_TIME_REFERENCE_CLASS_ID, web_service};
        let missing = "aaaaaaaa-0000-4000-8000-000000000004";
        for (platform, version) in [
            ("8.3.27.2214", InfobaseConfigSourceVersion::V2_20),
            ("8.5.1.1529", InfobaseConfigSourceVersion::V2_21),
        ] {
            let (root, archive) = measurements::combined_archive(platform);
            let index = ConfigIndex::build(&root.join("native")).unwrap();
            let id = index.objects["WebService.CovTemplate"].uuid.as_str();
            let header = owner_header(id, "CovTemplate");
            let collection = web_service::WEB_OPERATIONS_COLLECTION_ID;
            let reference = DESIGN_TIME_REFERENCE_CLASS_ID;
            let wire = format!(
                r##"{{1,{{4,"http://example.invalid/ws",{header},{{0,1,{{"#",{reference},{{1,{missing}}}}}}},"order.1cws",{{1,"{missing}"}},0,20}},1,{{{collection},0}}}}"##
            );
            let packed = ibcmd_module_blob::deflate_raw(wire.as_bytes()).unwrap();
            let dir = crate::test_scratch::TestScratch::new("overwrite-xdto");
            let previous = dir.join("previous.xml");
            fs::write(&previous, b"<previous/>").unwrap();
            let check = |error: anyhow::Error| {
                let message = format!("{error:#}");
                assert!(
                    message.contains("MissingTarget") && message.contains(missing),
                    "{message}"
                );
                assert_eq!(fs::read(&previous).unwrap(), b"<previous/>");
                assert_eq!(count_output_files(&dir).unwrap(), 1);
            };
            check(
                export_packed_entries_to_source(
                    platform,
                    vec![(id.into(), packed.clone())],
                    &dir,
                    true,
                    version,
                    None,
                )
                .err()
                .unwrap(),
            );

            let rows =
                offline_rows::OfflineRows::from_memory(archive.entries().iter().map(|entry| {
                    let name = entry.name().to_string();
                    let bytes = if name == id {
                        packed.clone()
                    } else {
                        entry.payload().to_vec()
                    };
                    (name, std::sync::Arc::new(bytes))
                }));
            let _engine = ibcmd_cancel::engine();
            let _active = offline_rows::activate_rows(rows).unwrap();
            let plan = MssqlExportInventoryPlan::new(
                MssqlConfigurationTableRole::Current,
                false,
                true,
                true,
                false,
                true,
            );
            check(
                dump_table_rows_streamed(
                    &crate::sql::SqlExec::detached("synthetic service"),
                    "",
                    &BTreeSet::new(),
                    plan,
                    None,
                    &dir,
                    true,
                    false,
                    false,
                    true,
                    true,
                    version,
                    MoxelChartSeriesAutomaticName::Stored,
                    false,
                    None,
                    false,
                    true,
                    None,
                    false,
                    DescriptorScope::Export,
                )
                .err()
                .unwrap(),
            );
        }
    }

    #[test]
    fn scheduled_job_resolves_a_module_stored_after_it() {
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
        use std::sync::Arc;

        for (platform, version) in [
            ("8.3.27.2214", InfobaseConfigSourceVersion::V2_20),
            ("8.5.1.1529", InfobaseConfigSourceVersion::V2_21),
        ] {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(platform)
                .join("combined/native");
            let files = [
                "ScheduledJobs/CovPredefined_true.xml",
                "CommonModules/CovHandlers.xml",
            ]
            .map(|name| {
                let path = root.join(name);
                let xml = Arc::new(std::fs::read(&path).unwrap());
                (path, xml)
            });
            let mut context = DescriptorContext::standalone(version.as_str());
            context.index = ConfigIndex::build_from_files(&root, &files).unwrap();
            let rows = [
                "ScheduledJob.CovPredefined_true",
                "CommonModule.CovHandlers",
            ]
            .into_iter()
            .zip(&files)
            .map(|(name, (path, xml))| {
                let entry = &context.index.objects[name];
                let raw = compile_descriptor(&entry.kind, path, xml, &context).unwrap();
                let binary = ibcmd_module_blob::deflate_raw(&raw).unwrap();
                config_row_from_binary(BinaryConfigRow {
                    file_name: entry.uuid.clone(),
                    part_no: 0,
                    data_size: binary.len() as i64,
                    binary,
                })
            })
            .collect::<Vec<_>>();
            let (audit, inputs) = audit_for_model(&rows, true);
            // EDS discovery also sees code 2. Keep the job lazy for the model decoder.
            assert!(eds_export::build(&audit.rows, version.as_str(), &inputs).is_none());
            assert!(inputs[&rows[0].file_name].tree.get().is_none());
            let texts = audit.rows;
            let plan = ModelPlan::from_inputs(&rows, &texts, version, true, inputs);
            let model = ModelExport::build(plan, &rows, &texts, &[], None, None, None).unwrap();
            // Selecting just the job still needs the module name, but not its XML.
            let (selected, mut inputs) = audit_for_model(&rows[..1], true);
            let selected_tree = inputs[&rows[0].file_name].tree().unwrap();
            let index = metadata_for_index(&rows, &rows[..1], &selected.rows, &mut inputs);
            assert!(Arc::ptr_eq(
                &inputs[&rows[0].file_name].tree().unwrap(),
                &selected_tree
            ));
            let partial = ModelPlan::from_inputs(&rows, &index, version, true, inputs);
            let partial =
                ModelExport::build(partial, &rows, &index, &[], None, None, None).unwrap();
            let module = &rows[1].file_name;
            assert!(matches!(
                model.prepared_rows[module].descriptor,
                PreparedDescriptor::Xml(_)
            ));
            assert!(!partial.prepared_rows.contains_key(module));
            assert_eq!(
                partial.names().name(module),
                Some("CommonModule.CovHandlers")
            );
            assert!(matches!(
                model
                    .prepared_rows
                    .get(&rows[0].file_name)
                    .map(|r| &r.descriptor),
                Some(PreparedDescriptor::Xml(_))
            ));
            assert!(matches!(
                partial
                    .prepared_rows
                    .get(&rows[0].file_name)
                    .map(|r| &r.descriptor),
                Some(PreparedDescriptor::Xml(_))
            ));
            let job = partial
                .export_row(&index[0], &rows[0].binary_bytes().unwrap())
                .unwrap()
                .unwrap();
            assert_eq!(job.xml, *files[0].1);
            assert_eq!(
                partial
                    .plan
                    .descriptor_decodes
                    .load(std::sync::atomic::Ordering::Relaxed),
                2
            );
            for ((row, text), (path, xml)) in rows.iter().zip(&texts).zip(&files) {
                let out = model
                    .export_row(text, &row.binary_bytes().unwrap())
                    .unwrap()
                    .unwrap();
                assert_eq!(root.join(out.relative_path), *path);
                assert_eq!(
                    std::str::from_utf8(&out.xml).unwrap(),
                    std::str::from_utf8(xml).unwrap()
                );
            }
        }
    }

    /// A registered text answers a header search from its marker table
    /// exactly as the plain search does: the first `{1,0,..}` marker, else
    /// the first `{0,0,..}` one, and nothing for a uuid it does not hold.
    #[test]
    fn a_registered_text_finds_the_same_headers() {
        let first = "11111111-1111-1111-1111-111111111111";
        let second = "22222222-2222-2222-2222-222222222222";
        let third = "33333333-3333-3333-3333-333333333333";
        let mut text = String::from("{1,{3,");
        // Padding past the registration threshold.
        text.push_str(&"{\"#\",0},".repeat(700));
        text.push_str(&format!(
            "{{0,0,{first}}},\"Старое\",{{0}},\"\",{{1,0,{first}}},\"Имя\",{{1,\"ru\",\"Синоним\"}},\"Комментарий\",\
             {{1,0,{second}}},\"Второе\",{{0}},\"\",{{0,0,{third}}},\"Третье\",{{0}},\"x\",{{1,0,{second}}},\"Дубль\",{{0}},\"\"}}}}"
        ));
        assert!(text.len() >= BRACE_JUMPS_MIN_TEXT);
        let plain = [first, second, third, "44444444-4444-4444-4444-444444444444"]
            .map(|uuid| parse_metadata_header_from_text(&text, uuid));
        let _registered = register_brace_jumps([text.as_str()]);
        let jumped = [first, second, third, "44444444-4444-4444-4444-444444444444"]
            .map(|uuid| parse_metadata_header_from_text(&text, uuid));
        assert_eq!(plain, jumped);
        assert_eq!(
            jumped[0].as_ref().map(|header| header.name.as_str()),
            Some("Имя")
        );
        assert_eq!(
            jumped[1].as_ref().map(|header| header.name.as_str()),
            Some("Второе")
        );
        assert_eq!(
            jumped[2].as_ref().map(|header| header.comment.as_str()),
            Some("x")
        );
        assert_eq!(jumped[3], None);
    }

    /// `mssql_dump`'s readers (form bodies, references, metadata rows)
    /// register their texts through the module's import of
    /// `ibcmd_1c_text::register_brace_jumps`, and the crate's splitters read
    /// that registration: there is one jump table per thread, the crate's.
    /// What the table answers is by design what the walk answers, so the
    /// table is observed through `registered_header_marker`, which reads the
    /// same table and answers `None` for a text it does not hold.
    #[test]
    fn texts_registered_through_mssql_dump_are_in_the_crate_jump_table() {
        let uuid = "11111111-1111-1111-1111-111111111111";
        let mut text = String::from("{1,");
        // Padding past the registration threshold.
        text.push_str(&"{\"#\",0},".repeat(700));
        let marker = format!("{{1,0,{uuid}}},");
        let marker_end = text.len() + marker.len();
        text.push_str(&marker);
        text.push_str("\"Имя\",{0},\"\"}");
        assert!(text.len() >= BRACE_JUMPS_MIN_TEXT);
        assert_eq!(ibcmd_1c_text::registered_header_marker(&text, uuid), None);
        let registered = register_brace_jumps([text.as_str()]);
        assert_eq!(
            ibcmd_1c_text::registered_header_marker(&text, uuid),
            Some(Some(marker_end))
        );
        assert_eq!(
            parse_metadata_header_from_text(&text, uuid).map(|header| header.name),
            Some("Имя".to_string())
        );
        drop(registered);
        assert_eq!(ibcmd_1c_text::registered_header_marker(&text, uuid), None);
    }

    #[test]
    fn kinds_go_to_their_folders() {
        for (kind, folder) in [
            ("Catalog", "Catalogs"),
            ("ChartOfAccounts", "ChartsOfAccounts"),
            ("BusinessProcess", "BusinessProcesses"),
            ("FilterCriterion", "FilterCriteria"),
            ("Form", "Forms"),
            ("Recalculation", "Recalculations"),
            ("Subsystem", "Subsystems"),
        ] {
            assert_eq!(kind_folder(kind).as_deref(), Some(folder), "{kind}");
        }
        assert_eq!(kind_folder("Configuration"), None);
    }

    #[test]
    fn descriptor_paths_keep_dots_in_actual_root_and_owned_names() {
        let attribute = "11111111-1111-1111-1111-111111111111";
        let catalog = "22222222-2222-2222-2222-222222222222";
        let form = "33333333-3333-3333-3333-333333333333";
        let mut names = NameIndex::default();
        names.insert_name(attribute, "CommonAttribute.Продажи-Сервис.2026");
        names.insert_name(catalog, "Catalog.Owner.2026");
        names.insert_name(form, "Catalog.Owner.2026.Form.Form.1");
        let plan = ModelPlan {
            inputs: DescriptorInputs::new(),
            descriptor_decodes: Default::default(),
            #[cfg(test)]
            trace: None,
            version: "2.20".into(),
            compatibility_mode: None,
            compat: Compat(8, 3, 27),
            full_inventory: None,
            unfetched_owned: Vec::new(),
            root: None,
            kinds: HashMap::from([
                (attribute.into(), "CommonAttribute"),
                (catalog.into(), "Catalog"),
            ]),
            owned: vec![(catalog.into(), "Form", form.into())],
            owned_kinds: HashMap::from([(form.into(), "Form")]),
        };
        let source_directories = descriptor_directories(&plan, &names).unwrap();
        let export = ModelExport {
            context: ExportContext {
                names,
                version: "2.20".into(),
                compat: Compat(8, 3, 27),
            },
            plan,
            source_directories,
            extension: false,
            report: ModelIndexReport::default(),
            reference_positions: HashMap::new(),
            prepared_rows: HashMap::new(),
            absent_default_style: false,
            rows_reusing_headers: Default::default(),
        };
        assert_eq!(
            export.relative_path(attribute, "CommonAttribute"),
            Some(PathBuf::from("CommonAttributes/Продажи-Сервис.2026.xml"))
        );
        assert_eq!(
            export.relative_path(form, "Form"),
            Some(PathBuf::from("Catalogs/Owner.2026/Forms/Form.1.xml"))
        );
    }

    #[test]
    fn descriptor_paths_reject_nonportable_owner_names() {
        let catalog = "22222222-2222-2222-2222-222222222222";
        let mut names = NameIndex::default();
        names.insert_name(catalog, "Catalog.Owner.");
        let plan = ModelPlan {
            inputs: DescriptorInputs::new(),
            descriptor_decodes: Default::default(),
            #[cfg(test)]
            trace: None,
            version: "2.20".into(),
            compatibility_mode: None,
            compat: Compat(8, 3, 27),
            full_inventory: None,
            unfetched_owned: Vec::new(),
            root: None,
            kinds: HashMap::from([(catalog.into(), "Catalog")]),
            owned: vec![],
            owned_kinds: HashMap::new(),
        };
        assert!(descriptor_directories(&plan, &names).is_err());
    }

    #[test]
    fn descriptor_paths_reject_ambiguous_and_nonportable_children() {
        let catalog = "22222222-2222-2222-2222-222222222222";
        let first = "33333333-3333-3333-3333-333333333333";
        let second = "44444444-4444-4444-4444-444444444444";
        let mut names = NameIndex::default();
        names.insert_name(catalog, "Catalog.Owner.2026");
        names.insert_name(first, "Catalog.Owner.2026.Form.Form.1");
        names.insert_name(second, "Catalog.Owner.2026.Form.form.1");
        let plan = ModelPlan {
            inputs: DescriptorInputs::new(),
            descriptor_decodes: Default::default(),
            #[cfg(test)]
            trace: None,
            version: "2.20".into(),
            compatibility_mode: None,
            compat: Compat(8, 3, 27),
            full_inventory: None,
            unfetched_owned: Vec::new(),
            root: None,
            kinds: HashMap::from([(catalog.into(), "Catalog")]),
            owned: vec![
                (catalog.into(), "Form", first.into()),
                (catalog.into(), "Form", second.into()),
            ],
            owned_kinds: HashMap::from([(first.into(), "Form"), (second.into(), "Form")]),
        };
        assert!(descriptor_directories(&plan, &names).is_err());
        names.set_name(second, "Catalog.Owner.2026.Form.Other.");
        assert!(descriptor_directories(&plan, &names).is_err());
        names.set_name(second, "Catalog.Owner.2026.Form.Other.2");
        assert!(descriptor_directories(&plan, &names).is_ok());
    }
}
