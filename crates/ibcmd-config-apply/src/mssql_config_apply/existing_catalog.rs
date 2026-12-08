//! The independently evidenced exact-1529 existing-configuration subset.
//! This is an admission proof, not a second planner or executor.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, ensure};
use ibcmd_restructure::service_cache::CATALOG_KIND;
use sha2::{Digest, Sha256};

use crate::apply_check::{ChangeOp, NoteEvidence, ObjectOp, Verdict, s1};

use super::model::{RowMeta, RowName, classify_name, hex_upper};
use super::sqlgen::{replaced_source_local, staged_source_local};

const CATALOG_COMMENT_PATH: [&str; 2] = ["Properties", "Comment"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExistingCatalog {
    Comment,
    AddOwnAttributes,
}

pub(super) fn has_changed_catalog(check: &Verdict) -> bool {
    check
        .objects
        .iter()
        .any(|object| object.kind == CATALOG_KIND && object.op == ObjectOp::Changed)
}

/// SQL Server hashes an nvarchar value as UTF-16 LE. Sort the digests in
/// binary order so this binds every original row without a SQL clause per row.
fn inventory_hash(rows: &[RowMeta]) -> String {
    let mut hashes = rows
        .iter()
        .map(|row| {
            let name_bytes = row.name.encode_utf16().count() * 2;
            let text = format!(
                "{name_bytes}:{}|{}|{}|{}|{}|{}|{}|{}",
                row.name,
                row.part,
                row.data_size,
                row.byte_len,
                row.attributes,
                row.creation,
                row.modified,
                row.sha256.to_ascii_uppercase()
            );
            let bytes = text
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            Sha256::digest(bytes)
        })
        .collect::<Vec<_>>();
    hashes.sort_unstable();
    let mut digest = Sha256::new();
    for hash in hashes {
        let ascii_hex = hex_upper(&hash);
        digest.update(
            ascii_hex
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        );
    }
    hex_upper(&digest.finalize())
}

pub(super) fn preimage_guard(staged: &[RowMeta], active: &[RowMeta]) -> String {
    let mut sql = String::new();
    for (table, source, rows) in [
        ("ConfigSave", staged_source_local(), staged),
        ("Config", replaced_source_local(), active),
    ] {
        let expected = inventory_hash(rows);
        sql.push_str(&format!(
            concat!(
                "IF (SELECT HASHBYTES('SHA2_256', COALESCE(STRING_AGG(CONVERT(nvarchar(max), t.digest), N'') ",
                "WITHIN GROUP (ORDER BY t.digest COLLATE Latin1_General_100_BIN2), N'')) FROM ",
                "(SELECT CONVERT(nvarchar(64), HASHBYTES('SHA2_256', CONCAT(",
                "CONVERT(nvarchar(max), DATALENGTH(CONVERT(nvarchar(max), s.FileName))), N':', s.FileName, N'|', ",
                "s.PartNo, N'|', CONVERT(bigint, s.DataSize), N'|', DATALENGTH(s.BinaryData), N'|', ",
                "CONVERT(int, s.Attributes), N'|', CONVERT(varchar(27), s.Creation, 121), N'|', ",
                "CONVERT(varchar(27), s.Modified, 121), N'|', ",
                "CONVERT(nvarchar(64), HASHBYTES('SHA2_256', s.BinaryData), 2))), 2) AS digest ",
                "FROM {source}) t) <> 0x{expected} ",
                "THROW 57209, 'Exact Catalog {table} preimage changed', 1;\n",
            ),
            source = source,
            expected = expected,
            table = table,
        ));
    }
    sql.push_str(concat!(
        "IF OBJECT_ID(N'dbo._ExtensionsInfo', N'U') IS NOT NULL\n",
        "EXEC sys.sp_executesql N'IF EXISTS (SELECT 1 FROM dbo._ExtensionsInfo WITH (TABLOCKX, HOLDLOCK)) ",
        "THROW 57209, ''An extension appeared before Catalog publication'', 1;';\n",
        "IF OBJECT_ID(N'dbo._ConfigChngR', N'U') IS NOT NULL ",
        "OR OBJECT_ID(N'dbo._ConfigChngR_ExtProps', N'U') IS NOT NULL ",
        "THROW 57209, 'Registration relations appeared before Catalog publication', 1;\n",
    ));
    sql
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
            object.kind == CATALOG_KIND && object.op == ObjectOp::Changed && object.changes != 0
        }),
        "exact 1529 existing apply is evidenced only for changed Catalog descriptors"
    );
    let classification = s1::classify(check);
    ensure!(
        classification.refusals.is_empty()
            && classification.operations.iter().all(|operation| {
                matches!(operation, s1::S1Operation::AddAttribute { object, .. } if object.kind == CATALOG_KIND)
            }),
        "exact 1529 structural apply is evidenced only for additive own Catalog attributes"
    );
    let mut comment_rows = HashSet::new();
    for note in &check.notes {
        match &note.evidence {
            NoteEvidence::RootRestamped => {}
            NoteEvidence::Descriptor { kind, path, op }
                if kind == CATALOG_KIND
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
    let additions = classification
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
            .all(|row| comment_rows.contains(row) || additions.contains(row)),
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
    Ok(if additions.is_empty() {
        ExistingCatalog::Comment
    } else {
        ExistingCatalog::AddOwnAttributes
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
    fn exact_1529_inventory_hash_covers_headers_and_is_independent_of_row_order() {
        let (_, mut rows, _) = sample();
        let mut unchanged = rows[0].clone();
        unchanged.name = "version".into();
        rows.push(unchanged);
        let original = inventory_hash(&rows);
        rows.reverse();
        assert_eq!(inventory_hash(&rows), original);
        rows[0].attributes += 1;
        assert_ne!(inventory_hash(&rows), original);
        rows[0].attributes -= 1;
        rows[0].modified = "2026-12-08 20:00:00".into();
        assert_ne!(inventory_hash(&rows), original);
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
    fn exact_1529_scope_consumes_only_typed_additive_own_fields() {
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
            ExistingCatalog::AddOwnAttributes
        );
        check.reasons[0].op = Some(ChangeOp::Removed);
        assert!(admit(&check, &staged, &active, &HashSet::new()).is_err());
    }
}
