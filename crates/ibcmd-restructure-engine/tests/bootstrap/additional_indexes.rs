use super::*;

#[test]
fn initial_catalog_additional_index_preserves_new_generation_schema() {
    use ibcmd_restructure::{brace::Brace, schema::TableView};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = object_input(profile, false, Some(1));
        let baseline = plan(&input, &opts).unwrap();
        let owner = descriptor_names(&input, "Catalog").remove(0);
        let asset = format!("{owner}.1d");
        let identity = Uuid::from_u128(0x1add).to_string();
        let body = format!(
            concat!(
                "\u{feff}{{1,{{1,{{\"#\",4b3b32e1-14f6-4ce8-b4c4-1bc85a74237e,",
                "{{1,{identity},{{2,{{\"#\",07c5e7a4-56de-47f1-9895-724a499e8a8c,{{1,{{-2}}}}}},",
                "{{\"#\",07c5e7a4-56de-47f1-9895-724a499e8a8c,{{1,{{-3}}}}}}}},",
                "{{0}},\"GeneratedIndex\",{{0,{owner}}},1,00000000-0000-0000-0000-000000000000}}}}}}}}"
            ),
            identity = identity,
            owner = owner
        );
        input
            .staged_rows
            .insert(asset.clone(), deflate(body.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let staged = input.staged_rows.clone();
        let result = plan(&input, &opts).unwrap();
        assert_eq!(input.staged_rows, staged);
        assert!(result.asset_rows.contains(&asset));
        assert_eq!(result.names, baseline.names);
        let number = result.names.number_of(&owner, "Reference").unwrap();
        let table = format!("Reference{number}");
        let position = baseline.schema.position(&table).unwrap();
        let mut expected = baseline.schema.tables().to_vec();
        let old = expected[position].as_list_mut().unwrap();
        let indexes = old[6].as_list_mut().unwrap();
        indexes.push(Brace::List(vec![
            Brace::str("Additional1"),
            Brace::num(0),
            Brace::List(vec![
                Brace::num(2),
                Brace::str("Code"),
                Brace::str("Description"),
            ]),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0),
            Brace::List(vec![Brace::num(0)]),
            Brace::num(1),
            Brace::num(1),
        ]));
        indexes[0] = Brace::num((indexes.len() - 1) as i64);
        old[13] = Brace::num(1);
        old.extend([
            Brace::str("NewGen.AdditionalIndexes"),
            Brace::str("Additional1"),
        ]);
        assert_eq!(result.schema.tables(), expected);
        let view = TableView::new(&expected[position]).unwrap();
        assert_eq!(view.indexes().unwrap().last().unwrap().name, "Additional1");
        let mut changed = expected[position].clone();
        let fields = view.fields().unwrap();
        let mut new_field = fields.iter().find(|f| f.name == "Code").unwrap().clone();
        new_field.name = "Fld1234".into();
        ibcmd_restructure::schema::insert_field(&mut changed, fields.len(), &new_field).unwrap();
        ibcmd_restructure::schema::add_field_indexes(&mut changed, &new_field.name, false).unwrap();
        let reordered = TableView::new(&changed).unwrap().indexes().unwrap();
        assert_eq!(reordered[reordered.len() - 2].name, "ByFieldFld1234");
        assert_eq!(reordered.last().unwrap().name, "Additional1");
        // Native File keeps this declaration in DBSchema but does not create a
        // corresponding physical index. The portable initial table plan must
        // not add a regular immediate index for this new-generation entry.
        assert_eq!(result.created_tables, baseline.created_tables);
        for row in result.params.iter().filter(|row| row.name.ends_with(".si")) {
            let prior = baseline
                .params
                .iter()
                .find(|prior| prior.name == row.name)
                .unwrap();
            assert_eq!(
                inflate(&row.bytes).unwrap(),
                inflate(&prior.bytes).unwrap(),
                "{}",
                row.name
            );
        }
        // The compiler encodes Ref as a standard key. The physical
        // catalog column is ID on both storage profiles.
        let by_reference = body.replace("{-2}", "{-8}");
        input
            .staged_rows
            .insert(asset.clone(), deflate(by_reference.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let referenced = plan(&input, &opts).unwrap();
        let by_ref_table = TableView::new(&referenced.schema.tables()[position]).unwrap();
        let indexes = by_ref_table.indexes().unwrap();
        assert_eq!(indexes.last().unwrap().fields, ["ID", "Description"]);
        assert_eq!(referenced.created_tables, baseline.created_tables);
        for wrong in [
            body.replace("{-2}", "{-4}"),
            body.replace("{-2}", "{-5}"),
            body.replace("{-2}", "{-6}"),
            body.replace(&identity, &identity.replace('-', "")),
            body.replace(&identity, &format!("urn:uuid:{identity}")),
            body.replace(
                "00000000-0000-0000-0000-000000000000",
                "00000000000000000000000000000000",
            ),
            body.replace(&owner, &owner.to_ascii_uppercase()),
            body.replace(&owner, &Uuid::from_u128(0x1337).to_string()),
            body.replace("{-2}", "{-999}"),
            body.replacen("{2,", "{3,", 1),
        ] {
            input
                .staged_rows
                .insert(asset.clone(), deflate(wrong.as_bytes()).unwrap());
            regenerate_versions(&mut input);
            assert!(plan(&input, &opts).is_err(), "{wrong}");
        }
    }
}

#[test]
fn initial_multi_additional_indexes_bind_includes_and_refuse_incoherent_schema() {
    use ibcmd_restructure::{
        brace::{Brace, serialize_row},
        schema::{TableView, declared_indexes_lossless},
    };
    let list = |items| Brace::List(items);
    let atom = |value: &str| Brace::atom(value);
    let standard = |code| {
        list(vec![
            Brace::str("#"),
            atom("07c5e7a4-56de-47f1-9895-724a499e8a8c"),
            list(vec![Brace::num(1), list(vec![Brace::num(code)])]),
        ])
    };
    let owned = |id: &str| {
        list(vec![
            Brace::str("#"),
            atom("07c5e7a4-56de-47f1-9895-724a499e8a8c"),
            list(vec![Brace::num(1), list(vec![Brace::num(0), atom(id)])]),
        ])
    };
    let counted = |mut values: Vec<Brace>| {
        values.insert(0, Brace::num(values.len() as i64));
        list(values)
    };
    let record = |owner: &str, id: &str, name: &str, keys: Vec<Brace>, includes: Vec<Brace>| {
        list(vec![
            Brace::str("#"),
            atom("4b3b32e1-14f6-4ce8-b4c4-1bc85a74237e"),
            list(vec![
                Brace::num(1),
                atom(id),
                counted(keys),
                counted(includes),
                Brace::str(name),
                list(vec![Brace::num(0), atom(owner)]),
                Brace::num(1),
                atom("00000000-0000-0000-0000-000000000000"),
            ]),
        ])
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            Some(MemberSource {
                line_length: 9,
                full_types: false,
            }),
        );
        let baseline = plan(&input, &opts).unwrap();
        let owner = descriptor_names(&input, "Catalog").remove(0);
        let member = Uuid::from_u128(1001).to_string();
        let key = format!("{owner}.1d");
        let first = record(
            &owner,
            "ea2433a9-b6ff-5c7f-b904-4d487f959e14",
            "IndexA",
            vec![standard(-2), standard(-3)],
            vec![],
        );
        let second = record(
            &owner,
            "11111111-1111-4111-8111-111111111111",
            "IndexB",
            vec![owned(&member)],
            vec![standard(-7)],
        );
        let body = list(vec![
            Brace::num(1),
            counted(vec![first.clone(), second.clone()]),
        ]);
        input
            .staged_rows
            .insert(key.clone(), deflate(&serialize_row(&body)).unwrap());
        regenerate_versions(&mut input);
        let result = plan(&input, &opts).unwrap();
        let number = result.names.number_of(&owner, "Reference").unwrap();
        let field = format!("Fld{}", result.names.number_of(&member, "Fld").unwrap());
        let position = result
            .schema
            .position(&format!("Reference{number}"))
            .unwrap();
        let schema = &result.schema.tables()[position];
        let table = TableView::new(schema).unwrap();
        assert_eq!(
            table.additional_index_names().unwrap(),
            ["Additional1", "Additional2"]
        );
        assert_eq!(
            table.indexes().unwrap().last().unwrap().fields,
            [field.as_str()]
        );
        let items = schema.as_list().unwrap();
        assert_eq!(
            &items[13..],
            [
                Brace::num(1),
                Brace::str("NewGen.AdditionalIndexes"),
                Brace::str("Additional1,Additional2")
            ]
        );
        let added = items[6]
            .as_list()
            .unwrap()
            .last()
            .unwrap()
            .as_list()
            .unwrap();
        assert_eq!(added[6], list(vec![Brace::num(1), Brace::str("Marked")]));
        assert_eq!(result.created_tables, baseline.created_tables);
        assert_eq!(
            declared_indexes_lossless(&table, None).unwrap(),
            declared_indexes_lossless(&baseline.schema.view(position).unwrap(), None).unwrap()
        );

        let mut swapped = schema.clone();
        let entries = swapped.as_list_mut().unwrap()[6].as_list_mut().unwrap();
        let first_deferred = entries.len() - 2;
        entries.swap(first_deferred, first_deferred - 1);
        assert!(
            TableView::new(&swapped).is_err(),
            "deferred indexes must follow ordinary indexes"
        );

        // A stored logical schema must not be able to suppress an ordinary
        // physical index or silently publish dangling deferred references.
        let mut bad = schema.clone();
        let table_items = bad.as_list_mut().unwrap();
        let deferred = table_items[6]
            .as_list_mut()
            .unwrap()
            .last_mut()
            .unwrap()
            .as_list_mut()
            .unwrap();
        deferred[2] = list(vec![Brace::num(1), Brace::str("DoesNotExist")]);
        assert!(TableView::new(&bad).is_err());
        let mut bad = schema.clone();
        bad.as_list_mut().unwrap().truncate(14);
        bad.as_list_mut().unwrap()[13] = Brace::num(0);
        assert!(TableView::new(&bad).is_err());
        let mut bad = schema.clone();
        let table_items = bad.as_list_mut().unwrap();
        table_items[15] = Brace::str("ByPredefinedIDNotUniq,Additional2");
        let indexes = table_items[6].as_list_mut().unwrap();
        let regular = indexes[1].as_list_mut().unwrap();
        regular[7] = Brace::num(1);
        regular[8] = Brace::num(1);
        assert!(TableView::new(&bad).is_err());
        let mut bad = schema.clone();
        let deferred = bad.as_list_mut().unwrap()[6]
            .as_list_mut()
            .unwrap()
            .last_mut()
            .unwrap()
            .as_list_mut()
            .unwrap();
        deferred[6] = list(vec![Brace::num(1), Brace::str(&field)]);
        assert!(TableView::new(&bad).is_err());
        let wrong_member = record(
            &owner,
            "11111111-1111-4111-8111-111111111111",
            "IndexB",
            vec![owned(&member.to_ascii_uppercase())],
            vec![],
        );
        let body = list(vec![
            Brace::num(1),
            counted(vec![first.clone(), wrong_member]),
        ]);
        input
            .staged_rows
            .insert(key.clone(), deflate(&serialize_row(&body)).unwrap());
        regenerate_versions(&mut input);
        assert!(plan(&input, &opts).is_err());
        let duplicate = record(
            &owner,
            "EA2433A9-B6FF-5C7F-B904-4D487F959E14",
            "IndexB",
            vec![owned(&member)],
            vec![],
        );
        let body = list(vec![Brace::num(1), counted(vec![first, duplicate])]);
        input
            .staged_rows
            .insert(key, deflate(&serialize_row(&body)).unwrap());
        regenerate_versions(&mut input);
        assert!(plan(&input, &opts).is_err());
    }
}
