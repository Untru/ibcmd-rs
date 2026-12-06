//! Registry class identities follow their first encounter in the record traversal.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};

use super::{Insertion, NewRecord, SiMain, edit_records, parse};

fn used_class_order(main: &SiMain) -> Result<Vec<usize>> {
    ensure!(
        main.classes.iter().collect::<BTreeSet<_>>().len() == main.classes.len()
            && main
                .classes
                .iter()
                .all(|class| crate::text::is_uuid_text(class)),
        "registry class identities are invalid or ambiguous"
    );
    let mut used = BTreeSet::new();
    let mut order = Vec::new();
    for record in &main.records {
        ensure!(
            record.kind < main.classes.len(),
            "registry record has no class binding"
        );
        if used.insert(record.kind) {
            order.push(record.kind);
        }
    }
    Ok(order)
}

fn order(main: &SiMain) -> Result<Vec<usize>> {
    let order = used_class_order(main)?;
    ensure!(
        order.len() == main.classes.len(),
        "registry contains an unreferenced class"
    );
    Ok(order)
}

fn replace(text: &[u8], mut edits: Vec<(usize, usize, Vec<u8>)>) -> Result<Vec<u8>> {
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    let mut result = Vec::new();
    let mut copied = 0;
    for (start, end, bytes) in edits {
        ensure!(
            start >= copied && end >= start && end <= text.len(),
            "invalid registry class edit"
        );
        result.extend_from_slice(&text[copied..start]);
        result.extend_from_slice(&bytes);
        copied = end;
    }
    result.extend_from_slice(&text[copied..]);
    Ok(result)
}

fn class_text(classes: &[String]) -> Vec<u8> {
    let mut text = classes.len().to_string();
    for class in classes {
        text.push(',');
        text.push_str(class);
    }
    text.into_bytes()
}

/// Add temporary class bindings without changing existing kind numbers.
/// The caller inserts their records, then calls [`canonical_classes`].
pub(crate) fn append_classes(text: &[u8], additional: &[&str]) -> Result<Vec<u8>> {
    let main = parse(text)?;
    ensure!(
        order(&main)? == (0..main.classes.len()).collect::<Vec<_>>(),
        "registry class order is not its measured first-use traversal"
    );
    let mut classes = main.classes.clone();
    for class in additional {
        ensure!(
            crate::text::is_uuid_text(class),
            "new registry class is not a UUID"
        );
        let class = class.to_ascii_lowercase();
        if !classes.contains(&class) {
            classes.push(class);
        }
    }
    if classes == main.classes {
        return Ok(text.to_vec());
    }
    replace(
        text,
        vec![(main.class_span.0, main.class_span.1, class_text(&classes))],
    )
}

/// Rebuild the class list from first use and remap all record kinds together.
/// Names, parents, synonyms, flags and unrelated byte spans stay unchanged.
pub(crate) fn canonical_classes(text: &[u8]) -> Result<Vec<u8>> {
    let main = parse(text)?;
    let order = order(&main)?;
    remap_classes(text, &main, &order)
}

/// Retire already-bound leaf records. Only the classes made unused by
/// exactly these removals disappear; stale input bindings remain a refusal.
/// The complete class list and surviving kind indices are remapped together.
pub(crate) fn retire_leaf_classes(text: &[u8], removed: &BTreeSet<String>) -> Result<Vec<u8>> {
    if removed.is_empty() {
        return Ok(text.to_vec());
    }
    let original = parse(text)?;
    ensure!(
        order_from_output(&original)?,
        "retired registry class order is not its measured first-use traversal"
    );
    let mut removals = BTreeSet::new();
    for uuid in removed {
        let index = original
            .index_of(uuid)
            .context("retired registry member absent")?;
        ensure!(
            index != 0 && original.subtree_end(index) == index + 1 && removals.insert(index),
            "registry retirement is not a unique non-root leaf"
        );
    }
    let indices = removals.iter().copied().collect::<Vec<_>>();
    let edited = edit_records(text, &original, &[], &indices)?;
    let parsed = parse(&edited)?;
    ensure!(
        original.classes == parsed.classes
            && original.records.len() - removals.len() == parsed.records.len()
            && original
                .records
                .iter()
                .enumerate()
                .filter(|(index, _)| !removals.contains(index))
                .map(|(_, record)| &text[record.start..record.end])
                .eq(parsed
                    .records
                    .iter()
                    .map(|record| &edited[record.start..record.end])),
        "registry retirement changed an unrelated record"
    );
    let used = used_class_order(&parsed)?;
    remap_classes(&edited, &parsed, &used)
}

