//! The entry builder against the stored entries of the БСП: every catalog and document of the lab
//! snapshots is rebuilt from its descriptor, `DBNames` and the common attributes, and the text must equal
//! the stored `DBSchema` entry. Objects the builder refuses are counted with the reason; a wrong entry is a
//! failure. Skipped without the lab.

use std::collections::BTreeMap;

use crate::metadata_model::brace::{Brace, parse_row, serialize};
use crate::restructure::caches::facts::ObjectFacts;
use crate::restructure::caches::members::{Member, Members};
use crate::restructure::caches::names_tables::NamesTables;
use crate::restructure::caches::root::{class_of_kind, collection_of, collections};
use crate::restructure::caches::tests_corpus::{ROOT_ROW, Snap, lab_snap, row_name};
use crate::restructure::common::{COMMON_ATTRIBUTE_CLASS, CommonAttribute, CommonAttributes};
use crate::restructure::entry::{
    EntryInput, Kind, RefTables, RegisterMembers, boolean_constant_entry,
    independent_register_change_entry, independent_register_entry, main_entry,
};

const DEFINED_TYPE_CLASS: &str = "c045099e-13b9-4fb6-9d50-fca00202971e";
use crate::restructure::names::DbNames;
use crate::restructure::schema::{DbSchema, TableView, TypeEntry, declared_indexes};

#[test]
fn boolean_constant_value_table_matches_native_separator_layouts() {
    let constant = "10000000-0000-4000-8000-000000000001";
    let separator = "10000000-0000-4000-8000-000000000002";
    let mut names = DbNames {
        max: 0,
        entries: vec![],
    };
    names.append(separator, "Fld", 42).unwrap();
    names.append(constant, "Const", 43).unwrap();
    names.append(constant, "Fld", 44).unwrap();

    let mut common = CommonAttributes::default();
    let entry = boolean_constant_entry(constant, &names, &common).unwrap();
    let expected = br#"{"Const43","N",43,"",{2,{"Fld44",0,{1,{"L",0,0,"",0}},"",0},{"RecordKey",0,{1,{"B",1,0,"",0}},"",0}},{0},{1,{"ByKey",1,{1,"RecordKey"},1,0,0,{0},0,0}},1,"S",{0},{0},"",0,0}"#;
    assert_eq!(entry, parse_row(expected).unwrap());

    common.attributes.push(CommonAttribute {
        uuid: separator.into(),
        name: "Tenant".into(),
        types: vec![TypeEntry::new("N", 7, 0, "", 0)],
        content: BTreeMap::new(),
        auto_use: true,
        separates_data: true,
        independent: true,
        indexing: 0,
    });
    let entry = boolean_constant_entry(constant, &names, &common).unwrap();
    let expected = br#"{"Const43","N",43,"",{3,{"Fld44",0,{1,{"L",0,0,"",0}},"",0},{"Fld42",0,{1,{"N",7,0,"",0}},"",0},{"RecordKey",0,{1,{"B",1,0,"",0}},"",0}},{0},{1,{"ByKey",1,{1,"RecordKey"},1,0,0,{0},0,0}},1,"S",{1,{{1,"Fld42"}}},{1,{{1,"Fld42"}}},"",0,0}"#;
    assert_eq!(entry, parse_row(expected).unwrap());
    let physical =
        crate::restructure::schema::physical_tables(&TableView::new(&entry).unwrap()).unwrap();
    assert_eq!(physical[0].indexes[0].columns, ["_Fld42", "_RecordKey"]);
    assert!(physical[0].indexes[0].clustered && physical[0].indexes[0].unique);
}

