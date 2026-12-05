//! Small, independently generated two-catalog native allocation history.

use super::*;
use ibcmd_restructure_engine::restructure::{
    names::{DbNames, NameEntry},
    plan::{Inputs, NameAllocation, Plan, PlanOptions, StagedImage, plan as incremental},
};

fn stage(fields: [Vec<u128>; 2]) -> BootstrapInput {
    let mut input = member_source_input(
        BootstrapProfile::Platform85,
        false,
        Some(2),
        false,
        MemberSource {
            catalog_fields: fields,
            ..Default::default()
        },
    );
    // Dense, nil-identity system prefix; no application names in the empty base.
    let names = DbNames {
        max: 52,
        entries: (1..=52)
            .map(|number| NameEntry {
                uuid: Uuid::nil().to_string(),
                kind: format!("System{number}"),
                number,
            })
            .collect(),
    };
    input
        .params
        .insert("DBNames".into(), names.to_row().unwrap());
    input
}

fn image(old: &BootstrapInput, new: &BootstrapInput) -> StagedImage {
    let descriptors = |rows: &BTreeMap<String, Vec<u8>>| {
        rows.iter()
            .filter(|(name, _)| Uuid::parse_str(name).is_ok())
            .map(|(name, bytes)| (name.clone(), bytes.clone()))
            .collect()
    };
    StagedImage {
        old_files: old.staged_rows.keys().cloned().collect(),
        new_files: new.staged_rows.keys().cloned().collect(),
        old_descriptors: descriptors(&old.staged_rows),
        new_descriptors: descriptors(&new.staged_rows),
        ..Default::default()
    }
}

fn advance(input: &Inputs, policy: NameAllocation) -> Plan {
    incremental(
        input,
        &PlanOptions {
            name_allocation: policy,
            ..Default::default()
        },
    )
    .unwrap()
}

fn inputs(old: &BootstrapInput, new: &BootstrapInput) -> Inputs {
    let initial = plan(old, &options()).unwrap();
    Inputs {
        schema: initial.schema.to_text(),
        main_names: initial.names.to_row().unwrap(),
        cache_rows: initial
            .params
            .into_iter()
            .filter(|row| row.name.ends_with(".si") || row.name == "siVersions")
            .map(|row| (row.name, row.bytes))
            .collect(),
        root_row: old.staged_rows["root"].clone(),
        staged: image(old, new),
        ..Default::default()
    }
}

fn published(
    input: &Inputs,
    result: &Plan,
    active: &BootstrapInput,
    staged: &BootstrapInput,
) -> Inputs {
    let mut next = input.clone();
    next.schema = result.new_schema.clone();
    next.main_names = result.new_names_row.clone();
    for cache in &result.caches {
        let row = next
            .cache_rows
            .iter_mut()
            .find(|row| row.0 == cache.row_name)
            .unwrap();
        row.1 = cache.row.clone();
    }
    next.root_row = active.staged_rows["root"].clone();
    next.staged = image(active, staged);
    next
}

fn only_addition(result: &Plan, number: u64, maximum: u64) -> DbNames {
    let additions = result.additions().collect::<Vec<_>>();
    assert_eq!(additions.len(), 1);
    assert_eq!(additions[0].number, number);
    let names = DbNames::parse(&result.new_names_text).unwrap();
    assert_eq!(names.max, maximum);
    assert_eq!(names.entries.last().unwrap().number, number);
    let schema =
        ibcmd_restructure_engine::restructure::schema::DbSchema::parse(&result.new_schema).unwrap();
    let fields = schema
        .named(&result.objects[0].object)
        .unwrap()
        .fields()
        .unwrap();
    assert!(
        fields
            .iter()
            .any(|field| field.name == format!("Fld{number}"))
    );
    names
}