fn remap_classes(text: &[u8], main: &SiMain, order: &[usize]) -> Result<Vec<u8>> {
    if order == (0..main.classes.len()).collect::<Vec<_>>() {
        return Ok(text.to_vec());
    }
    let remap = order
        .iter()
        .enumerate()
        .map(|(new, old)| (*old, new))
        .collect::<BTreeMap<_, _>>();
    let classes = order
        .iter()
        .map(|old| main.classes[*old].clone())
        .collect::<Vec<_>>();
    let mut edits = vec![(main.class_span.0, main.class_span.1, class_text(&classes))];
    for (record, span) in main.records.iter().zip(&main.kind_spans) {
        let kind = remap[&record.kind];
        if kind != record.kind {
            edits.push((span.0, span.1, kind.to_string().into_bytes()));
        }
    }
    let result = replace(text, edits)?;
    let check = parse(&result)?;
    ensure!(
        check.classes == classes && order_from_output(&check)?,
        "registry class remap did not verify"
    );
    Ok(result)
}

/// Identity and class from a complete, ordered Configuration membership.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct RootMember {
    pub uuid: String,
    pub class: String,
}

/// A source-bound leaf descriptor. The caller proves its family, body and
/// service semantics separately; this type carries only registry facts.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct RootLeafAddition {
    pub member: RootMember,
    pub name: String,
    /// Native-escaped synonym pairs, in descriptor order.
    pub synonyms: Vec<(String, String)>,
    pub flags: (u8, u8),
}

fn leaf_record(root: &str, kind: usize, leaf: &RootLeafAddition) -> NewRecord {
    NewRecord {
        uuid: leaf.member.uuid.clone(),
        parent: root.to_owned(),
        kind,
        name: leaf.name.clone(),
        synonyms: leaf.synonyms.clone(),
        flags: leaf.flags,
    }
}

/// Rewrite only retained root leaf headers. The complete old record must
/// match its independently verified descriptor before the edit; class,
/// parent, identity, flags, membership and unrelated bytes are retained.
pub fn edit_root_leaf_headers(
    text: &[u8],
    root: &str,
    changes: &[(RootLeafAddition, RootLeafAddition)],
) -> Result<Vec<u8>> {
    edit_scoped_leaf_headers(text, root, root, changes, &BTreeSet::new())
}

/// Both flags have independently verified descriptor meanings for the
/// selected root form identities. No other header edit may change flags.
pub(crate) fn edit_root_leaf_headers_with_flags(
    text: &[u8],
    root: &str,
    changes: &[(RootLeafAddition, RootLeafAddition)],
    verified_flags: &BTreeSet<String>,
) -> Result<Vec<u8>> {
    edit_scoped_leaf_headers(text, root, root, changes, verified_flags)
}

pub fn edit_owned_leaf_headers(
    text: &[u8],
    root: &str,
    owner: &str,
    changes: &[(RootLeafAddition, RootLeafAddition)],
) -> Result<Vec<u8>> {
    ensure!(owner != root, "owned leaf requires a non-root owner");
    edit_scoped_leaf_headers(text, root, owner, changes, &BTreeSet::new())
}

/// Owned Form flags have the same exact-header contract as CommonForm.
/// Only selected, independently verified descriptor identities may change.
pub(crate) fn edit_owned_leaf_headers_with_flags(
    text: &[u8],
    root: &str,
    owner: &str,
    changes: &[(RootLeafAddition, RootLeafAddition)],
    verified_flags: &BTreeSet<String>,
) -> Result<Vec<u8>> {
    ensure!(owner != root, "owned leaf requires a non-root owner");
    edit_scoped_leaf_headers(text, root, owner, changes, verified_flags)
}

