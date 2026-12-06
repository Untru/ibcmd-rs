//! Prove and publish nonstructural metadata header display changes.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    common::validate_registry_identity,
    export::names::{owned_objects_with_classes_strict, root_class_kinds},
    root::export::{
        ConfigurationTextPropertiesLayout as TextLayout, configuration_descriptor_footer,
        configuration_service_facts, unsigned_configuration_footer,
    },
};
use ibcmd_restructure::{
    brace::validate_counted_localized_strings,
    configuration_service::{inflate_complete_row, parse_root_plain},
    descriptor::{HeaderSpelling, MetadataHeaderLayout as Layout},
    names::deflate,
    service_cache::{CONFIGURATION_CLASS, CONFIGURATION_KIND, SI_VERSIONS, configuration_rows},
};
use uuid::Uuid;

use super::check::Rows;
use crate::{
    apply_check::{ObjectOp, Verdict},
    mssql_config_apply::{
        si,
        synonyms::{SynonymChange, rewrite_registry},
    },
    restructure::caches::{facts::localized_pairs, registry::REGISTRY_ROW},
    snapshot::{ConfigurationSnapshot, StoredTimestamp},
};

type Pairs = Vec<(String, String)>;

/// An independently checked metadata header. All fields except the two
/// display fields must remain exactly equal; no unexplained raw changes
/// are admitted on the basis of decoded XML alone.
fn header(items: &[Brace]) -> Result<Option<(&str, &str, Pairs)>> {
    let Some(version) = items.get(Layout::VERSION).and_then(Brace::as_atom) else {
        return Ok(None);
    };
    let Some(identity) = items.get(Layout::IDENTITY).and_then(Brace::as_list) else {
        return Ok(None);
    };
    let Some(identity_version) = identity
        .get(Layout::IDENTITY_VERSION)
        .and_then(Brace::as_atom)
    else {
        return Ok(None);
    };
    let Some(spelling) = HeaderSpelling::detect(version, identity_version) else {
        return Ok(None);
    };
    if items.len() != spelling.ordinary_fields()
        || identity.len() != Layout::IDENTITY_FIELDS
        || identity[Layout::IDENTITY_RESERVED].as_atom() != Some("0")
    {
        return Ok(None);
    }
    let Some(owner) = identity[Layout::IDENTITY_UUID]
        .as_atom()
        .filter(|id| Uuid::parse_str(id).is_ok_and(|uuid| !uuid.is_nil()))
    else {
        return Ok(None);
    };
    let Some(name) = items[Layout::NAME].as_str() else {
        return Ok(None);
    };
    if items[Layout::COMMENT].as_str().is_none() {
        return Ok(None);
    }
    let peers = localized_pairs(&items[Layout::SYNONYM])?;
    validate_registry_identity(name, &peers)?;
    Ok(Some((owner, name, peers)))
}

