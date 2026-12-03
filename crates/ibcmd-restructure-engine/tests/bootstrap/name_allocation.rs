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
    input.params.insert("DBNames".into(), names.to_row().unwrap());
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

#[test]
fn exact_1529_uses_the_reserved_catalog_slots_before_advancing_the_header() {
    let old = stage([vec![], vec![]]);
    let new = stage([vec![], vec![1001]]);
    let input = inputs(&old, &new);
    let legacy = advance(&input, NameAllocation::AppendOnly);
    assert_eq!(legacy.additions().next().unwrap().number, 58);
    let exact = advance(&input, NameAllocation::Platform85_1529);
    assert_eq!(exact.additions().next().unwrap().number, 55);
    let names = DbNames::parse(&exact.new_names_text).unwrap();
    assert_eq!(names.max, 57);
    let field = names.entries.last().unwrap();
    assert_eq!(field.uuid, Uuid::from_u128(1001).to_string());
    assert_eq!(field.number, 55);
}