fn edit_scoped_leaf_headers(
    text: &[u8],
    root: &str,
    owner: &str,
    changes: &[(RootLeafAddition, RootLeafAddition)],
    verified_flags: &BTreeSet<String>,
) -> Result<Vec<u8>> {
    let original = parse(text)?;
    ensure!(
        order_from_output(&original)?,
        "root leaf header preimage has noncanonical class order"
    );
    let membership = scoped_members(&original, root, owner)?;
    let mut seen = BTreeSet::new();
    let mut flag_changes = BTreeSet::new();
    let mut edits = Vec::new();
    for (before, after) in changes {
        ensure!(
            before.member == after.member
                && (before.flags == after.flags || verified_flags.contains(&before.member.uuid))
                && seen.insert(before.member.uuid.as_str()),
            "root leaf header edit changes identity, class or flags, or repeats an owner"
        );
        if before.flags != after.flags {
            flag_changes.insert(before.member.uuid.clone());
        }
        let index = original
            .index_of(&before.member.uuid)
            .context("retained root leaf header missing")?;
        let record = &original.records[index];
        ensure!(
            record.parent == owner
                && original.classes[record.kind] == before.member.class
                && original.subtree_end(index) == index + 1,
            "retained root header does not bind a leaf of its declared class"
        );
        let old = leaf_record(owner, record.kind, before).render(original.eol);
        ensure!(
            &text[record.start..record.end] == old.as_bytes(),
            "retained root leaf registry record differs from verified descriptor"
        );
        let new = leaf_record(owner, record.kind, after).render(original.eol);
        if new != old {
            edits.push((record.start, record.end, new.into_bytes()));
        }
    }
    ensure!(
        flag_changes == *verified_flags,
        "flag transition does not match its verified owner census"
    );
    let result = replace(text, edits)?;
    let verified = parse(&result)?;
    ensure!(
        verified.classes == original.classes
            && scoped_members(&verified, root, owner)? == membership,
        "retained root leaf edit changed membership or class binding"
    );
    for (_, after) in changes {
        let index = verified
            .index_of(&after.member.uuid)
            .context("retained leaf missing after edit")?;
        let record = &verified.records[index];
        ensure!(
            record.name == after.name
                && &result[record.start..record.end]
                    == leaf_record(owner, record.kind, after)
                        .render(verified.eol)
                        .as_bytes(),
            "retained leaf header did not round-trip"
        );
    }
    Ok(result)
}

fn root_members(main: &SiMain, root: &str) -> Result<Vec<RootMember>> {
    let first = main.records.first().context("empty registry")?;
    let nil = uuid::Uuid::nil().to_string();
    ensure!(
        first.uuid == root && first.uuid != nil && first.parent == nil,
        "registry root does not match the Configuration"
    );
    let mut seen = BTreeSet::new();
    seen.insert(root);
    let mut ancestors = vec![root];
    let mut members = Vec::new();
    for record in &main.records[1..] {
        ensure!(
            record.uuid != nil && seen.insert(record.uuid.as_str()),
            "nil or duplicate registry UUID"
        );
        while ancestors.last().is_some_and(|id| *id != record.parent) {
            ancestors.pop();
        }
        ensure!(
            !ancestors.is_empty(),
            "registry is not a complete depth-first root traversal"
        );
        if record.parent == root {
            members.push(RootMember {
                uuid: record.uuid.clone(),
                class: main.classes[record.kind].clone(),
            });
        }
        ancestors.push(record.uuid.as_str());
    }
    Ok(members)
}

/// Edit membership of root leaf objects against both complete ordered root
/// inventories. A class can disappear only because its last verified record
/// was removed by this operation; unrelated stale class bindings still refuse.
/// This edits registry bytes only, not application/security/service state.
pub fn transition_root_leaves(
    text: &[u8],
    root: &str,
    before: &[RootMember],
    after: &[RootMember],
    additions: &[RootLeafAddition],
) -> Result<Vec<u8>> {
    transition_scoped_leaves(text, root, root, before, after, additions)
}

/// Move complete already-verified leaf records within one root family.
/// Other class positions and all unaffected bytes remain unchanged.
pub(crate) fn reorder_root_leaf_family(
    text: &[u8],
    root: &str,
    before: &[RootMember],
    after: &[RootMember],
    family: &str,
) -> Result<Vec<u8>> {
    reorder_scoped_leaf_family(text, root, root, before, after, family)
}

pub(crate) fn reorder_owned_leaf_family(
    text: &[u8],
    root: &str,
    owner: &str,
    before: &[RootMember],
    after: &[RootMember],
    family: &str,
) -> Result<Vec<u8>> {
    ensure!(
        root != owner,
        "owned leaf permutation requires a non-root owner"
    );
    reorder_scoped_leaf_family(text, root, owner, before, after, family)
}