pub(super) fn compare(
    before: &Brace,
    after: &Brace,
    changed: &mut BTreeMap<String, Pairs>,
) -> Result<bool> {
    if before == after {
        return Ok(true);
    }
    let (Some(before), Some(after)) = (before.as_list(), after.as_list()) else {
        return Ok(false);
    };
    if before.len() != after.len() {
        return Ok(false);
    }
    match (header(before)?, header(after)?) {
        (Some((previous, _, old)), Some((owner, _, new))) => {
            if previous != owner
                || !before
                    .iter()
                    .zip(after)
                    .enumerate()
                    .all(|(at, (left, right))| {
                        at == Layout::SYNONYM || at == Layout::COMMENT || left == right
                    })
            {
                return Ok(false);
            }
            if old != new
                && let Some(prior) = changed.insert(owner.to_ascii_lowercase(), new.clone())
            {
                ensure!(
                    prior == new,
                    "staged headers disagree on display text for {owner}"
                );
            }
        }
        (None, None) => {
            for (left, right) in before.iter().zip(after) {
                if !compare(left, right, changed)? {
                    return Ok(false);
                }
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The Configuration root additionally owns measured localized and scalar
/// descriptive properties. The decoder has already bound the complete
/// root envelope and its unsigned/retained footer. Follow only the exact
/// schema path to those fields, compare every other field by the previous
/// header-only rule, and validate both changed counted strings without
/// materializing another copy of the large content.
fn compare_configuration_text(
    before: &[Brace],
    after: &[Brace],
    property_path: &[usize],
    changed: &mut BTreeMap<String, Pairs>,
) -> Result<bool> {
    if before.len() != after.len() {
        return Ok(false);
    }
    if let Some((&slot, rest)) = property_path.split_first() {
        if slot >= before.len() {
            return Ok(false);
        }
        for (index, (left, right)) in before.iter().zip(after).enumerate() {
            let equal = if index == slot {
                match (left.as_list(), right.as_list()) {
                    (Some(left), Some(right)) => {
                        compare_configuration_text(left, right, rest, changed)?
                    }
                    _ => false,
                }
            } else {
                compare(left, right, changed)?
            };
            if !equal {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    let tag = before.first().and_then(Brace::as_atom);
    if tag != after.first().and_then(Brace::as_atom)
        || !tag.is_some_and(|tag| TextLayout::accepts(tag, before.len()))
    {
        return Ok(false);
    }
    for (index, (left, right)) in before.iter().zip(after).enumerate() {
        if left == right {
            continue;
        }
        if TextLayout::LOCALIZED.iter().any(|(_, slot)| *slot == index) {
            validate_counted_localized_strings(left)?;
            validate_counted_localized_strings(right)?;
        } else if TextLayout::SCALARS.iter().any(|(_, slot)| *slot == index) {
            if left.as_str().is_none() || right.as_str().is_none() {
                return Ok(false);
            }
        } else if !compare(left, right, changed)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// No fixed note/report limit is used for admission. Every changed owner
/// is individually proved against its raw descriptor.
pub(crate) fn admit(
    source: &ConfigurationSnapshot,
    verdict: &Verdict,
) -> Result<Option<Vec<SynonymChange>>> {
    if verdict.needs_restructuring || !verdict.is_conclusive() {
        return Ok(None);
    }
    let active = Rows::new(&source.active);
    let staged = Rows::new(&source.staged);
    let mut changed = BTreeMap::new();
    for object in verdict.objects.iter().filter(|object| object.changes != 0) {
        if object.op != ObjectOp::Changed || object.class.is_some() {
            return Ok(None);
        }
        let before = parse_row_strict(&inflate_complete_row(
            &active
                .stored(&object.file_name)
                .context("changed active descriptor absent")?,
        )?)?;
        let after = parse_row_strict(&inflate_complete_row(
            &staged
                .stored(&object.file_name)
                .context("changed staged descriptor absent")?,
        )?)?;
        let mut local = BTreeMap::new();
        let same_display_only = if object.kind == CONFIGURATION_KIND {
            if let (Some((previous, old_footer)), Some((next, new_footer))) = (
                configuration_descriptor_footer(&before),
                configuration_descriptor_footer(&after),
            ) {
                if old_footer == new_footer
                    || (unsigned_configuration_footer(old_footer).is_some()
                        && unsigned_configuration_footer(new_footer).is_some())
                {
                    compare_configuration_text(
                        previous,
                        next,
                        &TextLayout::PROPERTIES_PATH,
                        &mut local,
                    )?
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            compare(&before, &after, &mut local)?
        };
        if !same_display_only {
            return Ok(None);
        }
        if object.kind == CONFIGURATION_KIND && !local.is_empty() {
            let facts = configuration_service_facts(&after)?;
            // The Configuration header owns its module-group identity;
            // the registry record instead belongs to the root descriptor.
            if let Some(pairs) = local.remove(&facts.module_group_uuid) {
                ensure!(
                    local.insert(facts.uuid, pairs).is_none(),
                    "configuration header identity conflicts with its registry root"
                );
            }
        }
        for (owner, pairs) in local {
            if let Some(previous) = changed.insert(owner.clone(), pairs.clone()) {
                ensure!(
                    previous == pairs,
                    "staged descriptors disagree on synonyms for {owner}"
                );
            }
        }
    }
    Ok(Some(
        changed
            .into_iter()
            .map(|(uuid, synonyms)| SynonymChange { uuid, synonyms })
            .collect(),
    ))
}

/// A registration transition may be composed with a display edit only when
/// every changed physical configuration payload belongs to the proved
/// retained descriptor cohort. The ordinary display route also admits some
/// body copies; those must use their own registration/lifecycle proof.
pub(crate) struct RegisteredDisplay {
    pub(crate) descriptors: BTreeSet<String>,
    pub(crate) changes: Vec<SynonymChange>,
    source: [u8; 32],
}

impl RegisteredDisplay {
    pub(crate) fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            self.source == source.fingerprint()?,
            "registered display proof is stale"
        );
        Ok(())
    }
}

fn collect_headers(node: &Brace, headers: &mut BTreeMap<String, (String, Pairs)>) -> Result<()> {
    let Some(items) = node.as_list() else {
        return Ok(());
    };
    if let Some((uuid, name, pairs)) = header(items)? {
        let key = uuid.to_ascii_lowercase();
        let facts = (name.to_owned(), pairs);
        if let Some(previous) = headers.get(&key) {
            ensure!(
                previous == &facts,
                "conflicting retained descriptor headers"
            );
        } else {
            headers.insert(key, facts);
        }
        return Ok(());
    }
    for member in items {
        collect_headers(member, headers)?;
    }
    Ok(())
}

/// Every changed standalone metadata descriptor has a schema-owned registry
/// identity. Inline headers are different: some have no SI record. Bind all
/// represented inline headers to the active name and synonym, and require
/// the complete independently declared parent/class for standalone owners.
fn require_registry_preimage(
    source: &ConfigurationSnapshot,
    descriptors: &BTreeSet<String>,
    changes: &[SynonymChange],
) -> Result<()> {
    let active = Rows::new(&source.active);
    let root_id = parse_root_plain(
        &active
            .complete_content(configuration_rows::ROOT)?
            .context("registered display configuration root missing")?,
    )?
    .configuration_uuid
    .to_ascii_lowercase();
    let tree = parse_row_strict(
        &active
            .complete_content(&root_id)?
            .context("registered display root descriptor missing")?,
    )?;
    let root = configuration_service_facts(&tree)?;
    ensure!(
        root.uuid.eq_ignore_ascii_case(&root_id),
        "registered display root identity differs"
    );
    let mut parents = BTreeMap::<String, (String, &'static str)>::new();
    if descriptors.contains(&root_id) {
        parents.insert(
            root_id.clone(),
            (Uuid::nil().to_string(), CONFIGURATION_CLASS),
        );
    }
    for (kind, ids) in &root.children {
        for id in ids
            .iter()
            .map(|id| id.to_ascii_lowercase())
            .filter(|id| descriptors.contains(id))
        {
            let class = root_class_kinds()
                .iter()
                .find_map(|(class, candidate)| (*candidate == kind.as_str()).then_some(*class))
                .context("registered display root class is not schema-owned")?;
            ensure!(
                parents.insert(id, (root_id.clone(), class)).is_none(),
                "duplicate registered display root member"
            );
        }
    }
    let owners = parents.keys().cloned().collect::<BTreeSet<_>>();
    let missing = descriptors
        .difference(&owners)
        .cloned()
        .collect::<BTreeSet<_>>();
    if !missing.is_empty() {
        // Separately stored owned descriptors retain their parent-specific
        // class. Only search the complete owned graph for the unresolved
        // changed identities; ordinary top-level edits need no such scan.
        for owner in active
            .names()
            .filter(|name| name.as_str() != root_id.as_str() && Uuid::parse_str(name).is_ok())
        {
            let descriptor = parse_row_strict(
                &active
                    .complete_content(owner)?
                    .context("registered display owner descriptor missing")?,
            )?;
            for (class, _, id) in owned_objects_with_classes_strict(&descriptor)? {
                let id = id.to_ascii_lowercase();
                if missing.contains(&id) {
                    ensure!(
                        parents.insert(id, (owner.clone(), class)).is_none(),
                        "duplicate registered display owned member"
                    );
                }
            }
        }
    }
    ensure!(
        parents.len() == descriptors.len(),
        "registered display descriptor has no schema-owned registry parent"
    );
    let mut headers = BTreeMap::new();
    for id in descriptors {
        let row = parse_row_strict(
            &active
                .complete_content(id)?
                .context("registered display active descriptor missing")?,
        )?;
        collect_headers(&row, &mut headers)?;
    }
    if descriptors.contains(&root_id) {
        let facts = (root.name, localized_pairs(&root.synonym)?);
        if let Some(header) = headers.remove(&root.module_group_uuid) {
            ensure!(
                header == facts,
                "registered display root header differs from its service facts"
            );
        }
        ensure!(
            headers.insert(root_id.clone(), facts).is_none(),
            "registered display root header identity is ambiguous"
        );
    }
    ensure!(
        changes
            .iter()
            .all(|change| headers.contains_key(&change.uuid)),
        "registered display synonym change lacks its old header"
    );
    let registry = Rows::new(&source.params)
        .complete_content(REGISTRY_ROW)?
        .context("registered display active Registry missing")?;
    let main = ibcmd_restructure_engine::si::parse(&registry)?;
    let mut records = BTreeMap::new();
    for record in &main.records {
        if headers.contains_key(&record.uuid) {
            ensure!(
                records.insert(record.uuid.as_str(), record).is_none(),
                "duplicate registered display Registry identity"
            );
        }
    }
    for (id, (parent, class)) in &parents {
        let record = records
            .get(id.as_str())
            .context("mandatory registered display Registry record missing")?;
        ensure!(
            record.parent == *parent
                && main.classes.get(record.kind).map(String::as_str) == Some(*class),
            "registered display Registry parent or class differs from active descriptor"
        );
    }
    let mut old_changes = Vec::new();
    for (id, record) in records {
        let (name, pairs) = &headers[id];
        ensure!(
            &record.name == name,
            "registered display Registry name differs from active descriptor"
        );
        old_changes.push(SynonymChange {
            uuid: id.to_owned(),
            synonyms: pairs.clone(),
        });
    }
    let (_, old_rewrites) = rewrite_registry(&registry, &old_changes)?;
    ensure!(
        old_rewrites == 0,
        "registered display Registry synonyms differ from active descriptors"
    );
    Ok(())
}

pub(crate) fn admit_registered_descriptor(
    source: &ConfigurationSnapshot,
    verdict: &Verdict,
) -> Result<Option<RegisteredDisplay>> {
    if verdict.stats.added_files != 0
        || verdict.stats.removed_files != 0
        || verdict.stats.format_upgrades != 0
        || verdict.stats.eds_service_changes != 0
    {
        return Ok(None);
    }
    let Some(changes) = admit(source, verdict)? else {
        return Ok(None);
    };
    let descriptors = verdict
        .objects
        .iter()
        .filter(|object| object.changes != 0)
        .map(|object| object.file_name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    if descriptors.is_empty()
        || descriptors
            .iter()
            .any(|name| Uuid::parse_str(name).is_err())
    {
        return Ok(None);
    }
    let active = Rows::new(&source.active);
    let staged = Rows::new(&source.staged);
    if let Some(deleted) = staged.complete_content(configuration_rows::DELETED)?
        && !ibcmd_module_blob::parse_deleted_plain(&deleted)?.is_empty()
    {
        return Ok(None);
    }
    for name in staged.names() {
        if name == configuration_rows::VERSIONS
            || name == configuration_rows::DELETED
            || active.same_payload(&staged, name)
        {
            continue;
        }
        if !descriptors.contains(name) || !active.contains(name) {
            return Ok(None);
        }
    }
    ensure!(
        descriptors
            .iter()
            .all(|name| active.contains(name) && staged.contains(name)),
        "registered display descriptor census differs"
    );
    require_registry_preimage(source, &descriptors, &changes)?;
    Ok(Some(RegisteredDisplay {
        descriptors,
        changes,
        source: source.fingerprint()?,
    }))
}

/// Keep the original packed registry if no header changes are required;
/// otherwise use the same exact synonym rewrite for every backend.
pub(crate) fn registry_projection(
    stored: &[u8],
    changes: &[SynonymChange],
) -> Result<(Vec<u8>, usize)> {
    if changes.is_empty() {
        return Ok((stored.to_vec(), 0));
    }
    let (plain, count) = rewrite_registry(&inflate_complete_row(stored)?, changes)?;
    Ok((
        if count == 0 {
            stored.to_vec()
        } else {
            deflate(&plain)?
        },
        count,
    ))
}

pub(super) fn publish(
    output: &mut ConfigurationSnapshot,
    changes: &[SynonymChange],
    now: &StoredTimestamp,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let params = Rows::new(&output.params);
    let stored = params
        .stored(REGISTRY_ROW)
        .context("metadata registry missing")?;
    let (registry, count) = registry_projection(&stored, changes)?;
    if count == 0 {
        return Ok(());
    }
    let versions = si::set_si_version(
        &params
            .stored(SI_VERSIONS)
            .context("service version map missing")?,
        REGISTRY_ROW,
        Uuid::new_v4(),
    )?;
    super::structural::replace(&mut output.params, REGISTRY_ROW, &registry, true, now)?;
    super::structural::replace(&mut output.params, SI_VERSIONS, &versions, false, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11111111-1111-4111-8111-111111111111";

    fn header_text(synonym: &str, comment: &str, flag: u8) -> Brace {
        parse_row_strict(format!("{{3,{{1,0,{ID}}},\"Owner\",{{1,\"en\",\"{synonym}\"}},\"{comment}\",{flag},0,00000000-0000-0000-0000-000000000000,0}}").as_bytes()).unwrap()
    }

    #[test]
    fn only_localized_header_display_fields_can_differ() {
        let before = header_text("previous", "comment", 0);
        let new = header_text("new", "new comment", 0);
        let mut changes = BTreeMap::new();
        assert!(compare(&before, &new, &mut changes).unwrap());
        assert_eq!(changes[ID], vec![("en".into(), "new".into())]);
        assert!(
            !compare(
                &before,
                &header_text("new", "new comment", 1),
                &mut BTreeMap::new()
            )
            .unwrap()
        );
        let mut invalid = new.clone();
        invalid.as_list_mut().unwrap()[Layout::SYNONYM] =
            Brace::list(vec![Brace::atom(usize::MAX)]);
        assert!(compare(&before, &invalid, &mut BTreeMap::new()).is_err());
        let duplicate = Brace::list(vec![new, header_text("conflicting", "", 0)]);
        assert!(
            compare(
                &Brace::list(vec![before.clone(), before]),
                &duplicate,
                &mut BTreeMap::new()
            )
            .is_err()
        );
    }

    #[test]
    fn configuration_scalar_information_admission_requires_string_pairs() {
        for (tag, fields) in [(67, 60), (68, 61), (76, 77)] {
            let mut before = vec![Brace::atom(0); fields];
            before[0] = Brace::atom(tag);
            for slot in [14, 15, 16] {
                before[slot] = Brace::str("previous");
            }
            for slot in [14, 15, 16] {
                let mut after = before.clone();
                after[slot] = Brace::str("Новый & \"text\"");
                let mut synonyms = BTreeMap::new();
                assert!(
                    compare_configuration_text(&before, &after, &[], &mut synonyms).unwrap(),
                    "tag {tag}, scalar slot {slot}"
                );
                assert!(synonyms.is_empty());
                after[slot] = Brace::str("");
                assert!(
                    compare_configuration_text(&before, &after, &[], &mut BTreeMap::new()).unwrap()
                );
                after[slot] = Brace::atom(0);
                assert!(
                    !compare_configuration_text(&before, &after, &[], &mut BTreeMap::new())
                        .unwrap()
                );
                assert!(
                    !compare_configuration_text(&after, &before, &[], &mut BTreeMap::new())
                        .unwrap()
                );
            }
            let mut after = before.clone();
            after[14] = Brace::str("vendor");
            after[15] = Brace::str("version");
            after[16] = Brace::str("address");
            assert!(
                compare_configuration_text(&before, &after, &[], &mut BTreeMap::new()).unwrap()
            );
            after[2] = Brace::str("unrelated");
            assert!(
                !compare_configuration_text(&before, &after, &[], &mut BTreeMap::new()).unwrap()
            );
        }
    }

    #[test]
    fn configuration_text_admission_is_slot_and_tuple_bound() {
        let mut previous = vec![Brace::atom(0); 61];
        previous[0] = Brace::atom(68);
        for (_, slot) in TextLayout::LOCALIZED {
            previous[slot] = Brace::list(vec![Brace::atom(0)]);
        }
        let mut next = previous.clone();
        for (_, slot) in TextLayout::LOCALIZED {
            next[slot] = Brace::list(vec![Brace::atom(1), Brace::str("ru"), Brace::str("text")]);
        }
        let mut changed = BTreeMap::new();
        assert!(compare_configuration_text(&previous, &next, &[], &mut changed).unwrap());
        assert!(changed.is_empty());
        next[TextLayout::VERSION] = Brace::str("new");
        assert!(!compare_configuration_text(&previous, &next, &[], &mut BTreeMap::new()).unwrap());
        next[TextLayout::VERSION] = previous[TextLayout::VERSION].clone();
        next[TextLayout::DETAILED_INFORMATION] =
            Brace::list(vec![Brace::atom(2), Brace::str("ru"), Brace::str("text")]);
        assert!(compare_configuration_text(&previous, &next, &[], &mut BTreeMap::new()).is_err());
        next[TextLayout::DETAILED_INFORMATION] = previous[TextLayout::DETAILED_INFORMATION].clone();
        next[0] = Brace::atom(76);
        assert!(!compare_configuration_text(&previous, &next, &[], &mut BTreeMap::new()).unwrap());
    }
}
