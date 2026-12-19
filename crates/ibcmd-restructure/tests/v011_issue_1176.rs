//! Clean-room regression tests for issue #1176:
//! deferred tabular-section indexes referencing the owner's implicit `ID` field.

use ibcmd_restructure::schema::{
    DbSchema, FieldEntry, TypeEntry, declared_indexes, declared_indexes_lossless, insert_field,
    physical_tables,
};

const DOC_WITH_DEFERRED_SUBTABLE_INDEX: &str = r#"{0,{1,{"Document7","N",7,"",{2,{"ID",0,{1,{"R",0,0,"Document7",2}},"",0},{"Fld1",0,{1,{"N",5,0,"",0}},"",0}},{1,{"VT9","I",0,"Document7",{3,{"Fld8",0,{1,{"N",5,0,"",0}},"",0},{"Fld9",0,{1,{"S",2147483668,0,"",0}},"",0},{"Fld10",0,{1,{"N",5,0,"",0}},"",0}},{0},{2,{"ByFieldFld8",0,{2,"Fld8","ID"},0,0,0,{0},0,0},{"Additional1",0,{2,"Fld8","Fld10"},0,0,0,{2,"ID","Fld9"},1,1}},1,"S",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"}},{1,{"ByFieldFld1",0,{2,"Fld1","ID"},0,0,0,{0},0,0}},1,"R",{0},{0},"",0,0}}}"#;

#[test]
fn owned_subtable_deferred_index_with_implicit_owner_id_and_explicit_includes_round_trips_without_extra_physical_indexes()
 {
    let schema = DbSchema::for_apply(DOC_WITH_DEFERRED_SUBTABLE_INDEX.as_bytes(), None).unwrap();
    let round_tripped = DbSchema::for_apply(&schema.to_text(), None).unwrap();
    assert_eq!(round_tripped, schema);
    assert_eq!(DbSchema::parse_strict(&schema.to_text()).unwrap(), schema);

    let owner = schema.named("Document7").unwrap();
    assert!(owner.additional_index_names().unwrap().is_empty());

    let subtables = owner.subtables().unwrap();
    assert_eq!(subtables.len(), 1);
    let sub = subtables[0];
    assert_eq!(sub.name(), "VT9");
    assert_eq!(sub.owner_name(), "Document7");
    assert_eq!(sub.additional_index_names().unwrap(), ["Additional1"]);

    let lossless = declared_indexes_lossless(&sub, Some(&owner)).unwrap();
    assert_eq!(lossless.len(), 1);
    assert_eq!(lossless[0].name, "_Document7_VT9_1");
    assert_eq!(lossless[0].columns, ["_Fld8", "_Document7_IDRRef"]);

    let physical_declared = declared_indexes(&sub, Some(&owner)).unwrap();
    assert_eq!(physical_declared, lossless);

    let tables = physical_tables(&owner).unwrap();
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0].name, "_Document7");
    assert_eq!(tables[0].indexes.len(), 1);
    assert_eq!(tables[0].indexes[0].name, "_Document7_1");

    assert_eq!(tables[1].name, "_Document7_VT9");
    let sub_index_names: Vec<&str> = tables[1]
        .indexes
        .iter()
        .map(|idx| idx.name.as_str())
        .collect();
    assert_eq!(sub_index_names, ["_Document7_VT9_SK", "_Document7_VT9_1"]);
}

#[test]
fn owned_subtable_deferred_index_accepts_implicit_owner_id_in_key_fields() {
    let keyed_on_id = DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(
        r#"{"Additional1",0,{2,"Fld8","Fld10"},0,0,0,{2,"ID","Fld9"},1,1}"#,
        r#"{"Additional1",0,{2,"Fld8","ID"},0,0,0,{1,"Fld9"},1,1}"#,
    );
    let schema = DbSchema::for_apply(keyed_on_id.as_bytes(), None).unwrap();
    assert_eq!(
        DbSchema::for_apply(&schema.to_text(), None).unwrap(),
        schema
    );

    let owner = schema.named("Document7").unwrap();
    let sub = owner.subtables().unwrap()[0];
    assert_eq!(sub.additional_index_names().unwrap(), ["Additional1"]);

    let tables = physical_tables(&owner).unwrap();
    let sub_index_names: Vec<&str> = tables[1]
        .indexes
        .iter()
        .map(|idx| idx.name.as_str())
        .collect();
    assert_eq!(sub_index_names, ["_Document7_VT9_SK", "_Document7_VT9_1"]);
}