#[test]
fn exact_1529_uses_the_reserved_catalog_slots_before_advancing_the_header() {
    let old = stage([vec![], vec![]]);
    let new = stage([vec![], vec![1001]]);
    let input = inputs(&old, &new);
    let legacy = advance(&input, NameAllocation::AppendOnly);
    assert_eq!(legacy.additions().next().unwrap().number, 58);
    assert!(legacy.vacant_field_numbers.is_empty());
    let exact = advance(&input, NameAllocation::Platform85_1529);
    assert_eq!(exact.additions().next().unwrap().number, 55);
    assert_eq!(
        exact.vacant_field_numbers,
        std::collections::BTreeSet::from([55])
    );
    assert!(
        exact
            .require_vacant_field_columns([("unrelated", "_Fld55RRef")])
            .is_err()
    );
    assert!(
        exact
            .require_vacant_field_columns([("unrelated", "_Fld550RRef"), ("another", "_Fld5_TYPE")])
            .is_ok()
    );
    assert!(exact.phase_sql("@now").unwrap().contains("sys.columns"));
    assert!(exact.statements().iter().any(|statement| statement.phase
        == ibcmd_restructure_engine::restructure::plan::Phase::Guard
        && statement.sql.contains("sys.columns")));
    let names = DbNames::parse(&exact.new_names_text).unwrap();
    assert_eq!(names.max, 57);
    let field = names.entries.last().unwrap();
    assert_eq!(field.uuid, Uuid::from_u128(1001).to_string());
    assert_eq!(field.number, 55);

    let second = stage([vec![], vec![1001, 1002]]);
    let input = published(&input, &exact, &new, &second);
    let result = advance(&input, NameAllocation::Platform85_1529);
    only_addition(&result, 56, 57);

    let first_other_owner = stage([vec![1003], vec![1001, 1002]]);
    let input = published(&input, &result, &second, &first_other_owner);
    let result = advance(&input, NameAllocation::Platform85_1529);
    only_addition(&result, 58, 58);

    // Native retains the deleted entry during the removal. Its next apply
    // allocates a new name before cleaning the now-historical ledger entry.
    let removed = stage([vec![1003], vec![1002]]);
    let mut input = published(&input, &result, &first_other_owner, &removed);
    let prior = DbNames::parse_row(&input.main_names).unwrap();
    input.staged.deleted = Some(
        ibcmd_restructure_engine::restructure::names::deflate(
            format!("\u{feff}1,\"{}\",1", Uuid::from_u128(1001)).as_bytes(),
        )
        .unwrap(),
    );
    let result = advance(&input, NameAllocation::Platform85_1529);
    assert_eq!(DbNames::parse(&result.new_names_text).unwrap(), prior);
    assert!(result.vacant_field_numbers.is_empty());
    assert_eq!(result.objects[0].removals.len(), 1);
    assert_eq!(result.objects[0].removals[0].number, 55);
    let owner = format!("_{}", result.objects[0].object);
    assert_eq!(result.retiring_field_owners.get(&55), Some(&owner));
    assert!(
        result
            .require_vacant_field_columns([(owner.as_str(), "_Fld55")])
            .is_ok()
    );
    assert!(
        result
            .require_vacant_field_columns([("unrelated", "_Fld55")])
            .is_err()
    );
    let old_table = result
        .tables()
        .find(|table| table.table.name == owner)
        .unwrap();
    let retired_column = old_table
        .old_columns
        .iter()
        .find(|column| column.name.eq_ignore_ascii_case("_Fld55"))
        .unwrap();
    let expected_signature_prefix = format!("{}|", retired_column.name);
    let phase_sql = result.phase_sql("@now").unwrap();
    let source_assertion = phase_sql.find("source columns of retiring owner").unwrap();
    assert!(
        source_assertion
            < phase_sql
                .find("-- restructure: the new generation")
                .unwrap()
    );
    assert!(phase_sql[..source_assertion].contains(&expected_signature_prefix));
    assert!(phase_sql[..source_assertion].contains("c.is_identity, N'|', c.is_computed"));
    let statements = result.statements();
    let guard = statements
        .iter()
        .find(|statement| {
            statement.phase == ibcmd_restructure_engine::restructure::plan::Phase::Guard
                && statement.label.contains("source columns of retiring owner")
        })
        .unwrap();
    assert!(guard.sql.contains(&expected_signature_prefix));
    assert!(guard.sql.contains("c.is_identity, N'|', c.is_computed"));
    assert!(
        guard
            .sql
            .contains("ORDER BY c.name COLLATE Latin1_General_100_BIN2")
    );
    let second_retirement = stage([vec![1003], vec![]]);
    let mut more = published(&input, &result, &removed, &second_retirement);
    more.staged.deleted = Some(
        ibcmd_restructure_engine::restructure::names::deflate(
            format!("\u{feff}1,\"{}\",1", Uuid::from_u128(1002)).as_bytes(),
        )
        .unwrap(),
    );
    let more = advance(&more, NameAllocation::Platform85_1529);
    assert_eq!(
        more.vacant_field_numbers,
        std::collections::BTreeSet::from([55])
    );
    assert!(
        more.require_vacant_field_columns([(owner.as_str(), "_Fld55")])
            .is_err()
    );
    assert!(
        more.require_vacant_field_columns([("unrelated", "_Fld56")])
            .is_err()
    );
    let third = stage([vec![1003], vec![1002, 1004]]);
    let input = published(&input, &result, &removed, &third);
    let result = advance(&input, NameAllocation::Platform85_1529);
    let names = only_addition(&result, 59, 59);
    assert_eq!(
        result.vacant_field_numbers,
        std::collections::BTreeSet::from([55, 59])
    );
    for column in ["_FLD55", "_fld55_type", "_Fld59RRef"] {
        assert!(
            result
                .require_vacant_field_columns([("unrelated", column)])
                .is_err()
        );
    }
    // A removal of the highest allocation followed by reuse of a lower
    // vacant number would also evict the highest historical entry. This
    // would produce unmeasured trailing slack under the retained header.
    // It must not publish a ledger the next exact-profile apply cannot read.
    let retire_maximum = stage([vec![1003], vec![1002]]);
    let mut tail = published(&input, &result, &third, &retire_maximum);
    tail.staged.deleted = Some(
        ibcmd_restructure_engine::restructure::names::deflate(
            format!("\u{feff}1,\"{}\",1", Uuid::from_u128(1004)).as_bytes(),
        )
        .unwrap(),
    );
    let retired_tail = advance(&tail, NameAllocation::Platform85_1529);
    let reuse_lower = stage([vec![1003], vec![1002, 1005]]);
    let tail = published(&tail, &retired_tail, &retire_maximum, &reuse_lower);
    let refused = match incremental(
        &tail,
        &PlanOptions {
            name_allocation: NameAllocation::Platform85_1529,
            ..Default::default()
        },
    ) {
        Ok(_) => panic!("unmeasured trailing historical eviction was admitted"),
        Err(error) => error,
    };
    assert!(format!("{refused:#}").contains("unproven trailing allocation gap"));
    let fourth = stage([vec![1003], vec![1002, 1004, 1005]]);
    let input = published(&input, &result, &third, &fourth);
    assert_eq!(
        names.number_of(&Uuid::from_u128(1001).to_string(), "Fld"),
        None
    );
    let historical = advance(&input, NameAllocation::Platform85_1529);
    only_addition(&historical, 55, 59);
    let append_only = advance(&input, NameAllocation::AppendOnly);
    only_addition(&append_only, 60, 60);
}