fn reorder_scoped_leaf_family(
    text: &[u8],
    root: &str,
    owner: &str,
    before: &[RootMember],
    after: &[RootMember],
    family: &str,
) -> Result<Vec<u8>> {
    let main = parse(text)?;
    ensure!(
        order(&main)? == (0..main.classes.len()).collect::<Vec<_>>()
            && scoped_members(&main, root, owner)? == before,
        "registry does not match ordered active root membership"
    );
    let identity = |members: &[RootMember]| -> BTreeMap<String, String> {
        members
            .iter()
            .map(|m| (m.uuid.clone(), m.class.clone()))
            .collect()
    };
    ensure!(
        before.len() == after.len()
            && identity(before) == identity(after)
            && identity(after).len() == after.len(),
        "root leaf permutation changes identity or class"
    );
    let mut edits = Vec::new();
    for (old, new) in before.iter().zip(after) {
        if old == new {
            continue;
        }
        ensure!(
            old.class == family && new.class == family,
            "root leaf permutation moves an unrelated family"
        );
        let old_index = main
            .index_of(&old.uuid)
            .context("permuted old leaf absent")?;
        let new_index = main
            .index_of(&new.uuid)
            .context("permuted next leaf absent")?;
        ensure!(
            main.subtree_end(old_index) == old_index + 1
                && main.subtree_end(new_index) == new_index + 1,
            "root leaf permutation includes a subtree"
        );
        let old_record = &main.records[old_index];
        let new_record = &main.records[new_index];
        edits.push((
            old_record.start,
            old_record.end,
            &text[new_record.start..new_record.end],
        ));
    }
    let mut result = Vec::new();
    let mut cursor = 0;
    for (start, end, replacement) in edits {
        ensure!(
            start >= cursor,
            "root leaf permutation has overlapping records"
        );
        result.extend_from_slice(&text[cursor..start]);
        result.extend_from_slice(replacement);
        cursor = end;
    }
    result.extend_from_slice(&text[cursor..]);
    let verified = parse(&result)?;
    ensure!(
        order(&verified)? == (0..verified.classes.len()).collect::<Vec<_>>()
            && scoped_members(&verified, root, owner)? == after,
        "root leaf permutation did not round-trip"
    );
    Ok(result)
}

/// Edit the leaf membership of a retained non-root owner. The caller binds
/// the complete direct children (including unchanged nonleaf siblings) to
/// the source descriptor graph and independently validates every removed
/// and added leaf. The class table is shared by the entire registry.
pub fn transition_owned_leaves(
    text: &[u8],
    root: &str,
    owner: &str,
    before: &[RootMember],
    after: &[RootMember],
    additions: &[RootLeafAddition],
) -> Result<Vec<u8>> {
    ensure!(owner != root, "owned leaf requires a non-root owner");
    transition_scoped_leaves(text, root, owner, before, after, additions)
}

fn scoped_members(main: &SiMain, root: &str, owner: &str) -> Result<Vec<RootMember>> {
    let roots = root_members(main, root)?;
    if owner == root {
        return Ok(roots);
    }
    let index = main.index_of(owner).context("leaf scope owner is absent")?;
    Ok(main.records[index + 1..main.subtree_end(index)]
        .iter()
        .filter(|record| record.parent == owner)
        .map(|record| RootMember {
            uuid: record.uuid.clone(),
            class: main.classes[record.kind].clone(),
        })
        .collect())
}