#[test]
fn mirrored_owner_property_with_implicit_owner_id_schedules_no_extra_physical_indexes() {
    let mirrored = r#"{0,{1,{"Document7","N",7,"",{1,{"ID",0,{1,{"R",0,0,"Document7",2}},"",0}},{2,{"VT9","I",0,"Document7",{2,{"Fld8",0,{1,{"N",5,0,"",0}},"",0},{"Fld9",0,{1,{"N",5,0,"",0}},"",0}},{0},{2,{"ByFieldFld8",0,{2,"Fld8","ID"},0,0,0,{0},0,0},{"Additional1",0,{1,"Fld8"},0,0,0,{2,"ID","Fld9"},1,1}},1,"S",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"},{"VT10","I",0,"Document7",{1,{"Fld11",0,{1,{"N",5,0,"",0}},"",0}},{0},{0},1,"S",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"}},{0},1,"R",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"}}}"#;
    let schema = DbSchema::for_apply(mirrored.as_bytes(), None).unwrap();
    assert_eq!(
        DbSchema::for_apply(&schema.to_text(), None).unwrap(),
        schema
    );

    let owner = schema.named("Document7").unwrap();
    let tables = physical_tables(&owner).unwrap();
    assert_eq!(tables.len(), 3);
    assert!(tables[0].indexes.is_empty());
    assert_eq!(
        tables[1]
            .indexes
            .iter()
            .map(|idx| idx.name.as_str())
            .collect::<Vec<_>>(),
        ["_Document7_VT9_SK", "_Document7_VT9_1"]
    );
    assert_eq!(
        tables[2]
            .indexes
            .iter()
            .map(|idx| idx.name.as_str())
            .collect::<Vec<_>>(),
        ["_Document7_VT10_SK"]
    );
}

#[test]
fn reading_schema_with_unrelated_deferred_subtable_allows_isolated_s1_addition_without_extra_indexes()
 {
    let multi = r#"{0,{2,{"Document7","N",7,"",{1,{"ID",0,{1,{"R",0,0,"Document7",2}},"",0}},{1,{"VT9","I",0,"Document7",{2,{"Fld8",0,{1,{"N",5,0,"",0}},"",0},{"Fld9",0,{1,{"N",5,0,"",0}},"",0}},{0},{2,{"ByFieldFld8",0,{2,"Fld8","ID"},0,0,0,{0},0,0},{"Additional1",0,{1,"Fld8"},0,0,0,{2,"ID","Fld9"},1,1}},1,"S",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"}},{0},1,"R",{0},{0},"",0,0},{"Reference20","N",20,"",{1,{"ID",0,{1,{"R",0,0,"Reference20",2}},"",0}},{0},{0},1,"R",{0},{0},"",0,0}}}"#;
    let mut schema = DbSchema::for_apply(multi.as_bytes(), None).unwrap();

    // Perform an isolated S1-style field addition on the unrelated catalog table.
    let mut catalog = schema.remove("Reference20").unwrap();
    insert_field(
        &mut catalog,
        1,
        &FieldEntry::new("Fld21", false, vec![TypeEntry::new("N", 10, 0, "", 0)]),
    )
    .unwrap();
    schema.insert_rebuilt(catalog);

    let updated = DbSchema::for_apply(&schema.to_text(), None).unwrap();
    let doc_tables = physical_tables(&updated.named("Document7").unwrap()).unwrap();
    assert_eq!(doc_tables.len(), 2);
    assert_eq!(
        doc_tables[1]
            .indexes
            .iter()
            .map(|idx| idx.name.as_str())
            .collect::<Vec<_>>(),
        ["_Document7_VT9_SK", "_Document7_VT9_1"]
    );

    let cat_tables = physical_tables(&updated.named("Reference20").unwrap()).unwrap();
    assert_eq!(cat_tables.len(), 1);
    assert!(cat_tables[0].indexes.is_empty());
    assert!(cat_tables[0].columns.iter().any(|col| col.name == "_Fld21"));
}

