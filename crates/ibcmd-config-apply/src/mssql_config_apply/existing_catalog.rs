//! The independently evidenced exact-1529 existing-configuration subset.
//! This is an admission proof, not a second planner or executor.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, ensure};
use ibcmd_restructure::service_cache::{CATALOG_KIND, DOCUMENT_KIND, EXCHANGE_PLAN_KIND};

use crate::apply_check::{ChangeOp, NoteEvidence, ObjectOp, RuleId, Verdict, s1};

use super::model::{RowMeta, RowName, classify_name};

const CATALOG_COMMENT_PATH: [&str; 2] = ["Properties", "Comment"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExistingCatalog {
    Comment,
    OwnAttributes { removes: bool },
}

/// Require a complete semantic check and matching raw inventory. Harmless
/// according to the general structural check is not sufficient evidence that
/// this exact-build publication has been measured.
pub(super) fn admit(
    check: &Verdict,
    staged: &[RowMeta],
    active: &HashMap<(String, i32), RowMeta>,
    consumed: &HashSet<String>,
) -> Result<ExistingCatalog> {
    ensure!(
        !check.incomplete
            && check.stats.unreadable == 0
            && check.stats.body_files_not_compared == 0
            && check.stats.notes_dropped == 0
            && check.stats.format_upgrades == 0
            && check.stats.added_files == 0
            && check.stats.removed_files == 0
            && !check.objects.is_empty(),
        "exact 1529 existing Catalog apply requires a complete in-place descriptor comparison"
    );
    ensure!(
        check.objects.iter().all(|object| {
            [CATALOG_KIND, DOCUMENT_KIND, EXCHANGE_PLAN_KIND].contains(&object.kind.as_str())
                && object.op == ObjectOp::Changed
                && object.changes != 0
        }),
        "exact 1529 existing apply requires represented retained reference-owner descriptors"
    );
    let classification = s1::classify(check);
    let removes = classification
        .operations
        .iter()
        .any(|operation| matches!(operation, s1::S1Operation::DeleteAttribute { .. }));
    ensure!(
        classification.refusals.iter().all(|refusal| removes && refusal.rule == RuleId::DeletedRowNotEmpty)
            && classification.operations.iter().all(|operation| {
                matches!(operation, s1::S1Operation::AddAttribute { object, .. } | s1::S1Operation::DeleteAttribute { object, .. } if [CATALOG_KIND,DOCUMENT_KIND,EXCHANGE_PLAN_KIND].contains(&object.kind.as_str())
                    && check.objects.iter().any(|descriptor| descriptor.kind==object.kind && descriptor.file_name.eq_ignore_ascii_case(&object.row)))
            }),
        "exact 1529 structural apply requires own reference-owner field membership operations"
    );
    let mut comment_rows = HashSet::new();
    for note in &check.notes {
        match &note.evidence {
            NoteEvidence::RootRestamped => {}
            NoteEvidence::Descriptor { kind, path, op }
                if kind == CATALOG_KIND
                    && check.objects.iter().any(|object| {
                        object.kind == CATALOG_KIND
                            && object.file_name.eq_ignore_ascii_case(&note.file_name)
                    })
                    && path.iter().all(|segment| segment.label.is_none())
                    && path
                        .iter()
                        .map(|segment| segment.name.as_str())
                        .eq(CATALOG_COMMENT_PATH)
                    && matches!(op, ChangeOp::Modified { .. }) =>
            {
                comment_rows.insert(note.file_name.to_ascii_lowercase());
            }
            _ => anyhow::bail!(
                "exact 1529 harmless change outside the measured Catalog Comment transition"
            ),
        }
    }
    let own_attributes = classification
        .operations
        .iter()
        .map(|operation| operation.object().row.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    let changed = check
        .objects
        .iter()
        .map(|object| object.file_name.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    ensure!(
        changed
            .iter()
            .all(|row| comment_rows.contains(row) || own_attributes.contains(row)),
        "exact 1529 Catalog change has no measured operation"
    );
    let mut raw_changed = HashSet::new();
    for row in staged {
        if consumed.contains(&row.name.to_ascii_lowercase()) {
            continue;
        }
        let prior = active.get(&row.key()).ok_or_else(|| {
            anyhow::anyhow!("exact 1529 staged row has no active preimage: {}", row.name)
        })?;
        if prior.sha256 == row.sha256
            && prior.data_size == row.data_size
            && prior.attributes == row.attributes
        {
            continue;
        }
        ensure!(
            row.part == 0,
            "exact 1529 changed multipart row is unmeasured"
        );
        match classify_name(&row.name) {
            RowName::Service(_) => {}
            RowName::Descriptor(id) if changed.contains(&id.to_ascii_lowercase()) => {
                raw_changed.insert(id.to_ascii_lowercase());
            }
            _ => anyhow::bail!(
                "exact 1529 changed row has no measured Catalog preimage: {}",
                row.name
            ),
        }
    }
    ensure!(
        raw_changed == changed,
        "exact 1529 semantic Catalog comparison does not match the raw stage"
    );
    Ok(if own_attributes.is_empty() {
        ExistingCatalog::Comment
    } else {
        ExistingCatalog::OwnAttributes { removes }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply_check::{Note, ObjectChange, Reason, ReasonClass, RuleId, Seg};
    use uuid::Uuid;

    fn sample() -> (Verdict, Vec<RowMeta>, HashMap<(String, i32), RowMeta>) {
        let id = Uuid::from_u128(10).to_string();
        let row = RowMeta {
            name: id.clone(),
            part: 0,
            data_size: 10,
            byte_len: 10,
            attributes: 0,
            creation: String::new(),
            modified: String::new(),
            sha256: "old".into(),
        };
        let active = HashMap::from([(row.key(), row.clone())]);
        let staged = vec![RowMeta {
            sha256: "new".into(),
            ..row
        }];
        let mut check = Verdict::new("rows");
        check.objects.push(ObjectChange {
            object: "a Catalog".into(),
            id: id.clone(),
            file_name: id.clone(),
            kind: CATALOG_KIND.into(),
            op: ObjectOp::Changed,
            class: None,
            changes: 1,
        });
        check.push_note(Note {
            object: "human text is deliberately unrelated".into(),
            file_name: id,
            property: "not a policy input".into(),
            change: String::new(),
            evidence: NoteEvidence::Descriptor {
                kind: CATALOG_KIND.into(),
                path: CATALOG_COMMENT_PATH
                    .iter()
                    .map(|name| Seg {
                        name: (*name).into(),
                        label: None,
                    })
                    .collect(),
                op: ChangeOp::Modified {
                    old: String::new(),
                    new: "new".into(),
                },
            },
        });
        (check, staged, active)
    }

    #[test]
    fn exact_1529_catalog_comment_requires_typed_note_and_bound_raw_stage() {
        let (check, staged, active) = sample();
        assert_eq!(
            admit(&check, &staged, &active, &HashSet::new()).unwrap(),
            ExistingCatalog::Comment
        );
        for altered in [0, 1, 2, 3, 4] {
            let mut check = check.clone();
            let mut staged = staged.clone();
            match altered {
                0 => check.notes[0].evidence = NoteEvidence::Other,
                1 => check.stats.notes_dropped = 1,
                2 => check.objects[0].kind = "Document".into(),
                3 => staged[0].sha256 = "old".into(),
                _ => staged.push(RowMeta {
                    name: format!("{}.0", staged[0].name),
                    ..staged[0].clone()
                }),
            }
            assert!(admit(&check, &staged, &active, &HashSet::new()).is_err());
        }
    }

    #[test]
    fn exact_1529_scope_consumes_only_typed_own_field_membership() {
        let (mut check, staged, active) = sample();
        let object = &mut check.objects[0];
        object.object = "Catalog.Existing".into();
        object.class = Some(ReasonClass::Structure);
        check.notes.clear();
        check.push_reason(Reason {
            class: ReasonClass::Structure,
            object: "Catalog.Existing".into(),
            file_name: staged[0].name.clone(),
            kind: CATALOG_KIND.into(),
            rule: RuleId::ColumnAddedOrDropped,
            path: vec![
                Seg {
                    name: "ChildObjects".into(),
                    label: None,
                },
                Seg {
                    name: "Attribute".into(),
                    label: Some("NewAttribute".into()),
                },
            ],
            op: Some(ChangeOp::Added),
            ..Reason::default()
        });
        assert_eq!(
            admit(&check, &staged, &active, &HashSet::new()).unwrap(),
            ExistingCatalog::OwnAttributes { removes: false }
        );
        check.reasons[0].op = Some(ChangeOp::Removed);
        check.push_reason(Reason {
            class: ReasonClass::Unknown,
            rule: RuleId::DeletedRowNotEmpty,
            object: "deleted".into(),
            file_name: "deleted".into(),
            ..Reason::default()
        });
        assert_eq!(
            admit(&check, &staged, &active, &HashSet::new()).unwrap(),
            ExistingCatalog::OwnAttributes { removes: true }
        );
        check.reasons[0].op = Some(ChangeOp::Added);
        assert!(admit(&check, &staged, &active, &HashSet::new()).is_err());
        check.reasons[0].op = Some(ChangeOp::Removed);
        check.reasons[0].path.push(Seg {
            name: "Type".into(),
            label: None,
        });
        assert!(admit(&check, &staged, &active, &HashSet::new()).is_err());
    }
}
