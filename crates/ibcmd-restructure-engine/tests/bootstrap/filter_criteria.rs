use super::*;
use ibcmd_restructure::service_cache::{CACHE_0B698DCD, rows};

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Reference,
    Standalone,
    Content,
    Multiline,
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/FilterCriteria"
    ));
    let mut paths = std::fs::read_dir(&public)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "xml"))
        .collect::<Vec<_>>();
    paths.sort();
    assert_eq!(paths.len(), 2);
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap();
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<FilterCriterion>{name}</FilterCriterion></ChildObjects>"),
            )
            .into_bytes();
        let mut xml = std::fs::read_to_string(&path).unwrap();
        if matches!(mode, Mode::Standalone | Mode::Content | Mode::Multiline) {
            let marker = "<v8:Type>cfg:DocumentRef.CovRecorder</v8:Type>";
            assert_eq!(xml.matches(marker).count(), 1);
            xml = xml.replace(marker, "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>");
        }
        if matches!(mode, Mode::Multiline) && name == "CovTemplate" {
            xml=xml.replace("<ListPresentation/>","<ListPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Line one\nLine two</v8:content></v8:item></ListPresentation>")
                .replace("<Explanation/>","<Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Line alpha&#13;\nLine beta</v8:content></v8:item></Explanation>");
        }
        if matches!(mode, Mode::Content) {
            assert_eq!(xml.matches("<Content/>").count(), 1);
            let members = if name == "CovTemplate" {
                vec![
                    "Catalog.CovTemplate.Attribute.OwnText",
                    "Document.CovTemplate.Attribute.OwnText",
                ]
            } else {
                vec![
                    "Catalog.CovTemplate.TabularSection.Rows.Attribute.LineText",
                    "Document.CovTemplate.Attribute.OwnText",
                ]
            };
            let content = members
                .iter()
                .map(|member| format!("<xr:Item xsi:type=\"xr:MDObjectRef\">{member}</xr:Item>"))
                .collect::<String>();
            xml = xml.replace("<Content/>", &format!("<Content>{content}</Content>"));
        }
        files.push((
            source
                .join("FilterCriteria")
                .join(path.file_name().unwrap()),
            Arc::new(xml.into_bytes()),
        ));
    }
}

#[test]
fn empty_content_filters_publish_all_measured_cache_consequences() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for mode in [Mode::Reference, Mode::Standalone] {
            let standalone = matches!(mode, Mode::Standalone);
            let build = |filters| {
                member_source_input(
                    profile,
                    false,
                    (!standalone).then_some(1),
                    !standalone,
                    MemberSource {
                        registry_cohort: (!standalone).then_some(false),
                        common_form: !standalone,
                        common_resources: (!standalone).then_some(common_resources::Case::Mixed),
                        filter_criteria: filters,
                        ..Default::default()
                    },
                )
            };
            let before = plan(&build(None), &options).unwrap();
            let after = plan(&build(Some(mode)), &options)
                .unwrap_or_else(|e| panic!("{profile:?} standalone={standalone}: {e:#}"));
            assert_eq!(after.schema.to_text(), before.schema.to_text());
            assert_eq!(after.created_tables.len(), before.created_tables.len());
            assert_eq!(after.initial_rows, before.initial_rows);
            let row = |name| {
                inflate(&after.params.iter().find(|r| r.name == name).unwrap().bytes).unwrap()
            };
            let expected = if standalone {
                "74c10a15105b8c2b2c76fa6deaddf45acf3654b3497d510b6aa5deed8e16854e"
            } else {
                // The existing local test builder gives CovRecorder a
                // synthetic Ref identity ending fed102. The two-platform
                // raw native replay additionally checks the measured
                // reference identity without substituting any bytes.
                "5f4066c7ed28022c7d437d6ee4e34eab98a4a5c128fbfed55a96447cf752642c"
            };
            assert_eq!(
                format!("{:x}", Sha256::digest(row(CACHE_0B698DCD))),
                expected,
                "{}",
                String::from_utf8_lossy(&row(CACHE_0B698DCD))
            );
            if standalone {
                assert_eq!(after.names.max, before.names.max + 1);
                assert!(
                    after
                        .params
                        .iter()
                        .any(|r| r.name == ibcmd_restructure::service_cache::DB_NAMES)
                );
                assert_eq!(
                    format!("{:x}", Sha256::digest(row(rows::TYPE_INDEX))),
                    "0d1a011a003ceb1eb7b4e4b3364e80b54366658dc2caf6ac8faeb17d2c6e6651"
                );
                assert_eq!(
                    format!("{:x}", Sha256::digest(row(rows::NAMES_TABLES))),
                    "7a40a4c163815669f7234b8f1d60e9177929c5be751c49dff3739cd487f02ef8"
                );
            } else {
                assert_eq!(after.names, before.names);
            }
        }
    }
}

