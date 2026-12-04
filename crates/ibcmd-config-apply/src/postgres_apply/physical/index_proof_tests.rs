use super::super::index_types::{IndexIdentity, TypeIdentity};
use super::*;
fn definition() -> Definition {
    Definition {
        columns: vec![],
        indexes: vec![],
        triggers: 0,
        rules: 0,
        foreign_keys: 0,
        row_security: false,
        extra: serde_json::json!({}),
        catalog_facts: Some(serde_json::json!({"table":{"comment":null,"replica":"d"}})),
        index_types: Some(vec![IndexIdentity {
            oid: 9,
            name: "owned".into(),
            namespace: 2200,
            schema: "public".into(),
            primary: false,
            reltype: 10,
            linked_types: 1,
            canonical_array: "_owned".into(),
            row: Some(TypeIdentity {
                catalog: serde_json::json!({"oid":10,"typrelid":9,"typarray":11,"typname":"owned","typnamespace":2200}),
                schema: "public".into(),
                comment: None,
                labels: serde_json::Value::Null,
            }),
            array: Some(TypeIdentity {
                catalog: serde_json::json!({"oid":11,"typrelid":0,"typelem":10,"typname":"_owned","typnamespace":2200}),
                schema: "public".into(),
                comment: None,
                labels: serde_json::Value::Null,
            }),
        }]),
    }
}
#[test]
fn missing_legacy_proof_cannot_authorize_index_type_destruction() -> Result<()> {
    let actual = definition();
    let mut legacy = actual.clone();
    legacy.index_types = None;
    legacy.catalog_facts = None;
    assert!(
        legacy
            .unchanged(&actual, false)
            .unwrap_err()
            .to_string()
            .contains("lacks index-owned type proof")
    );
    assert!(legacy.unchanged(&actual, true)?);
    let mut changed = actual.clone();
    changed.extra = serde_json::json!({"foreign":"changed"});
    assert!(!legacy.unchanged(&changed, true)?);
    assert!(serde_json::to_value(&legacy)?.get("index_types").is_none());
    assert!(
        serde_json::to_value(&legacy)?
            .get("catalog_facts")
            .is_none()
    );
    Ok(())
}
#[test]
fn present_proof_is_exact_even_for_nondestructive_legacy_comparison() -> Result<()> {
    let before = definition();
    let mut changed = before.clone();
    changed.index_types.as_mut().unwrap()[0]
        .array
        .as_mut()
        .unwrap()
        .comment = Some("changed".into());
    assert!(!before.unchanged(&changed, true)?);
    assert!(!before.unchanged(&changed, false)?);
    assert!(!before.recreated(&changed)?);
    let mut changed = before.clone();
    changed.catalog_facts.as_mut().unwrap()["table"]["comment"] = "new table comment".into();
    assert!(!before.unchanged(&changed, true)?);
    assert!(!before.unchanged(&changed, false)?);
    assert!(!before.recreated(&changed)?);
    Ok(())
}

#[test]
fn destructive_targets_need_complete_catalog_proof_even_without_index_types() -> Result<()> {
    let mut actual = definition();
    actual.index_types = Some(vec![]);
    let mut legacy = actual.clone();
    legacy.catalog_facts = None;
    assert!(
        legacy
            .unchanged(&actual, false)
            .unwrap_err()
            .to_string()
            .contains("lacks complete physical catalog proof")
    );
    assert!(legacy.unchanged(&actual, true)?);
    Ok(())
}
#[test]
fn only_owned_oid_regeneration_is_normalized_in_empty_restoration() -> Result<()> {
    let before = definition();
    let mut after = before.clone();
    let index = &mut after.index_types.as_mut().unwrap()[0];
    index.oid = 19;
    index.reltype = 20;
    let row = &mut index.row.as_mut().unwrap().catalog;
    row["oid"] = 20.into();
    row["typrelid"] = 19.into();
    row["typarray"] = 21.into();
    let array = &mut index.array.as_mut().unwrap().catalog;
    array["oid"] = 21.into();
    array["typelem"] = 20.into();
    assert!(!before.unchanged(&after, false)?);
    assert!(before.recreated(&after)?);
    let array = &mut after.index_types.as_mut().unwrap()[0]
        .array
        .as_mut()
        .unwrap()
        .catalog;
    array["typnamespace"] = 2201.into();
    assert!(before.recreated(&after).is_err());
    Ok(())
}

#[test]
fn populated_job_restoration_requires_its_exact_row_count_and_complete_catalog() -> Result<()> {
    let state = TableState {
        name: "_scheduledjobs53".into(),
        definition: definition(),
        rows: 2,
        digest: [0x81; 32],
    };
    // An ordinary structural recreation still cannot authorize populated data.
    assert!(
        require_recreation_proofs(
            std::slice::from_ref(&state),
            std::slice::from_ref(&state.name)
        )
        .is_err()
    );
    require_recreation_rows(&state, 2)?;
    assert!(require_recreation_rows(&state, 1).is_err());
    assert!(require_recreation_rows(&state, 3).is_err());
    assert!(recreation_table(&[], &state.name).is_err());
    assert!(recreation_table(&[state.clone(), state.clone()], &state.name).is_err());
    let mut incomplete = state;
    incomplete.definition.catalog_facts = None;
    assert!(require_recreation_rows(&incomplete, 2).is_err());
    Ok(())
}