#[test]
fn exact_1529_measured_mature_catalog_ledger_reuses_reserved_names_too() {
    let old = stage([vec![2001], vec![2002]]);
    let new = stage([vec![2001], vec![2002, 2003]]);
    let input = inputs(&old, &new);
    let result = advance(&input, NameAllocation::Platform85_1529);
    only_addition(&result, 57, 59);
    let next = stage([vec![2001], vec![2002, 2003, 2004]]);
    let input = published(&input, &result, &new, &next);
    let result = advance(&input, NameAllocation::Platform85_1529);
    only_addition(&result, 58, 59);
}

#[test]
fn exact_1529_does_not_reuse_an_unproven_ledger_hole() {
    let old = stage([vec![3001], vec![]]);
    let new = stage([vec![3001], vec![3002]]);
    let input = inputs(&old, &new);
    let options = PlanOptions {
        name_allocation: NameAllocation::Platform85_1529,
        ..Default::default()
    };
    for corrupt in 0..7 {
        let mut changed = input.clone();
        let mut names = DbNames::parse_row(&changed.main_names).unwrap();
        match corrupt {
            // An actual physical field of the unchanged catalog, missing only
            // in DBNames: not a free number.
            0 => names
                .entries
                .retain(|entry| entry.uuid != Uuid::from_u128(3001).to_string()),
            // A missing number in the system prefix, not a reserved application slot.
            1 => {
                names.entries.remove(0);
            }
            // A trailing header reservation has not been measured.
            2 => names.max += 1,
            // Duplicate global allocation (regardless of UUID or kind).
            3 => names.entries.push(NameEntry {
                uuid: Uuid::from_u128(3003).to_string(),
                kind: "Fld".into(),
                number: names.entries.last().unwrap().number,
            }),
            4 => changed.extensions.registered = 1,
            // A vacant field number does not make a live descriptor or the
            // new staged field identity an eligible historical allocation.
            5 | 6 => {
                let number = (1..=names.max)
                    .find(|number| !names.entries.iter().any(|entry| entry.number == *number))
                    .unwrap();
                let id = if corrupt == 5 {
                    old.staged_rows
                        .keys()
                        .find_map(|name| Uuid::parse_str(name).ok())
                        .unwrap()
                } else {
                    Uuid::from_u128(3002)
                };
                names.entries.push(NameEntry {
                    uuid: id.to_string(),
                    kind: "Fld".into(),
                    number,
                });
            }
            _ => unreachable!(),
        }
        changed.main_names = names.to_row().unwrap();
        assert!(
            incremental(&changed, &options).is_err(),
            "accepted corrupt/unmeasured preimage {corrupt}"
        );
    }
}