#[test]
fn filter_presentation_hash_insertion_precedes_catalog_document_and_enum() {
    use ibcmd_restructure_engine::restructure::caches::{
        order::iteration_order,
        root::{Collection, kind_of_class},
        synonyms::{initial_insertion_order, insertion_order},
    };
    let filter1 = "00000007-0000-4000-8000-0000000000d2";
    let filter2 = "0000000f-0000-4000-8000-0000000000d3";
    let enumeration = "a20171ea-e74d-58f0-bf46-03f04f3b6a3b";
    for (catalog, document, want) in [
        (
            "e2febc47-2d9f-5ec9-b443-4206d78615a7",
            "56bacdb0-f66e-5b95-8b34-fa7e99a32298",
            0,
        ),
        (
            "17af7d5b-d70f-5d41-b57b-9e0f4b0b05c4",
            "458143c4-ae00-5c66-bfca-6302004e5e56",
            1,
        ),
    ] {
        let collections = [
            ("cf4abea6-37b2-11d4-940f-008048da11f9", vec![catalog]),
            ("061d872a-5787-460e-95ac-ed74ea3a3e84", vec![document]),
            ("f6a80749-5ad7-400b-8519-39dc5dff2542", vec![enumeration]),
            (
                "3e7bfcc0-067d-11d6-a3c7-0050bae0a776",
                vec![filter1, filter2],
            ),
        ]
        .into_iter()
        .map(|(class, ids)| Collection {
            class: class.to_owned(),
            objects: ids.into_iter().map(str::to_owned).collect(),
        })
        .collect::<Vec<_>>();
        let keys = [catalog, document, enumeration, filter1, filter2]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert!(insertion_order(&keys, &collections, &kind_of_class).is_err());
        let insertion = initial_insertion_order(&keys, &collections, &kind_of_class).unwrap();
        let stored = iteration_order(insertion).unwrap();
        let expected = if want == 0 {
            vec![catalog, filter2, filter1, document, enumeration]
        } else {
            vec![filter2, filter1, catalog, document, enumeration]
        };
        assert_eq!(stored, expected);
    }
}

#[test]
fn existing_filter_presentation_does_not_admit_unmeasured_incremental_cache_writes() {
    use ibcmd_restructure_engine::restructure::caches::{
        root::{Collection, kind_of_class},
        synonyms::{Section, Synonyms},
    };
    let filter = "bbfe4447-e9df-5c29-a6a3-9be12b5b2f0b";
    let catalog = "e2febc47-2d9f-5ec9-b443-4206d78615a7";
    let collections = [
        Collection {
            class: "cf4abea6-37b2-11d4-940f-008048da11f9".into(),
            objects: vec![catalog.into()],
        },
        Collection {
            class: "3e7bfcc0-067d-11d6-a3c7-0050bae0a776".into(),
            objects: vec![filter.into()],
        },
    ];
    let localized = vec![("ru".into(), "Existing filter".into())];
    let mut cache = Synonyms {
        sections: vec![Section { entries: vec![] }; 8],
    };
    cache.sections[1]
        .entries
        .push((filter.into(), Synonyms::value(&localized)));
    let before = cache.clone();
    assert!(
        cache
            .add_object(
                "ListPresentation",
                catalog,
                &localized,
                &collections,
                &kind_of_class
            )
            .is_err(),
        "existing incremental cache with a filter owner remains outside the measured initial planner"
    );
    assert_eq!(cache, before);
}

#[test]
fn filter_multiline_presentations_preserve_native_crlf_and_explicit_cr() {
    use ibcmd_restructure_engine::restructure::caches::synonyms::Synonyms;
    let owner = "bbfe4447-e9df-5c29-a6a3-9be12b5b2f0b";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                filter_criteria: Some(Mode::Multiline),
                ..Default::default()
            },
        );
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let row = result
            .params
            .iter()
            .find(|r| r.name == rows::SYNONYMS)
            .unwrap();
        let cache = Synonyms::parse(&inflate(&row.bytes).unwrap()).unwrap();
        for (section, text) in [
            (1, "Line one\r\nLine two"),
            (7, "Line alpha\r\r\nLine beta"),
        ] {
            assert_eq!(
                cache.sections[section].entries,
                vec![(owner.into(), Synonyms::value(&[("ru".into(), text.into())]))]
            );
        }
    }
}

