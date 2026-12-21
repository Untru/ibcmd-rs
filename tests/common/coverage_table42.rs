//! Synthetic variations of the platform-retained Table 49 in a revision 42 form.
//! Restoring pairs of columns exercises the observed record lengths. The original
//! column definitions are unknown, so these cases stay outside platform_proven.

use super::coverage_paths;
use ibcmd_core::artifact::ProfileId;
use ibcmd_form_body::{
    form_body::{FormParseContext, extract_form_body_xml_from_body_timed},
    parse_form_body_plain,
};
use ibcmd_form_writer::form::xml_2_21_writer::apply_xml_2_21_upgrade_defaults;
use ibcmd_metadata_model::metadata_model::xml::{Element, parse_element_tree};
use ibcmd_restructure::brace::{Brace, parse_row, serialize};
use std::fs;

fn members<'a>(mut node: &'a mut Brace, path: &[usize]) -> &'a mut Vec<Brace> {
    for &slot in path {
        node = &mut node.as_list_mut().unwrap()[slot];
    }
    node.as_list_mut().unwrap()
}

fn add_columns(body: &mut Brace, donor: &Brace, count: usize) {
    // Copy just the stored field and its class. The donor's Object.Code
    // reference would mean Filter on a dynamic list, so bind by field-map id.
    let class = donor.at(&[1, 28]).unwrap();
    let label = donor.at(&[1, 29]).unwrap();
    assert_eq!(label.at(&[0]), Some(&Brace::atom(33)));
    let mut children = vec![Brace::atom(count)];
    let mut select = Vec::new();
    let settings = members(body, &[3, 2, 14]);
    assert_eq!(settings[2], Brace::str("QueryText"));
    for i in 0..count {
        let value = format!("Value{}", i + 1);
        let name = format!("Column{}", i + 1);
        let id = 17 + i * 3; // the table and its service items use ids through 16
        let mut field = label.clone();
        members(&mut field, &[1])[0] = Brace::atom(id);
        members(&mut field, &[])[7] = Brace::str(&name);
        members(&mut field, &[12, 2])[0] = Brace::atom(i + 1);
        for (slot, child_id, suffix) in [
            (43, id + 1, "КонтекстноеМеню"),
            (53, id + 2, "РасширеннаяПодсказка"),
        ] {
            members(&mut field, &[slot, 1])[0] = Brace::atom(child_id);
            members(&mut field, &[slot])[6] = Brace::str(format!("{name}{suffix}"));
        }
        children.extend([class.clone(), field]);
        select.push(format!("{} AS {value}", i + 1));
        settings.extend([
            Brace::str(format!("FieldsMapItemId{i}")),
            Brace::list(vec![Brace::str("N"), Brace::atom(i + 1)]),
            Brace::str(format!("FieldsMapItemName{i}")),
            Brace::list(vec![Brace::str("S"), Brace::str(value)]),
        ]);
    }
    settings[1] = Brace::atom((settings.len() - 2) / 2);
    members(&mut settings[3], &[])[1] = Brace::str(format!("SELECT {}", select.join(", ")));

    // In this pinned record the 12 property pairs, events, command set,
    // context menu and command bar precede the empty child count at 86.
    let table = members(body, &[1, 27]);
    assert_eq!(table[0], Brace::atom(49));
    assert_eq!(table[55], Brace::atom(12));
    assert_eq!(table[86], Brace::atom(0));
    table.splice(86..=86, children);
}

fn export(body: &Brace, version: &str) -> Element {
    let parsed = parse_form_body_plain(&serialize(body)).unwrap();
    let xml = extract_form_body_xml_from_body_timed(
        &parsed,
        &FormParseContext::new(
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            None,
            None,
        )
        .with_dcs_profiles(
            ProfileId::parse("provider:mssql-legacy").unwrap(),
            ProfileId::parse(&format!("xml-{version}")).unwrap(),
        ),
        None,
    )
    .expect("export the synthetic stored form");
    let xml = if version == "2.21" {
        apply_xml_2_21_upgrade_defaults(xml).unwrap()
    } else {
        xml
    };
    parse_element_tree(xml.as_bytes()).unwrap()
}

#[test]
fn synthetic_table49_columns_keep_their_bindings_and_dynamic_list_properties() {
    for (build, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
        let root = coverage_paths::root().join("coverage").join(build);
        let set = root.join("corpus-legacy-dynamic-table42");
        let source = parse_row(&fs::read(set.join("input/body.txt")).unwrap()).unwrap();
        assert_eq!(source.at(&[1, 0]), Some(&Brace::atom(42)));
        let path = root.join("corpus-legacy-object-bindings46/input/label-code.txt");
        let donor = parse_row(&fs::read(path).unwrap()).unwrap();
        for (count, length) in [(1, 118), (4, 124), (5, 126)] {
            let mut body = source.clone();
            add_columns(&mut body, &donor, count);
            assert_eq!(members(&mut body, &[1, 27]).len(), length);
            let form = export(&body, version);
            let mode = if version == "2.21" {
                "LockOwner"
            } else {
                "LockOwnerWindow"
            };
            assert_eq!(form.child_text("WindowOpeningMode"), Some(mode));
            let table = form.path(&["ChildItems", "Table"]).unwrap();
            assert_eq!(table.attr("name"), Some("Probe"));
            for (key, value) in [
                ("DataPath", "Rows"),
                ("ChoiceFoldersAndItems", "Folders"),
                ("RestoreCurrentRow", "false"),
                ("ShowRoot", "true"),
                ("AllowRootChoice", "true"),
            ] {
                assert_eq!(table.child_text(key), Some(value), "{build}/{length}/{key}");
            }
            let columns = &table.child("ChildItems").unwrap().children;
            assert_eq!(columns.len(), count, "{build}/{length}");
            for (i, column) in columns.iter().enumerate() {
                assert_eq!(column.name, "LabelField");
                assert_eq!(column.attr("name").unwrap(), format!("Column{}", i + 1));
                assert_eq!(
                    column.child_text("DataPath").unwrap(),
                    format!("Rows.Value{}", i + 1),
                    "{build}/{length}"
                );
            }
        }
    }
}