fn transition_scoped_leaves(
    text: &[u8],
    root: &str,
    owner: &str,
    before: &[RootMember],
    after: &[RootMember],
    additions: &[RootLeafAddition],
) -> Result<Vec<u8>> {
    let original = parse(text)?;
    ensure!(
        order(&original)? == (0..original.classes.len()).collect::<Vec<_>>(),
        "registry class order is not its measured first-use traversal"
    );
    ensure!(
        scoped_members(&original, root, owner)? == before,
        "registry does not match complete old leaf scope membership"
    );
    let previous = before
        .iter()
        .map(|member| (member.uuid.as_str(), member))
        .collect::<BTreeMap<_, _>>();
    let next = after
        .iter()
        .map(|member| (member.uuid.as_str(), member))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        next.len() == after.len()
            && after
                .iter()
                .all(|member| crate::text::is_uuid_text(&member.uuid)
                    && crate::text::is_uuid_text(&member.class)
                    && member.uuid == member.uuid.to_ascii_lowercase()
                    && member.class == member.class.to_ascii_lowercase()),
        "invalid or duplicated effective root identity"
    );
    ensure!(
        before
            .iter()
            .filter(|member| next.contains_key(member.uuid.as_str()))
            .eq(after
                .iter()
                .filter(|member| previous.contains_key(member.uuid.as_str()))),
        "retained root membership changed class or relative order"
    );
    let mut removals = Vec::new();
    for member in before
        .iter()
        .filter(|member| !next.contains_key(member.uuid.as_str()))
    {
        let index = original
            .index_of(&member.uuid)
            .context("removed root member missing")?;
        ensure!(
            original.subtree_end(index) == index + 1,
            "membership removal is not a leaf"
        );
        removals.push(index);
    }
    let added = additions
        .iter()
        .map(|addition| (addition.member.uuid.as_str(), addition))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        added.len() == additions.len()
            && added.len()
                == after
                    .iter()
                    .filter(|member| !previous.contains_key(member.uuid.as_str()))
                    .count(),
        "root leaf addition census differs from membership"
    );
    for addition in additions {
        let member = &addition.member;
        ensure!(
            next.get(member.uuid.as_str()).copied() == Some(member)
                && original.index_of(&member.uuid).is_none(),
            "new root member is not uniquely bound to a new identity"
        );
    }
    if removals.is_empty() && additions.is_empty() {
        return Ok(text.to_vec());
    }

    let extended = append_classes(
        text,
        &additions
            .iter()
            .map(|addition| addition.member.class.as_str())
            .collect::<Vec<_>>(),
    )?;
    let main = parse(&extended)?;
    let mut insertions = Vec::new();
    let mut pending = Vec::new();
    for member in after {
        if let Some(addition) = added.get(member.uuid.as_str()) {
            pending.push(leaf_record(
                owner,
                main.kind_of_class(&member.class)
                    .context("new leaf class absent")?,
                addition,
            ));
        } else if !pending.is_empty() {
            let at = main
                .index_of(&member.uuid)
                .context("retained insertion anchor absent")?;
            insertions.push(Insertion {
                at,
                records: std::mem::take(&mut pending),
            });
        }
    }
    if !pending.is_empty() {
        let parent = main
            .index_of(owner)
            .context("leaf scope owner disappeared")?;
        insertions.push(Insertion {
            at: main.subtree_end(parent),
            records: pending,
        });
    }
    let edited = edit_records(&extended, &main, &insertions, &removals)?;
    let parsed = parse(&edited)?;
    // The preimage was canonical and every newly bound class has a record.
    // Derive the class order from this exact edit, without relaxing the
    // normal canonical_classes check on an external or stale registry.
    let used = used_class_order(&parsed)?;
    let result = remap_classes(&edited, &parsed, &used)?;
    let verified = parse(&result)?;
    ensure!(
        order_from_output(&verified)? && scoped_members(&verified, root, owner)? == after,
        "edited registry did not bind effective leaf scope membership"
    );
    if owner != root {
        ensure!(
            root_members(&original, root)? == root_members(&verified, root)?,
            "owned leaf edit changed root membership"
        );
    }
    for addition in additions {
        let index = verified
            .index_of(&addition.member.uuid)
            .context("new leaf missing after remap")?;
        ensure!(
            verified.records[index].name == addition.name
                && verified.subtree_end(index) == index + 1,
            "new leaf descriptor record did not round-trip"
        );
    }
    Ok(result)
}