#[test]
fn independent_register_change_entries_match_both_native_key_shapes() {
    let register = "10000000-0000-4000-8000-000000000001";
    let dimension = "10000000-0000-4000-8000-000000000002";
    let separator = "10000000-0000-4000-8000-000000000003";
    let key = Member {
        uuid: dimension.into(),
        name: "Code".into(),
        synonyms: vec![],
        pattern: parse_row(br#"{"Pattern",{"N",14,0,0}}"#).unwrap(),
        usage: None,
        indexing: Some(0),
    };
    let mut names = DbNames {
        max: 0,
        entries: vec![],
    };
    names.append(dimension, "Fld", 42).unwrap();
    names.append(separator, "Fld", 43).unwrap();
    let refs = RefTables::default();
    let mut common = CommonAttributes::default();
    assert!(independent_register_change_entry(register, &[], &names, &refs, &common).is_err());
    names.append(register, "InfoRgChngR", 44).unwrap();
    let entry = independent_register_change_entry(register, &[], &names, &refs, &common).unwrap();
    let expected = br#"{"InfoRgChngR44","N",44,"",{2,{"Node",0,{1,{"R",0,0,"",4}},"",0},{"MessageNo",1,{1,{"N",10,0,"",0}},"",0}},{0},{1,{"ByNodeMsg",1,{2,"Node","MessageNo"},0,0,0,{0},0,0}},1,"R",{0},{0},"",0,0}"#;
    assert_eq!(entry, parse_row(expected).unwrap());
    let physical =
        crate::restructure::schema::physical_tables(&TableView::new(&entry).unwrap()).unwrap();
    assert_eq!(physical.len(), 1);
    assert_eq!(
        physical[0]
            .columns
            .iter()
            .map(|field| (field.name.as_str(), field.nullable))
            .collect::<Vec<_>>(),
        [
            ("_NodeTRef", false),
            ("_NodeRRef", false),
            ("_MessageNo", true)
        ]
    );

    common.attributes.push(CommonAttribute {
        uuid: separator.into(),
        name: "Tenant".into(),
        types: vec![TypeEntry::new("N", 7, 0, "", 0)],
        content: BTreeMap::new(),
        auto_use: true,
        separates_data: true,
        independent: true,
        indexing: 0,
    });
    let entry =
        independent_register_change_entry(register, &[key], &names, &refs, &common).unwrap();
    let expected = br#"{"InfoRgChngR44","N",44,"",{4,{"Node",0,{1,{"R",0,0,"",4}},"",0},{"MessageNo",1,{1,{"N",10,0,"",0}},"",0},{"Fld42",1,{1,{"N",14,0,"",0}},"",0},{"Fld43",0,{1,{"N",7,0,"",0}},"",0}},{0},{2,{"ByNodeMsg",1,{3,"Node","MessageNo","Fld42"},0,0,0,{0},0,0},{"ByDataKey",1,{2,"Fld42","Node"},1,0,0,{0},0,0}},1,"R",{1,{{1,"Fld43"}}},{1,{{1,"Fld43"}}},"",0,0}"#;
    assert_eq!(entry, parse_row(expected).unwrap());
    let physical =
        crate::restructure::schema::physical_tables(&TableView::new(&entry).unwrap()).unwrap();
    let keys: BTreeMap<_, _> = physical[0]
        .indexes
        .iter()
        .map(|index| (index.clustered, index.columns.as_slice()))
        .collect();
    assert_eq!(
        keys[&false],
        ["_Fld43", "_NodeTRef", "_NodeRRef", "_MessageNo", "_Fld42"]
    );
    assert_eq!(keys[&true], ["_Fld43", "_Fld42", "_NodeTRef", "_NodeRRef"]);
}

#[test]
fn independent_register_entry_uses_separate_resource_index_number_and_separator() {
    let register = "00000001-0000-4000-8000-000000000000";
    let dimension = "00000002-0000-4000-8000-000000000000";
    let indexed = "00000003-0000-4000-8000-000000000000";
    let storage = "00000004-0000-4000-8000-000000000000";
    let separator = "00000005-0000-4000-8000-000000000000";
    let ref_type = "00000006-0000-4000-8000-000000000000";
    let catalog = "00000007-0000-4000-8000-000000000000";

    let member = |uuid: &str, name: &str, pattern: &str, indexing| Member {
        uuid: uuid.into(),
        name: name.into(),
        synonyms: vec![],
        pattern: parse_row(pattern.as_bytes()).unwrap(),
        usage: None,
        indexing: Some(indexing),
    };
    let typed_ref = format!(r##"{{"Pattern",{{"#",{ref_type}}}}}"##);
    let mut members = RegisterMembers {
        dimensions: vec![member(dimension, "Warehouse", &typed_ref, 0)],
        resources: vec![
            member(indexed, "Product", &typed_ref, 1),
            member(
                storage,
                "Payload",
                r##"{"Pattern",{"#",e199ca70-93cf-46ce-a54b-6edc88c3a296}}"##,
                0,
            ),
        ],
        attributes: vec![],
    };
    let refs = RefTables::default().with_table(catalog, ref_type, "Reference11");
    let common = CommonAttributes {
        attributes: vec![CommonAttribute {
            uuid: separator.into(),
            name: "Tenant".into(),
            types: vec![TypeEntry::new("N", 9, 0, "", 0)],
            content: BTreeMap::new(),
            auto_use: true,
            separates_data: true,
            independent: true,
            indexing: 0,
        }],
    };
    let mut names = DbNames {
        max: 0,
        entries: vec![],
    };
    for (uuid, kind, number) in [
        (register, "InfoRg", 21),
        (dimension, "Fld", 22),
        (indexed, "Fld", 23),
        (storage, "Fld", 24),
        (separator, "Fld", 25),
    ] {
        names.append(uuid, kind, number).unwrap();
    }
    assert!(
        independent_register_entry(register, &members, &names, &refs, &common)
            .unwrap_err()
            .to_string()
            .contains("no ByResource number")
    );
    names.append(indexed, "ByResource", 26).unwrap();
    let built = independent_register_entry(register, &members, &names, &refs, &common).unwrap();
    let table = TableView::new(&built).unwrap();
    let fields = table.fields().unwrap();
    assert_eq!(
        fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        ["Fld22", "Fld23", "Fld24", "Fld25"]
    );
    assert_eq!(
        fields[0].types,
        [TypeEntry::new("R", 0, 0, "Reference11", 3)]
    );
    assert_eq!(
        fields[2].types,
        [TypeEntry::new("B", 2_147_483_648, 0, "", 0)]
    );
    assert_eq!(table.separators_a().unwrap(), ["Fld25"]);
    assert_eq!(table.separators_b().unwrap(), ["Fld25"]);
    assert_eq!(built.as_list().unwrap()[8], Brace::str("S"));
    let indexes = table.indexes().unwrap();
    assert_eq!(indexes[0].name, "ByDims");
    assert_eq!(indexes[1].name, "ByResource26");
    assert!(indexes[0].unique && indexes[0].clustered);
    assert!(indexes[1].unique && !indexes[1].clustered);
    assert_eq!(indexes[1].fields, ["Fld23", "Fld22"]);
    let indexes = declared_indexes(&table, None).unwrap();
    assert_eq!(indexes[1].columns, ["_Fld25", "_Fld23RRef", "_Fld22RRef"]);

    members.resources[1].indexing = Some(1);
    assert!(
        independent_register_entry(register, &members, &names, &refs, &common)
            .unwrap_err()
            .to_string()
            .contains("unmeasured register member indexing")
    );
}

#[derive(Default, Debug)]
struct Report {
    checked: usize,
    equal: usize,
    equal_names: Vec<String>,
    refused: BTreeMap<String, usize>,
    different: Vec<String>,
}

fn first_difference(built: &str, stored: &str) -> String {
    let at = built
        .bytes()
        .zip(stored.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or(built.len().min(stored.len()));
    let boundary = |text: &str, mut index: usize| {
        index = index.min(text.len());
        while !text.is_char_boundary(index) {
            index -= 1;
        }
        index
    };
    let from = boundary(built, at.saturating_sub(100));
    let from_stored = boundary(stored, from);
    format!(
        "at {at}\n    built:  {}\n    stored: {}",
        built[from..boundary(built, at + 140)].replace("\r\n", " "),
        stored[from_stored..boundary(stored, at + 140)].replace("\r\n", " ")
    )
}

fn check(snap: &Snap) -> Report {
    let schema = DbSchema::parse(&snap.schema().unwrap()).unwrap();
    let names = DbNames::parse(&snap.params("DBNames").unwrap()).unwrap();
    let root = parse_row(&snap.config(ROOT_ROW).unwrap()).unwrap();
    let all = collections(&root);
    let order = collection_of(&all, COMMON_ATTRIBUTE_CLASS)
        .unwrap()
        .objects
        .clone();
    let common = CommonAttributes::from_rows(&order, &|uuid: &str| snap.descriptor(uuid)).unwrap();
    let mut refs =
        RefTables::build(&NamesTables::parse(&snap.params(row_name("a07b62f0")).unwrap()).unwrap());
    for uuid in &collection_of(&all, DEFINED_TYPE_CLASS).unwrap().objects {
        refs.add_defined(&snap.descriptor(uuid).unwrap()).unwrap();
    }
    let mut report = Report::default();
    for kind_name in ["Catalog", "Document"] {
        let kind = Kind::parse(kind_name).unwrap();
        let class = class_of_kind(kind_name).unwrap();
        for uuid in &collection_of(&all, class).unwrap().objects {
            let row = parse_row(&snap.config(uuid).unwrap()).unwrap();
            let facts = ObjectFacts::parse(kind_name, &row).unwrap();
            let members = Members::parse(kind_name, &row).unwrap();
            report.checked += 1;
            let built = main_entry(&EntryInput {
                kind,
                facts: &facts,
                members: &members,
                names: &names,
                common: &common,
                refs: &refs,
            });
            let built = match built {
                Ok(built) => built,
                Err(error) => {
                    // the first cause only, without the object's name
                    let reason = format!("{error:#}");
                    let reason = reason.replace(&facts.name, "<name>");
                    *report
                        .refused
                        .entry(format!("{kind_name}: {reason}"))
                        .or_default() += 1;
                    continue;
                }
            };
            let table = names.number_of(uuid, kind.table_kind()).unwrap();
            let name = format!("{}{table}", kind.table_kind());
            let position = schema.position(&name).unwrap();
            let stored = serialize(&schema.tables()[position]);
            let built = serialize(&built);
            if built == stored {
                report.equal += 1;
                report.equal_names.push(facts.name.clone());
            } else {
                report.different.push(format!(
                    "{kind_name} {} ({name}): {}",
                    facts.name,
                    first_difference(&built, &stored)
                ));
            }
        }
    }
    report
}

#[test]
fn the_entry_of_every_catalog_and_document_is_rebuilt_from_its_descriptor() {
    for name in ["pristine", "c2", "d_after"] {
        let snap = lab_snap!(name);
        let report = check(&snap);
        eprintln!(
            "{name}: {} objects, {} entries equal, {} refused, {} different",
            report.checked,
            report.equal,
            report.refused.values().sum::<usize>(),
            report.different.len()
        );
        for (reason, count) in &report.refused {
            eprintln!("  refused {count}: {reason}");
        }
        for difference in report.different.iter().take(12) {
            eprintln!("  DIFFERENT {difference}");
        }
        assert!(report.different.is_empty(), "{name}");
        // the objects of the native cases are among the covered ones
        let native_case = match name {
            "c2" => Some("ДемоНовыйСправочник"),
            "d_after" => Some("ДемоНовыйДокумент"),
            _ => None,
        };
        if let Some(object) = native_case {
            assert!(
                report.equal_names.iter().any(|n| n == object),
                "{object} is not rebuilt"
            );
        }
        assert!(
            report.equal >= 100,
            "{name}: only {} entries rebuilt",
            report.equal
        );
        assert_eq!(
            report.equal + report.refused.values().sum::<usize>(),
            report.checked
        );
    }
}

/// The names of the builder's own refusals must not hide an object: the corpus is fully covered or
/// refused by a reason. (Filled in when the builder is complete.)
#[allow(dead_code)]
fn row_of(snap: &Snap, short: &str) -> Vec<u8> {
    snap.params(row_name(short)).unwrap()
}

// ---------------------------------------------------------------------------------------------
// synthetic: what the builder refuses (no lab)
// ---------------------------------------------------------------------------------------------

mod synthetic {
    use super::*;
    use crate::metadata_model::brace::Brace;
    use crate::restructure::caches::members::{Member, SectionMember};
    use crate::restructure::entry::subtable;

    const SECTION: &str = "11111111-1111-1111-1111-111111111111";
    const ATTRIBUTE: &str = "22222222-2222-2222-2222-222222222222";
    const DOCUMENT_REF: &str = "33333333-3333-3333-3333-333333333333";
    const CATALOG_REF: &str = "44444444-4444-4444-4444-444444444444";

    fn names() -> DbNames {
        DbNames::parse(
            format!(
                "{{12,{{3,{{{SECTION},\"VT\",10}},{{{SECTION},\"LineNo\",11}},{{{ATTRIBUTE},\"Fld\",12}}}}}}"
            )
            .as_bytes(),
        )
        .unwrap()
    }

    fn refs() -> RefTables {
        RefTables::default()
            .with_table(
                "a1111111-0000-0000-0000-000000000001",
                DOCUMENT_REF,
                "Document41",
            )
            .with_table(
                "a1111111-0000-0000-0000-000000000002",
                CATALOG_REF,
                "Reference7",
            )
    }

    fn section(type_id: &str) -> SectionMember {
        SectionMember {
            uuid: SECTION.to_owned(),
            name: "Товары".to_owned(),
            synonyms: Vec::new(),
            attributes: vec![Member {
                uuid: ATTRIBUTE.to_owned(),
                name: "Основание".to_owned(),
                synonyms: Vec::new(),
                pattern: Brace::List(vec![
                    Brace::str("Pattern"),
                    Brace::List(vec![Brace::str("#"), Brace::atom(type_id)]),
                ]),
                usage: None,
                indexing: Some(0),
            }],
        }
    }

    #[test]
    fn a_document_reference_in_the_section_of_a_document_is_refused() {
        let error = subtable(
            &names(),
            &refs(),
            Kind::Document,
            "Document5",
            &section(DOCUMENT_REF),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("refers to a document"),
            "{error:#}"
        );
    }

    #[test]
    fn the_same_reference_in_a_catalog_and_a_catalog_reference_in_a_document_are_built() {
        let built = subtable(
            &names(),
            &refs(),
            Kind::Catalog,
            "Reference5",
            &section(DOCUMENT_REF),
        )
        .unwrap();
        assert!(serialize(&built).contains("\"Document41\""));
        let built = subtable(
            &names(),
            &refs(),
            Kind::Document,
            "Document5",
            &section(CATALOG_REF),
        )
        .unwrap();
        let text = serialize(&built);
        assert!(
            text.contains("\"VT10\"")
                && text.contains("\"LineNo11\"")
                && text.contains("\"Reference7\"")
        );
    }
}