#[test]
fn root_table_with_explicit_id_allows_id_in_deferred_index_without_duplicates() {
    let valid = r#"{0,{1,{"Reference5","N",5,"",{2,{"ID",0,{1,{"R",0,0,"Reference5",2}},"",0},{"Fld6",0,{1,{"N",5,0,"",0}},"",0}},{0},{1,{"Additional1",0,{1,"Fld6"},0,0,0,{1,"ID"},1,1}},1,"R",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"}}}"#;
    let schema = DbSchema::for_apply(valid.as_bytes(), None).unwrap();
    let owner = schema.named("Reference5").unwrap();
    assert_eq!(owner.additional_index_names().unwrap(), ["Additional1"]);
    assert!(physical_tables(&owner).unwrap()[0].indexes.is_empty());

    let duplicate_across = valid.replace(
        r#"{1,"Fld6"},0,0,0,{1,"ID"}"#,
        r#"{2,"Fld6","ID"},0,0,0,{1,"ID"}"#,
    );
    let err = DbSchema::for_apply(duplicate_across.as_bytes(), None).unwrap_err();
    assert!(
        err.to_string()
            .contains("deferred index field absent or duplicated: ID"),
        "unexpected error: {err:#}"
    );
}

#[test]
fn rejects_duplicate_id_and_duplicate_explicit_fields_in_deferred_subtable_index() {
    let cases = [
        (
            "duplicate ID in included fields",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(r#"{2,"ID","Fld9"}"#, r#"{2,"ID","ID"}"#),
            "deferred index field absent or duplicated: ID",
        ),
        (
            "duplicate ID across keys and included fields",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(
                r#"{2,"Fld8","Fld10"},0,0,0,{2,"ID","Fld9"}"#,
                r#"{2,"Fld8","ID"},0,0,0,{2,"ID","Fld9"}"#,
            ),
            "deferred index field absent or duplicated: ID",
        ),
        (
            "duplicate ID in key fields",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(
                r#"{2,"Fld8","Fld10"},0,0,0,{2,"ID","Fld9"}"#,
                r#"{2,"ID","ID"},0,0,0,{0}"#,
            ),
            "deferred index field absent or duplicated: ID",
        ),
        (
            "duplicate explicit field across keys and included fields",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(r#"{2,"ID","Fld9"}"#, r#"{2,"ID","Fld8"}"#),
            "deferred index field absent or duplicated: Fld8",
        ),
    ];

    for (label, candidate, expected) in cases {
        let err = DbSchema::for_apply(candidate.as_bytes(), None)
            .expect_err(&format!("{label} must be rejected"));
        assert!(
            err.to_string().contains(expected),
            "{label}: expected `{expected}`, got `{err:#}`"
        );
    }
}

#[test]
fn rejects_unknown_fields_in_deferred_subtable_index() {
    let cases = [
        (
            "unknown field in included list",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#"{2,"ID","Fld9"}"#, r#"{2,"ID","NoSuchField"}"#),
            "deferred index field absent or duplicated: NoSuchField",
        ),
        (
            "unknown field in key list",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#"{2,"Fld8","Fld10"}"#, r#"{2,"Fld8","NoSuchField"}"#),
            "deferred index field absent or duplicated: NoSuchField",
        ),
    ];

    for (label, candidate, expected) in cases {
        let err = DbSchema::for_apply(candidate.as_bytes(), None)
            .expect_err(&format!("{label} must be rejected"));
        assert!(
            err.to_string().contains(expected),
            "{label}: expected `{expected}`, got `{err:#}`"
        );
    }
}

#[test]
fn rejects_implicit_id_on_unowned_orphan_or_mismatched_tables() {
    let unowned_included = r#"{0,{1,{"InfoReg1","N",1,"",{2,{"Fld1",0,{1,{"N",5,0,"",0}},"",0},{"Fld2",0,{1,{"N",5,0,"",0}},"",0}},{0},{1,{"Additional1",0,{1,"Fld1"},0,0,0,{2,"ID","Fld2"},1,1}},1,"S",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"}}}"#;
    let unowned_key = unowned_included.replace(
        r#"{1,"Fld1"},0,0,0,{2,"ID","Fld2"}"#,
        r#"{2,"Fld1","ID"},0,0,0,{1,"Fld2"}"#,
    );
    let orphan_subtable = r#"{0,{1,{"VT9","I",0,"Document7",{2,{"Fld8",0,{1,{"N",5,0,"",0}},"",0},{"Fld9",0,{1,{"N",5,0,"",0}},"",0}},{0},{1,{"Additional1",0,{1,"Fld8"},0,0,0,{2,"ID","Fld9"},1,1}},1,"S",{0},{0},"",0,1,"NewGen.AdditionalIndexes","Additional1"}}}"#;
    let orphan_key_id = orphan_subtable.replace(
        r#"{1,"Fld8"},0,0,0,{2,"ID","Fld9"}"#,
        r#"{2,"Fld8","ID"},0,0,0,{1,"Fld9"}"#,
    );

    let cases = [
        (
            "root table without ID (included)",
            unowned_included.to_owned(),
        ),
        ("root table without ID (key)", unowned_key),
        (
            "orphan kind-I subtable (included)",
            orphan_subtable.to_owned(),
        ),
        ("orphan kind-I subtable (key)", orphan_key_id),
        (
            "mismatched owner name",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#""I",0,"Document7""#, r#""I",0,"Document8""#),
        ),
        (
            "empty owner name on subtable",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(r#""I",0,"Document7""#, r#""I",0,"""#),
        ),
        (
            "nested non-I table claiming owner",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#""I",0,"Document7""#, r#""N",0,"Document7""#),
        ),
    ];

    for (label, candidate) in cases {
        let err = DbSchema::for_apply(candidate.as_bytes(), None)
            .expect_err(&format!("{label} must be rejected"));
        assert!(
            err.to_string()
                .contains("deferred index field absent or duplicated: ID"),
            "{label}: unexpected error `{err:#}`"
        );
    }
}

#[test]
fn rejects_malformed_deferred_index_declarations() {
    let cases = [
        (
            "empty key field list",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(r#"{2,"Fld8","Fld10"}"#, r#"{0}"#),
            "invalid deferred index field count",
        ),
        (
            "mismatched included field count",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(r#"{2,"ID","Fld9"}"#, r#"{3,"ID","Fld9"}"#),
            "invalid deferred index field count",
        ),
        (
            "non-zero unique option on deferred index",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#"{"Additional1",0,{2,"Fld8","Fld10"}"#, r#"{"Additional1",1,{2,"Fld8","Fld10"}"#),
            "unclassified deferred index options",
        ),
        (
            "non-zero clustered option on deferred index",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(
                r#"{2,"Fld8","Fld10"},0,0,0,{2,"ID","Fld9"}"#,
                r#"{2,"Fld8","Fld10"},1,0,0,{2,"ID","Fld9"}"#,
            ),
            "unclassified deferred index options",
        ),
        (
            "mismatched generation/deferred flags (1,0)",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#"{2,"ID","Fld9"},1,1}"#, r#"{2,"ID","Fld9"},1,0}"#),
            "unclassified new-generation index flags",
        ),
        (
            "mismatched generation/deferred flags (0,1)",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#"{2,"ID","Fld9"},1,1}"#, r#"{2,"ID","Fld9"},0,1}"#),
            "unclassified new-generation index flags",
        ),
        (
            "missing table property for deferred declaration",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX
                .replace(r#",1,"NewGen.AdditionalIndexes","Additional1""#, ",0"),
            "deferred declaration lacks its ordered new-generation property",
        ),
        (
            "ordinary index following deferred index",
            DOC_WITH_DEFERRED_SUBTABLE_INDEX.replace(
                r#"{"ByFieldFld8",0,{2,"Fld8","ID"},0,0,0,{0},0,0},{"Additional1",0,{2,"Fld8","Fld10"},0,0,0,{2,"ID","Fld9"},1,1}"#,
                r#"{"Additional1",0,{2,"Fld8","Fld10"},0,0,0,{2,"ID","Fld9"},1,1},{"ByFieldFld8",0,{2,"Fld8","ID"},0,0,0,{0},0,0}"#,
            ),
            "ordinary index overlaps or follows the deferred block",
        ),
    ];

    for (label, candidate, expected) in cases {
        let err = DbSchema::for_apply(candidate.as_bytes(), None)
            .expect_err(&format!("{label} must be rejected"));
        assert!(
            err.to_string().contains(expected),
            "{label}: expected `{expected}`, got `{err:#}`"
        );
    }
}
