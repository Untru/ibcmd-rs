//! Exact-build admission for the retained EDS descriptor-only publication.
//! This is additional to the normal structural gate and transaction guards;
//! a profile capability must separately be declared from native SQL evidence.

use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict,
    root::export::{
        UnsignedConfigurationFooter, configuration_descriptor_footer, unsigned_configuration_footer,
    },
};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_root_plain},
    schema::external_data_source_layout as layout,
    service_cache::configuration_rows,
};
use sha2::{Digest, Sha256};

use super::{
    model::{RowMeta, RowName, classify_name, hex_lower},
    versions::VersionsRow,
};
use crate::{
    apply_check::{NoteEvidence, ObjectOp, Verdict},
    portable::{dynamic_help::effective, eds_files},
    snapshot::{ConfigurationSnapshot, StoredRow, logical_stored_row},
};

pub(super) struct ScopedAdmission<'a> {
    pub(super) check: &'a Verdict,
    pub(super) staged: &'a [RowMeta],
    pub(super) active: &'a HashMap<(String, i32), RowMeta>,
    pub(super) consumed: &'a HashSet<String>,
}

/// A route hint only. `admit` re-proves the actual raw rows and their graph;
/// human diagnostics and a merely conclusive comparison cannot grant scope.
pub(super) fn candidate(check: &Verdict) -> bool {
    check
        .objects
        .iter()
        .any(|object| object.kind == layout::KIND && object.changes != 0)
        || check.notes.iter().any(|note| {
            matches!(
                &note.evidence,
                NoteEvidence::NativeDimensionFieldRegeneration
                    | NoteEvidence::NativeEdsTableFieldAppend { .. }
                    | NoteEvidence::NativeEdsTableFieldRemoval { .. }
            )
        })
}

fn payload_equal(left: &RowMeta, right: &RowMeta) -> bool {
    left.data_size == right.data_size
        && left.byte_len == right.byte_len
        && left.attributes == right.attributes
        && left.sha256 == right.sha256
}

fn bind_row(row: &StoredRow, meta: &RowMeta) -> Result<()> {
    ensure!(
        row.name.eq_ignore_ascii_case(&meta.name)
            && i32::try_from(row.part)? == meta.part
            && i64::try_from(row.data_size)? == meta.data_size
            && i64::try_from(row.bytes.len())? == meta.byte_len
            && i16::from_le_bytes(u16::try_from(row.attributes)?.to_le_bytes()) == meta.attributes
            && hex_lower(&Sha256::digest(&row.bytes)).eq_ignore_ascii_case(&meta.sha256),
        "exact-build EDS raw descriptor preimage changed"
    );
    Ok(())
}

fn plain(table: &str, rows: &[StoredRow], name: &str) -> Result<Vec<u8>> {
    inflate_complete_row(
        &logical_stored_row(table, rows, name)?
            .with_context(|| format!("missing {table}.{name}"))?,
    )
}

fn root_footer_only(old: &[u8], new: &[u8]) -> Result<bool> {
    let old = parse_row_strict(old)?;
    let new = parse_row_strict(new)?;
    let (Some((before, prior)), Some((after, next))) = (
        configuration_descriptor_footer(&old),
        configuration_descriptor_footer(&new),
    ) else {
        return Ok(false);
    };
    Ok(before == after
        && prior != next
        && unsigned_configuration_footer(prior).is_some()
        && unsigned_configuration_footer(next) == Some(UnsignedConfigurationFooter::Stamped))
}

fn inventory(version: &VersionsRow) -> BTreeSet<String> {
    version
        .entries
        .iter()
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect()
}

fn retained_inventory(entries: &BTreeSet<String>) -> BTreeSet<String> {
    entries
        .iter()
        .filter(|name| {
            ![
                configuration_rows::ROOT,
                configuration_rows::VERSION,
                configuration_rows::VERSIONS,
            ]
            .contains(&name.as_str())
        })
        .cloned()
        .collect()
}