fn order_from_output(main: &SiMain) -> Result<bool> {
    Ok(order(main)? == (0..main.classes.len()).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(classes: &[String], kinds: &[usize]) -> Vec<u8> {
        let root = "a0000000-0000-4000-8000-000000000000";
        let records = kinds.iter().enumerate().map(|(n, kind)| {
            let id = format!("a0000000-0000-4000-8000-{n:012}");
            let owner = if n == 0 { "00000000-0000-0000-0000-000000000000" } else { root };
            format!("{id},{owner},{kind},\"Record{n}\",{{1,1,{{\"ru\",\"A, {{value}} and \"\"quotes\"\"\"}}}},1,0")
        }).collect::<Vec<_>>();
        format!(
            "\u{feff}{{4,\r\n{{{},{}}},\r\n{{{},{}}}\r\n}}",
            classes.len(),
            classes.join(","),
            records.len(),
            records.join(",\r\n")
        )
        .into_bytes()
    }

    fn class(n: usize) -> String {
        format!("b0000000-0000-4000-8000-{n:012}")
    }

    #[test]
    fn a_remap_across_decimal_widths_preserves_every_record_tail() {
        let classes = (0..12).map(class).collect::<Vec<_>>();
        let kinds = [0, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
        let before = row(&classes, &kinds);
        let original = parse(&before).unwrap();
        let after = canonical_classes(&before).unwrap();
        let result = parse(&after).unwrap();
        for (n, (old, new)) in original.records.iter().zip(&result.records).enumerate() {
            assert_eq!(result.classes[new.kind], original.classes[old.kind]);
            assert_eq!(new.kind, n);
            let old_tail = &before[original.kind_spans[n].1..old.end];
            let new_tail = &after[result.kind_spans[n].1..new.end];
            assert_eq!(old_tail, new_tail);
            assert_eq!(old.parent, new.parent);
            assert_eq!(old.uuid, new.uuid);
        }
        assert_eq!(canonical_classes(&after).unwrap(), after);
    }

    #[test]
    fn known_classes_leave_the_complete_source_spelling_untouched() {
        let classes = (0..3).map(class).collect::<Vec<_>>();
        let before = row(&classes, &[0, 1, 2, 1]);
        assert_eq!(
            append_classes(&before, &[classes[1].as_str()]).unwrap(),
            before
        );
        assert_eq!(canonical_classes(&before).unwrap(), before);
    }

    #[test]
    fn removing_last_leaf_class_remaps_retained_records_without_touching_tails() {
        let classes = (0..12).map(class).collect::<Vec<_>>();
        let before = row(&classes, &(0..12).collect::<Vec<_>>());
        let original = parse(&before).unwrap();
        let root = &original.records[0].uuid;
        let members = root_members(&original, root).unwrap();
        let after = transition_root_leaves(&before, root, &members, &members[1..], &[]).unwrap();
        let result = parse(&after).unwrap();
        assert_eq!(result.classes, [&classes[..1], &classes[2..]].concat());
        assert_eq!(result.records.len(), original.records.len() - 1);
        for (n, old_index) in (0..original.records.len()).filter(|i| *i != 1).enumerate() {
            let old = &original.records[old_index];
            let new = &result.records[n];
            assert_eq!(result.classes[new.kind], original.classes[old.kind]);
            assert_eq!(old.uuid, new.uuid);
            assert_eq!(old.parent, new.parent);
            assert_eq!(
                &before[original.kind_spans[old_index].1..old.end],
                &after[result.kind_spans[n].1..new.end]
            );
        }
    }

    fn leaf(n: usize, class_id: String) -> RootLeafAddition {
        RootLeafAddition {
            member: RootMember {
                uuid: format!("c0000000-0000-4000-8000-{n:012}"),
                class: class_id,
            },
            name: format!("Leaf{n}"),
            synonyms: vec![("ru".into(), "A, {value} and \"\"quotes\"\"".into())],
            flags: (0, 0),
        }
    }

    #[test]
    fn owned_leaves_insert_inside_the_owner_subtree_and_remap_global_classes() {
        let base = row(&[class(0)], &[0]);
        let main = parse(&base).unwrap();
        let root = &main.records[0].uuid;
        let owner = leaf(100, class(1));
        let sibling = leaf(101, class(2));
        let roots = vec![owner.member.clone(), sibling.member.clone()];
        let original =
            transition_root_leaves(&base, root, &[], &roots, &[owner.clone(), sibling.clone()])
                .unwrap();
        let nested = leaf(102, class(3));
        let second = leaf(103, class(2));
        let initial_members = vec![nested.member.clone()];
        let middle = transition_owned_leaves(
            &original,
            root,
            &owner.member.uuid,
            &[],
            &initial_members,
            std::slice::from_ref(&nested),
        )
        .unwrap();
        let next_members = vec![second.member.clone(), nested.member.clone()];
        let updated = transition_owned_leaves(
            &middle,
            root,
            &owner.member.uuid,
            &initial_members,
            &next_members,
            std::slice::from_ref(&second),
        )
        .unwrap();
        let parsed = parse(&updated).unwrap();
        assert_eq!(root_members(&parsed, root).unwrap(), roots);
        assert_eq!(
            scoped_members(&parsed, root, &owner.member.uuid).unwrap(),
            next_members
        );
        assert_eq!(parsed.classes, vec![class(0), class(1), class(2), class(3)]);
        assert_eq!(parsed.records.last().unwrap().uuid, sibling.member.uuid);
        assert_eq!(
            transition_owned_leaves(&updated, root, &owner.member.uuid, &next_members, &[], &[])
                .unwrap(),
            original
        );
        assert!(
            transition_owned_leaves(
                &updated,
                root,
                &sibling.member.uuid,
                &next_members,
                &[],
                &[]
            )
            .is_err()
        );
        assert!(transition_root_leaves(&updated, root, &roots, &roots[1..], &[]).is_err());
    }

    #[test]
    fn mixed_first_last_root_classes_and_shared_classes_remain_exact() {
        let classes = (0..12).map(class).collect::<Vec<_>>();
        let before = row(&classes, &(0..12).chain([11]).collect::<Vec<_>>());
        let original = parse(&before).unwrap();
        let root = &original.records[0].uuid;
        let members = root_members(&original, root).unwrap();
        let a = leaf(100, class(15));
        let b = leaf(101, class(11));
        let c = leaf(102, class(16));
        let mut next = vec![a.member.clone(), b.member.clone()];
        // Remove the only member of class 1 and retain a shared class. Add a
        // new class at both ends, including an insertion after a trailing cut.
        next.extend_from_slice(&members[1..members.len() - 1]);
        next.push(c.member.clone());
        let edited = transition_root_leaves(
            &before,
            root,
            &members,
            &next,
            &[c.clone(), a.clone(), b.clone()],
        )
        .unwrap();
        let parsed = parse(&edited).unwrap();
        let mut expected_classes = vec![class(0), class(15), class(11)];
        expected_classes.extend((2..11).map(class));
        expected_classes.push(class(16));
        assert_eq!(parsed.classes, expected_classes);
        assert_eq!(root_members(&parsed, root).unwrap(), next);
        for (index, record) in original.records.iter().enumerate() {
            if let Some(retained) = parsed.index_of(&record.uuid) {
                let new = &parsed.records[retained];
                assert_eq!(parsed.classes[new.kind], original.classes[record.kind]);
                assert_eq!(
                    &before[original.kind_spans[index].1..record.end],
                    &edited[parsed.kind_spans[retained].1..new.end]
                );
            }
        }
        let unchanged = transition_root_leaves(&edited, root, &next, &next, &[]).unwrap();
        assert_eq!(unchanged, edited);
    }

    #[test]
    fn root_leaf_edits_refuse_malformed_preimages_and_unbound_changes() {
        let classes = (0..3).map(class).collect::<Vec<_>>();
        let before = row(&classes, &[0, 1, 2]);
        let original = parse(&before).unwrap();
        let root = &original.records[0].uuid;
        let members = root_members(&original, root).unwrap();
        let a = leaf(100, class(3));
        let mut next = members.clone();
        next.push(a.member.clone());
        assert!(
            transition_root_leaves(
                &before,
                root,
                &members[1..],
                &next,
                std::slice::from_ref(&a)
            )
            .is_err()
        );
        assert!(transition_root_leaves(&before, root, &members, &next, &[]).is_err());
        assert!(
            transition_root_leaves(&before, root, &members, &members, std::slice::from_ref(&a))
                .is_err()
        );
        let reordered = [members[1].clone(), members[0].clone()];
        assert!(transition_root_leaves(&before, root, &members, &reordered, &[]).is_err());
        let mut changed_class = members.clone();
        changed_class[0].class = class(2);
        assert!(transition_root_leaves(&before, root, &members, &changed_class, &[]).is_err());
        let stale = row(&[class(0), class(1), class(2), class(3)], &[0, 1, 2]);
        assert!(transition_root_leaves(&stale, root, &members, &members[1..], &[]).is_err());
        let duplicate = [members[0].clone(), members[0].clone()];
        assert!(transition_root_leaves(&before, root, &members, &duplicate, &[]).is_err());
        // A retained record with descendants cannot be removed by a leaf-only
        // edit. Construct that native depth-first hierarchy explicitly.
        let mut child = leaf(200, class(2));
        child.member.uuid = members[1].uuid.clone();
        let nested = String::from_utf8(before.clone()).unwrap().replace(
            &format!("{},{},2,", members[1].uuid, root),
            &format!("{},{},2,", members[1].uuid, members[0].uuid),
        );
        let only_root_parent = &members[..1];
        assert!(
            transition_root_leaves(nested.as_bytes(), root, only_root_parent, &[], &[]).is_err()
        );
        let mut target = only_root_parent.to_vec();
        target.push(child.member.clone());
        assert!(
            transition_root_leaves(nested.as_bytes(), root, only_root_parent, &target, &[child])
                .is_err()
        );
    }

    #[test]
    fn the_root_alone_survives_first_and_last_leaf_membership() {
        let before = row(&[class(0)], &[0]);
        let parsed = parse(&before).unwrap();
        let root = &parsed.records[0].uuid;
        let first = leaf(100, class(3));
        let second = leaf(101, class(4));
        let members = vec![first.member.clone(), second.member.clone()];
        let added = transition_root_leaves(&before, root, &[], &members, &[first, second]).unwrap();
        assert_eq!(
            parse(&added).unwrap().classes,
            vec![class(0), class(3), class(4)]
        );
        let removed = transition_root_leaves(&added, root, &members, &[], &[]).unwrap();
        assert_eq!(removed, before);
    }

    #[test]
    fn retained_leaf_headers_keep_the_entire_unrelated_registry_and_identity() {
        let base = row(&[class(0)], &[0]);
        let main = parse(&base).unwrap();
        let root = &main.records[0].uuid;
        let a = leaf(100, class(3));
        let b = leaf(101, class(4));
        let membership = vec![a.member.clone(), b.member.clone()];
        let before =
            transition_root_leaves(&base, root, &[], &membership, &[a.clone(), b.clone()]).unwrap();
        let mut renamed = a.clone();
        renamed.name = "RenamedRole".into();
        renamed.synonyms = vec![
            ("ru".into(), "Новое \"\"имя\"\"".into()),
            ("en".into(), "Renamed".into()),
        ];
        let after = edit_root_leaf_headers(&before, root, &[(a.clone(), renamed.clone())]).unwrap();
        let old_main = parse(&before).unwrap();
        let new_main = parse(&after).unwrap();
        assert_eq!(old_main.classes, new_main.classes);
        assert_eq!(root_members(&new_main, root).unwrap(), membership);
        let old_sibling = &old_main.records[old_main.index_of(&b.member.uuid).unwrap()];
        let new_sibling = &new_main.records[new_main.index_of(&b.member.uuid).unwrap()];
        assert_eq!(
            &before[old_sibling.start..old_sibling.end],
            &after[new_sibling.start..new_sibling.end]
        );
        assert_eq!(
            edit_root_leaf_headers(&after, root, &[(renamed.clone(), a.clone())]).unwrap(),
            before
        );
        assert_eq!(
            edit_root_leaf_headers(&after, root, &[(renamed.clone(), renamed.clone())]).unwrap(),
            after
        );
        assert!(edit_root_leaf_headers(&after, root, &[(a.clone(), renamed.clone())]).is_err());
        assert!(edit_root_leaf_headers(&before, root, &[(a.clone(), b.clone())]).is_err());
        assert!(
            edit_root_leaf_headers(&before, root, &[(a.clone(), renamed.clone()), (a, renamed)])
                .is_err()
        );
    }

    #[test]
    fn invalid_or_unproved_class_bindings_refuse_before_reindexing() {
        for (classes, kinds) in [
            (vec![class(0), class(0)], vec![0, 1]),
            (vec![class(0)], vec![0, 1]),
            (vec![class(0), class(1)], vec![0]),
        ] {
            let before = row(&classes, &kinds);
            assert!(append_classes(&before, &[class(2).as_str()]).is_err());
            assert!(canonical_classes(&before).is_err());
        }
        let before = row(&[class(0)], &[0]);
        assert!(append_classes(&before, &["invalid"]).is_err());
        // Retiring a known leaf is not authorization to discard an already
        // unreferenced class elsewhere in the input.
        let stale = row(&[class(0), class(1), class(2)], &[0, 1]);
        let leaf = parse(&stale).unwrap().records[1].uuid.clone();
        assert!(retire_leaf_classes(&stale, &BTreeSet::from([leaf])).is_err());
    }

    #[test]
    fn alternate_spellings_cannot_bind_the_same_class_twice() {
        let canonical = "cf4abeab-37b2-11d4-940f-008048da11f9";
        for alternate in [
            canonical.replace('-', ""),
            format!("urn:uuid:{canonical}"),
            format!("{{{canonical}}}"),
            canonical.to_uppercase(),
        ] {
            let before = row(&[canonical.into(), alternate], &[0, 1]);
            assert!(append_classes(&before, &[]).is_err());
            assert!(canonical_classes(&before).is_err());
        }
    }

    #[test]
    fn additional_classes_require_native_uuid_syntax() {
        let canonical = "cf4abeab-37b2-11d4-940f-008048da11f9";
        let before = row(&[canonical.into()], &[0]);
        for alternate in [
            canonical.replace('-', ""),
            format!("urn:uuid:{canonical}"),
            format!("{{{canonical}}}"),
        ] {
            assert!(append_classes(&before, &[alternate.as_str()]).is_err());
        }
        assert_eq!(
            append_classes(&before, &[&canonical.to_uppercase()]).unwrap(),
            before
        );
    }

    #[test]
    fn oversized_declared_counts_refuse_without_panicking() {
        let identity = class(0);
        for text in [
            format!("{{4,{{{},{identity}}},{{0}}}}", usize::MAX),
            format!("{{4,{{1,{identity}}},{{{}}}}}", usize::MAX),
            format!("{{4,{{1,{identity}}},{{}}}}"),
            "{4,{},{0}}".into(),
        ] {
            let result = std::panic::catch_unwind(|| append_classes(text.as_bytes(), &[]));
            assert!(result.is_ok(), "declared count caused a parser panic");
            assert!(result.unwrap().is_err());
        }
    }
}