#[test]
fn filter_criteria_reject_unrepresented_physical_consequences_and_generated_aliases() {
    use ibcmd_metadata_model::metadata_model::export::object_names;
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    let first = "bbfe4447-e9df-5c29-a6a3-9be12b5b2f0b";
    let second = "e0ca5dfd-035b-57d5-954a-354c1545d456";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                filter_criteria: Some(Mode::Standalone),
                ..Default::default()
            },
        );
        plan(&input, &opts).unwrap();
        let plain = String::from_utf8(inflate(&input.staged_rows[first]).unwrap()).unwrap();
        let a = object_names(
            "FilterCriterion",
            &parse_row_strict(plain.as_bytes()).unwrap(),
        )
        .unwrap();
        let b = object_names(
            "FilterCriterion",
            &parse_row_strict(&inflate(&input.staged_rows[second]).unwrap()).unwrap(),
        )
        .unwrap();
        for replacement in [
            &a.types[1].value_id,
            &b.types[0].type_id,
            &a.uuid,
            &ibcmd_restructure::service_cache::ALL_REFERENCE_TYPE_SET.to_owned(),
        ] {
            let mut bad = input.clone();
            let changed = plain.replace(&a.types[0].type_id, replacement);
            assert_ne!(changed, plain);
            bad.staged_rows
                .insert(first.to_owned(), deflate(changed.as_bytes()).unwrap());
            assert!(plan(&bad, &opts).is_err());
        }
        let mut invalid = input.clone();
        let marker = r#"{"S",12,1}"#;
        assert_eq!(plain.matches(marker).count(), 1);
        let opaque = r##"{"#",00000000-0000-0000-0000-000000abc987}"##;
        let mut valid = input.clone();
        valid.staged_rows.insert(
            first.to_owned(),
            deflate(plain.replace(marker, opaque).as_bytes()).unwrap(),
        );
        let accepted = plan(&valid, &opts).unwrap();
        let cache = accepted
            .params
            .iter()
            .find(|row| row.name == CACHE_0B698DCD)
            .unwrap();
        assert_eq!(
            String::from_utf8(inflate(&cache.bytes).unwrap())
                .unwrap()
                .matches(opaque)
                .count(),
            1
        );
        invalid.staged_rows.insert(
            first.to_owned(),
            deflate(plain.replace(marker, r##"{"#",not-a-uuid}"##).as_bytes()).unwrap(),
        );
        assert!(plan(&invalid, &opts).is_err());
        let mut invalid = input.clone();
        let mut desc = parse_row_strict(plain.as_bytes()).unwrap();
        desc.as_list_mut().unwrap().push(Brace::num(123));
        invalid
            .staged_rows
            .insert(first.to_owned(), deflate(&serialize_row(&desc)).unwrap());
        assert!(plan(&invalid, &opts).is_err());
        let mut invalid = input.clone();
        invalid.staged_rows.insert(
            format!("{first}.0"),
            ibcmd_module_blob::pack_module_blob_bytes_base_free(
                b"Procedure Probe()\nEndProcedure\n",
                None,
            )
            .unwrap()
            .blob,
        );
        regenerate_versions(&mut invalid);
        assert!(
            format!("{:#}", plan(&invalid, &opts).unwrap_err())
                .contains("unmeasured auxiliary asset")
        );
    }
}

#[test]
fn filter_content_declares_main_and_tabular_indexes_once() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let with_content = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                line_length: Some(5),
                registry_cohort: Some(false),
                filter_criteria: Some(Mode::Content),
                ..Default::default()
            },
        );
        let result = plan(&with_content, &opts).unwrap();
        let catalog = Uuid::from_u128(1001).to_string();
        let document = Uuid::from_u128(2001).to_string();
        let section = Uuid::from_u128(10005).to_string();
        assert!(result.names.number_of(&catalog, "ByField").is_none());
        assert!(result.names.number_of(&document, "ByField").is_some());
        assert!(result.names.number_of(&section, "ByField").is_none());
        assert_eq!(
            result
                .names
                .entries
                .iter()
                .filter(|entry| entry.uuid == document && entry.kind == "ByField")
                .count(),
            1
        );
        for (member, unique) in [(&catalog, true), (&document, true), (&section, false)] {
            let number = result.names.number_of(member, "Fld").unwrap();
            let column = format!("_Fld{number}");
            let indexes = result
                .created_tables
                .iter()
                .flat_map(|table| &table.indexes)
                .filter(|index| index.columns.first() == Some(&column))
                .collect::<Vec<_>>();
            assert_eq!(indexes.len(), 1, "{column}");
            assert_eq!(indexes[0].unique, unique);
        }
        let row = result
            .params
            .iter()
            .find(|row| row.name == CACHE_0B698DCD)
            .unwrap();
        let bytes = inflate(&row.bytes).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        for id in [&catalog, &document, &section] {
            assert!(text.contains(id), "missing filter membership {id}");
        }

        // The native controls reject a string qualifier mismatch even
        // though the member and criterion have the same scalar type.
        let first = "bbfe4447-e9df-5c29-a6a3-9be12b5b2f0b";
        let plain = String::from_utf8(inflate(&with_content.staged_rows[first]).unwrap()).unwrap();
        let altered = plain.replace("{\"S\",12,1}", "{\"S\",13,1}");
        assert_ne!(plain, altered);
        let mut invalid = with_content.clone();
        invalid
            .staged_rows
            .insert(first.to_owned(), deflate(altered.as_bytes()).unwrap());
        assert!(format!("{:#}", plan(&invalid, &opts).unwrap_err()).contains("incompatible type"));

        // The descriptor reference may resolve to a metadata identity, but
        // it must also bind to a represented physical member.
        let replaced = plain.replace(&catalog, "e0ca5dfd-035b-57d5-954a-354c1545d456");
        assert_ne!(plain, replaced);
        let mut invalid = with_content.clone();
        invalid
            .staged_rows
            .insert(first.to_owned(), deflate(replaced.as_bytes()).unwrap());
        assert!(plan(&invalid, &opts).is_err());
    }
}