pub(super) fn admit(
    scope: &ScopedAdmission<'_>,
    source: &ConfigurationSnapshot,
    old: &VersionsRow,
    new: &VersionsRow,
) -> Result<()> {
    let check = scope.check;
    ensure!(
        check.is_conclusive()
            && !check.needs_restructuring
            && check.stats.unreadable == 0
            && check.stats.body_files_not_compared == 0
            && check.stats.notes_dropped == 0,
        "existing EDS exact-build scope needs a complete in-place descriptor comparison"
    );
    let old_names = inventory(old);
    let new_names = inventory(new);
    ensure!(
        old_names.len() == old.entries.len()
            && new_names.len() == new.entries.len()
            && new.generation != old.generation
            && retained_inventory(&old_names) == retained_inventory(&new_names)
            && check.stats.removed_files == old_names.difference(&new_names).count()
            && check.stats.added_files == new_names.difference(&old_names).count(),
        "existing EDS exact-build scope changed the retained inventory or reused generation"
    );
    if let Some(deleted) =
        logical_stored_row("ConfigSave", &source.staged, configuration_rows::DELETED)?
    {
        let bytes = inflate_complete_row(&deleted)?;
        ensure!(
            ibcmd_module_blob::parse_deleted_plain(&bytes)?.is_empty(),
            "existing EDS exact-build scope has unmeasured deletions"
        );
        ensure!(
            scope.consumed.contains(configuration_rows::DELETED),
            "EDS deletion marker was not consumed"
        );
    }
    let effective = effective(&source.active, &source.staged);
    let expected = eds_files::exact_scope_rows(&source.active, &effective, old, new)?;
    let before_root = plain("Config", &source.active, configuration_rows::ROOT)?;
    let effective_root = plain("Config", &effective, configuration_rows::ROOT)?;
    ensure!(
        before_root == effective_root
            && plain("Config", &source.active, configuration_rows::VERSION)?
                == plain("Config", &effective, configuration_rows::VERSION)?,
        "existing EDS exact-build scope changed a root or version service"
    );
    let configuration = parse_root_plain(&before_root)?.configuration_uuid;
    let mut changed = BTreeSet::new();
    let mut footer_refresh = false;
    let mut examined = BTreeSet::new();
    // Bind the selected physical rows to the source metadata inventory as
    // well as to the executor's complete named-row transaction guards.
    let staged_by_key: HashMap<_, _> = scope.staged.iter().map(|row| (row.key(), row)).collect();
    ensure!(
        staged_by_key.len() == scope.staged.len(),
        "duplicate exact-build EDS stage metadata"
    );
    for row in &source.staged {
        let key = (row.name.to_ascii_lowercase(), i32::try_from(row.part)?);
        bind_row(
            row,
            staged_by_key
                .get(&key)
                .context("selected EDS stage missing metadata")?,
        )?;
    }
    for row in &source.active {
        let key = (row.name.to_ascii_lowercase(), i32::try_from(row.part)?);
        if let Some(meta) = scope.active.get(&key) {
            bind_row(row, meta)?;
        }
    }
    for row in scope.staged {
        let name = row.name.to_ascii_lowercase();
        if name == configuration_rows::DELETED {
            ensure!(
                scope.consumed.contains(configuration_rows::DELETED)
                    && logical_stored_row(
                        "ConfigSave",
                        &source.staged,
                        configuration_rows::DELETED
                    )?
                    .is_some(),
                "EDS deletion preimage is not bound"
            );
            continue;
        }
        let previous = scope
            .active
            .get(&row.key())
            .context("EDS stage row has no retained physical preimage")?;
        ensure!(
            previous.attributes == row.attributes,
            "existing EDS stage changes attributes"
        );
        if payload_equal(previous, row) {
            continue;
        }
        match classify_name(&name) {
            RowName::Service(_)
                if name == configuration_rows::VERSIONS
                    || name == configuration_rows::ROOT
                    || name == configuration_rows::VERSION => {}
            RowName::Descriptor(id) => {
                if !examined.insert(name.clone()) {
                    continue;
                }
                let before = plain("Config", &source.active, id)?;
                let after = plain("ConfigSave", &source.staged, id)?;
                if before == after {
                    continue;
                }
                if expected.contains(id) {
                    changed.insert(name);
                } else if id == configuration && root_footer_only(&before, &after)? {
                    footer_refresh = true;
                } else if parse_row_strict(&before)? != parse_row_strict(&after)? {
                    anyhow::bail!("existing EDS stage changes an unrelated descriptor {id}");
                }
            }
            _ => anyhow::bail!("existing EDS stage changes an unmeasured body or service: {name}"),
        }
    }
    ensure!(
        changed == expected && check.stats.format_upgrades == usize::from(footer_refresh),
        "EDS raw stage does not match the exact measured descriptor transition"
    );
    ensure!(
        check
            .objects
            .iter()
            .filter(|object| object.changes != 0)
            .all(|object| object.op == ObjectOp::Changed
                && object.class.is_none()
                && expected.contains(&object.file_name.to_ascii_lowercase())),
        "EDS semantic comparison includes an unmeasured changed object"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        apply_check::{Note, ObjectChange},
        portable::eds_files::tests::{append_test_table_field, fixture, regenerate_hidden, row},
    };
    use ibcmd_restructure::{
        brace::{Brace, serialize_row},
        descriptor::MetadataHeaderLayout as Header,
        names::deflate,
    };
    use uuid::Uuid;

    fn meta(row: &StoredRow) -> RowMeta {
        RowMeta {
            name: row.name.clone(),
            part: row.part.try_into().unwrap(),
            data_size: row.data_size.try_into().unwrap(),
            byte_len: row.bytes.len().try_into().unwrap(),
            attributes: row.attributes.try_into().unwrap(),
            creation: String::new(),
            modified: String::new(),
            sha256: hex_lower(&Sha256::digest(&row.bytes)),
        }
    }

    fn set_root_comment(row: &mut StoredRow) {
        let mut tree = parse_row_strict(&inflate_complete_row(&row.bytes).unwrap()).unwrap();
        let mut header = &mut tree;
        for slot in layout::HEADER_PATH {
            header = &mut header.as_list_mut().unwrap()[slot];
        }
        header.as_list_mut().unwrap()[Header::COMMENT] = Brace::str("Measured root comment");
        row.bytes = deflate(&serialize_row(&tree)).unwrap();
        row.data_size = row.bytes.len() as u64;
    }

    #[test]
    fn exact_eds_scope_binds_hidden_identity_and_comment_to_complete_raw_stage() {
        let (active, root, dim) = fixture();
        let old = VersionsRow {
            generation: Uuid::new_v4(),
            count: active.len() + 1,
            entries: active
                .iter()
                .map(|r| (r.name.clone(), Uuid::new_v4()))
                .collect(),
        };
        let mut new = old.clone();
        new.generation = Uuid::new_v4();
        let (changed_table, new_field) = append_test_table_field(&active, &root);
        let table_id = changed_table.name.clone();
        for (name, value) in &mut new.entries {
            if name == &root || name == &dim || name == &table_id {
                *value = Uuid::new_v4();
            }
        }
        let mut changed_root = active.iter().find(|r| r.name == root).unwrap().clone();
        set_root_comment(&mut changed_root);
        let mut changed_dim = active.iter().find(|r| r.name == dim).unwrap().clone();
        regenerate_hidden(&mut changed_dim);
        let staged = vec![
            changed_root,
            changed_dim,
            changed_table,
            row(configuration_rows::DELETED, deflate(b"0").unwrap()),
        ];
        let mut check = Verdict::new("rows");
        check.objects.push(ObjectChange {
            object: String::new(),
            id: root.clone(),
            file_name: root.clone(),
            kind: layout::KIND.into(),
            op: ObjectOp::Changed,
            class: None,
            changes: 1,
        });
        check.push_note(Note {
            object: String::new(),
            file_name: dim.clone(),
            property: String::new(),
            change: String::new(),
            evidence: NoteEvidence::NativeDimensionFieldRegeneration,
        });
        check.push_note(Note {
            object: String::new(),
            file_name: table_id,
            property: String::new(),
            change: String::new(),
            evidence: NoteEvidence::NativeEdsTableFieldAppend {
                fields: vec![new_field],
            },
        });
        assert!(candidate(&check));
        let mut source = ConfigurationSnapshot {
            active,
            staged,
            params: Vec::new(),
            files: Vec::new(),
            published_schema: Vec::new(),
            schema_storage: Vec::new(),
        };
        let old_metas: HashMap<_, _> = source
            .active
            .iter()
            .map(|r| {
                let m = meta(r);
                (m.key(), m)
            })
            .collect();
        let consumed = HashSet::from([configuration_rows::DELETED.into()]);
        let stage_metas = source.staged.iter().map(meta).collect::<Vec<_>>();
        let scope = ScopedAdmission {
            check: &check,
            staged: &stage_metas,
            active: &old_metas,
            consumed: &consumed,
        };
        admit(&scope, &source, &old, &new).unwrap();

        let mut stale = stage_metas.clone();
        stale[0].sha256.clear();
        assert!(
            admit(
                &ScopedAdmission {
                    staged: &stale,
                    ..scope
                },
                &source,
                &old,
                &new
            )
            .is_err()
        );
        assert!(
            admit(
                &ScopedAdmission {
                    consumed: &HashSet::new(),
                    ..scope
                },
                &source,
                &old,
                &new
            )
            .is_err()
        );
        let root_service = source
            .active
            .iter()
            .find(|r| r.name == configuration_rows::ROOT)
            .unwrap();
        let config = parse_root_plain(&inflate_complete_row(&root_service.bytes).unwrap())
            .unwrap()
            .configuration_uuid;
        let unrelated = source
            .active
            .iter()
            .find(|r| r.name == config)
            .unwrap()
            .clone();
        let mut wrong = unrelated.clone();
        wrong.bytes = deflate(b"{unexpected}").unwrap();
        wrong.data_size = wrong.bytes.len() as u64;
        source.staged.push(wrong);
        let drifted = source.staged.iter().map(meta).collect::<Vec<_>>();
        assert!(
            admit(
                &ScopedAdmission {
                    staged: &drifted,
                    ..scope
                },
                &source,
                &old,
                &new
            )
            .is_err()
        );
    }

    #[test]
    fn exact_scope_route_hint_is_machine_readable_not_diagnostic_text() {
        let mut check = Verdict::new("rows");
        check.push_note(Note {
            object: String::new(),
            file_name: String::new(),
            property: String::new(),
            change: String::from(
                "only the native-generated DimensionTable hidden field identities changed",
            ),
            evidence: NoteEvidence::Other,
        });
        assert!(!candidate(&check));
        check.notes[0].evidence = NoteEvidence::NativeDimensionFieldRegeneration;
        assert!(candidate(&check));
    }
}
