//! The ExternalDataSource layout is `ibcmd-metadata-model`'s
//! `metadata_model::external_data_source`. Its tests stay here: they build
//! their sources with the root's generated-configuration fixture
//! (`tests/common/eds_generated.rs`), which reads the root's compiler and
//! profile registry.

#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "the root's tests read it; outside them its one reader, the exporter, names the crate"
    )
)]
pub(crate) use ibcmd_metadata_model::metadata_model::external_data_source::{
    decode, export_source, names, source_family,
};

// What the tests below import from their module (`use super::*`), as the
// layout's own module imports it.
#[cfg(test)]
use super::DescriptorContext;
#[cfg(test)]
use super::brace::{Brace, NIL_UUID, parse_row};
#[cfg(test)]
use super::export::NameIndex;
#[cfg(test)]
use anyhow::Result;
#[cfg(test)]
use ibcmd_metadata_model::metadata_model::external_data_source::parse;
#[cfg(test)]
use ibcmd_restructure::brace_list;
#[cfg(test)]
use ibcmd_schema::external_data_source as schema;

#[cfg(test)]
pub(crate) mod generated {
    use crate as product;
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/common/eds_generated.rs"
    ));
}

#[cfg(test)]
mod tests {
    use super::super::brace::{serialize, serialize_row};
    use super::super::{compile_descriptor, index::ConfigIndex};
    use super::generated as fixture;
    use super::*;
    use ibcmd_metadata_blob::MetadataSourceContext;
    use std::path::{Path, PathBuf};

    fn context(version: &str) -> DescriptorContext {
        DescriptorContext {
            root: PathBuf::from("."),
            index: ConfigIndex::default(),
            source: MetadataSourceContext::new(PathBuf::from(".")),
            version: version.into(),
        }
    }
    fn compile(xml: &str, version: &str) -> Result<Brace> {
        parse_row(&compile_descriptor(
            schema::KIND,
            Path::new("ExternalDataSources/Source435.xml"),
            xml.as_bytes(),
            &context(version),
        )?)
    }
    fn set(row: &mut Brace, path: &[usize], value: Brace) {
        let mut node = row;
        for slot in path {
            node = &mut node.as_list_mut().unwrap()[*slot];
        }
        *node = value;
    }

    #[test]
    fn inherited_and_scoped_namespace_aliases_keep_exact_descriptor_both_dialects() {
        for version in ["2.20", "2.21"] {
            let source = fixture::external_data_source(version, "Automatic", [2, 0, 1]);
            let descriptor = |xml: &str, dialect: &str| {
                compile_descriptor(
                    schema::KIND,
                    Path::new("ExternalDataSources/Source435.xml"),
                    xml.as_bytes(),
                    &context(dialect),
                )
            };
            let expected = descriptor(&source, version).unwrap();
            let readable = source
                .replace("xmlns:xr=", "xmlns:r=")
                .replace("<xr:", "<r:")
                .replace("</xr:", "</r:");
            let core = source
                .replace("xmlns:v8=", "xmlns:d=")
                .replace("<v8:", "<d:")
                .replace("</v8:", "</d:");
            let metadata = |xml: &str| {
                let mut alias = xml.replace("xmlns=", "xmlns:m=");
                for name in [
                    "MetaDataObject",
                    "ExternalDataSource",
                    "InternalInfo",
                    "Properties",
                    "Name",
                    "Synonym",
                    "Comment",
                    "DataLockControlMode",
                    "ChildObjects",
                ] {
                    alias = alias
                        .replace(&format!("<{name}"), &format!("<m:{name}"))
                        .replace(&format!("</{name}>"), &format!("</m:{name}>"));
                }
                alias
            };
            let aliases = metadata(
                &readable
                    .replace("xmlns:v8=", "xmlns:d=")
                    .replace("<v8:", "<d:")
                    .replace("</v8:", "</d:"),
            );
            let r = "xmlns:r=\"http://v8.1c.ru/8.3/xcf/readable\"";
            let d = "xmlns:d=\"http://v8.1c.ru/8.1/data/core\"";
            let stripped = aliases
                .replace(&format!(" {r}"), "")
                .replace(&format!(" {d}"), "");
            let object_scoped = stripped.replace(
                "<m:ExternalDataSource uuid=",
                &format!("<m:ExternalDataSource {r} {d} uuid="),
            );
            let container_scoped = stripped
                .replace("<m:InternalInfo>", &format!("<m:InternalInfo {r}>"))
                .replace("<m:Synonym>", &format!("<m:Synonym {d}>"));
            let shadowed = container_scoped.replace(
                "<m:MetaDataObject ",
                "<m:MetaDataObject xmlns:r=\"urn:wrong-outer-readable\" xmlns:d=\"urn:wrong-outer-core\" ",
            );
            for xml in [
                readable,
                core,
                metadata(&source),
                aliases,
                object_scoped,
                container_scoped.clone(),
                shadowed,
            ] {
                let actual = descriptor(&xml, version).unwrap();
                assert_eq!(actual, expected, "{version}: {xml}");
                let row = parse_row(&actual).unwrap();
                for (ordinal, (type_id, value_id)) in fixture::PAIRS.iter().enumerate() {
                    assert_eq!(
                        row.at(&[1, 2 + 2 * ordinal]).unwrap().as_atom(),
                        Some(*type_id)
                    );
                    assert_eq!(
                        row.at(&[1, 3 + 2 * ordinal]).unwrap().as_atom(),
                        Some(*value_id)
                    );
                }
                let (_, output) =
                    export_source(&serialize(&row), fixture::OBJECT_UUID, version).unwrap();
                assert_eq!(descriptor(&output, version).unwrap(), expected);
                let opposite = if version == "2.20" { "2.21" } else { "2.20" };
                assert!(descriptor(&xml, opposite).is_err());
            }
            for malformed in [
                container_scoped.replace(r, "xmlns:r=\"urn:foreign\""),
                container_scoped.replace(d, "xmlns:d=\"urn:foreign\""),
                container_scoped.replace("category=\"TablesManager\"", "category=\"Manager\""),
                container_scoped.replace("<r:TypeId>", "<r:TypeId unexpected=\"1\">"),
                container_scoped.replace(
                    "</m:Properties>",
                    "<m:Name>Duplicate</m:Name></m:Properties>",
                ),
            ] {
                assert!(
                    descriptor(&malformed, version).is_err(),
                    "{version}: {malformed}"
                );
            }
        }
    }

    #[test]
    fn generated_empty_family_round_trips_every_pair_and_enum_both_profiles() {
        for version in ["2.20", "2.21"] {
            for (mode, code) in [
                ("Automatic", "0"),
                ("Managed", "1"),
                ("AutomaticAndManaged", "2"),
            ] {
                let source = fixture::external_data_source(version, mode, [2, 0, 1]);
                let row = compile(&source, version).unwrap();
                assert_eq!(row.as_list().unwrap().len(), 6);
                assert_eq!(row.at(&[1, 9]).unwrap().as_atom(), Some(code));
                for (ordinal, (type_id, value_id)) in fixture::PAIRS.iter().enumerate() {
                    assert_eq!(
                        row.at(&[1, 2 + 2 * ordinal]).unwrap().as_atom(),
                        Some(*type_id)
                    );
                    assert_eq!(
                        row.at(&[1, 3 + 2 * ordinal]).unwrap().as_atom(),
                        Some(*value_id)
                    );
                }
                let indexed = super::super::export::object_names(schema::KIND, &row).unwrap();
                assert_eq!(indexed.types.len(), 3);
                assert_eq!(indexed.full_name, "ExternalDataSource.Source435");
                let (name, xml) =
                    export_source(&serialize(&row), fixture::OBJECT_UUID, version).unwrap();
                assert_eq!(name, fixture::NAME);
                assert_eq!(xml.matches("<xr:GeneratedType ").count(), 3);
                assert!(xml.contains("category=\"CubesManager\""));
                assert!(xml.contains("<ChildObjects/>"));
                assert!(xml.contains("line1\nquoted \"text\""));
                assert!(xml.starts_with('\u{feff}'));
                assert_eq!(compile(&xml, version).unwrap(), row);
                assert_eq!(
                    source_family(&serialize(&row), fixture::OBJECT_UUID),
                    Some((schema::KIND, schema::COLLECTION))
                );
                assert!(export_source(&serialize(&row), fixture::JOB_UUID, version).is_err());
            }
        }
    }

    #[test]
    fn initial_external_source_inventory_rejects_cross_owner_aliases_and_unbound_roots()
    -> Result<()> {
        use std::sync::Arc;
        for dialect in ["2.20", "2.21"] {
            let root = Path::new("input");
            let item = "<ExternalDataSource>Source436</ExternalDataSource>";
            let config = fixture::configuration(dialect)
                .replace("</ChildObjects>", &format!("{item}</ChildObjects>"));
            let a = fixture::external_data_source(dialect, "Automatic", [0, 1, 2]);
            let b = a.replace("435", "436");
            let verify = |configuration: &str, other: &str| {
                let files = [
                    ("Configuration.xml", configuration),
                    ("ExternalDataSources/Source435.xml", &a),
                    ("ExternalDataSources/Source436.xml", other),
                ]
                .map(|(path, xml)| (root.join(path), Arc::new(xml.as_bytes().to_vec())));
                DescriptorContext::with_initial_files(
                    root,
                    dialect,
                    &files,
                    configuration.as_bytes(),
                )
            };
            verify(&config, &b)?;
            for bad in [
                config.replace(item, ""),
                config.replace(item, &item.repeat(2)),
                config.replace(
                    item,
                    &item.replace(
                        "<ExternalDataSource>",
                        "<ExternalDataSource xmlns=\"urn:foreign\">",
                    ),
                ),
                config.replace("Source436", "Source437"),
                config.replace(
                    "<ChildObjects>",
                    r#"<x:ChildObjects xmlns:x="urn:foreign"/><ChildObjects>"#,
                ),
                config.replace(
                    "</ChildObjects>",
                    r#"</ChildObjects><x:ChildObjects xmlns:x="urn:foreign"/>"#,
                ),
            ] {
                assert!(verify(&bad, &b).is_err());
            }
            let (ty, value) = fixture::PAIRS[0];
            for previous in [ty, value, fixture::OBJECT_UUID] {
                for existing in [ty, value, fixture::OBJECT_UUID, fixture::CONFIGURATION_UUID] {
                    let bad = b.replace(&previous.replace("435", "436"), existing);
                    assert_ne!(b, bad);
                    assert!(verify(&config, &bad).is_err());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn initial_external_source_uses_one_configuration_snapshot() -> Result<()> {
        use std::sync::Arc;
        for dialect in ["2.20", "2.21"] {
            let root = Path::new("input");
            let config = fixture::configuration(dialect);
            let source = fixture::external_data_source(dialect, "Automatic", [0, 1, 2]);
            let files = [
                ("Configuration.xml", &config),
                ("ExternalDataSources/Source435.xml", &source),
            ]
            .map(|(path, xml)| (root.join(path), Arc::new(xml.as_bytes().to_vec())));
            let verify = |snapshot: &[_]| {
                DescriptorContext::with_initial_files(root, dialect, snapshot, config.as_bytes())
            };
            verify(&files)?;
            let mut other = files.to_vec();
            other[0].1 = Arc::new(config.replace("Source435", "Source436").into_bytes());
            assert!(verify(&other).is_err());
            assert!(verify(&files[1..]).is_err());
            other.push(files[0].clone());
            assert!(verify(&other).is_err());
            other.reverse();
            assert!(verify(&other).is_err());
        }
        Ok(())
    }

    #[test]
    fn initial_external_source_checks_explicit_and_derived_section_ids() -> Result<()> {
        use std::sync::Arc;
        for dialect in ["2.20", "2.21"] {
            let root = Path::new("input");
            let config = fixture::configuration(dialect);
            let source = fixture::external_data_source(dialect, "Automatic", [0, 1, 2]);
            let verify = |configuration: &str, descriptor: &str| {
                let files = [
                    ("Configuration.xml", configuration),
                    ("ExternalDataSources/Source435.xml", descriptor),
                ]
                .map(|(path, xml)| (root.join(path), Arc::new(xml.as_bytes().to_vec())));
                DescriptorContext::with_initial_files(
                    root,
                    dialect,
                    &files,
                    configuration.as_bytes(),
                )
            };
            let (prefix, info) = config.split_once("<InternalInfo>").unwrap();
            let (_, suffix) = info.split_once("</InternalInfo>").unwrap();
            let minimal = format!("{prefix}{suffix}");
            verify(&minimal, &source)?;
            let (ty, value) = fixture::PAIRS[0];
            let declared = info
                .split("<xr:ObjectId>")
                .skip(1)
                .map(|s| s.split_once("</xr:ObjectId>").unwrap().0);
            for (id, class) in declared.zip(crate::metadata_model::root::section_class_ids()) {
                let derived =
                    ibcmd_compiler_families::compiler::identity::derive_generation_uuid_v8(
                        b"configuration-contained-object",
                        &[fixture::CONFIGURATION_UUID.as_bytes(), class.as_bytes()],
                    )
                    .to_string();
                for old in [fixture::OBJECT_UUID, ty, value] {
                    assert!(verify(&config, &source.replace(old, id)).is_err());
                    assert!(verify(&minimal, &source.replace(old, &derived)).is_err());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn source_children_bind_to_the_declared_eds_and_preserve_collection_identity() -> Result<()> {
        use ibcmd_metadata_model::metadata_model::index::ObjectEntry;
        let root = Path::new("ExternalDataSources/Source435.xml");
        for dialect in ["2.20", "2.21"] {
            let mut cx = context(dialect);
            let mut names = NameIndex::default();
            for (kind, name, uuid) in [
                ("Table", "Rows", "43500000-0000-4000-8000-000000000021"),
                ("Cube", "Balances", "43500000-0000-4000-8000-000000000022"),
            ] {
                let full_name = format!("ExternalDataSource.Source435.{kind}.{name}");
                names.add_named_child(&full_name, uuid);
                cx.index
                    .objects_by_uuid
                    .insert(uuid.into(), full_name.clone());
                cx.index.objects.insert(
                    full_name.clone(),
                    ObjectEntry {
                        name: name.into(),
                        uuid: uuid.into(),
                        kind: kind.into(),
                        full_name,
                        path: root.with_extension("").join(format!("{kind}s/{name}.xml")),
                    },
                );
            }
            let source = fixture::external_data_source(dialect, "Automatic", [0, 1, 2]).replace(
                "<ChildObjects/>",
                "<ChildObjects><Table>Rows</Table><Cube>Balances</Cube></ChildObjects>",
            );
            let build = |xml: &str, ctx: &DescriptorContext| {
                crate::metadata_model::compile_initial_external_source(
                    schema::KIND,
                    root,
                    xml.as_bytes(),
                    ctx,
                    None,
                )
            };
            assert!(compile_descriptor(schema::KIND, root, source.as_bytes(), &cx).is_err());
            let bytes = build(&source, &cx)?;
            let row = parse_row(&bytes)?;
            let decoded = decode(&row, &names)?;
            let children = &decoded.child("ChildObjects").unwrap().children;
            assert_eq!(
                children
                    .iter()
                    .map(|v| (v.name.as_str(), v.text.as_str()))
                    .collect::<Vec<_>>(),
                [("Table", "Rows"), ("Cube", "Balances")]
            );
            for bad in [
                source.replace(
                    "<Table>Rows</Table>",
                    "<Table>Rows</Table><Table>Rows</Table>",
                ),
                source.replace("<Table>", "<Table extra=\"ignored\">"),
                source.replace("<Table>", "<Table xmlns=\"urn:other\">"),
                source.replace("<Table>Rows</Table>", ""),
                source.replace("Rows", "Missing"),
                source.replace("Rows", "../Rows"),
                source.replace("<Table>Rows</Table>", "<Cube>Rows</Cube>"),
            ] {
                assert!(build(&bad, &cx).is_err());
            }
            cx.index
                .objects
                .get_mut("ExternalDataSource.Source435.Table.Rows")
                .unwrap()
                .path = "ExternalDataSources/Other/Tables/Rows.xml".into();
            assert!(build(&source, &cx).is_err());
        }
        Ok(())
    }

    #[test]
    fn original_xml_namespace_identity_presence_and_unknown_fields_are_not_lost() {
        let source = fixture::external_data_source("2.20", "Automatic", [0, 1, 2]);
        let variants = [
            source.replace("http://v8.1c.ru/8.3/MDClasses", "urn:foreign"),
            source.replace("http://v8.1c.ru/8.3/xcf/readable", "urn:foreign"),
            source.replace("http://v8.1c.ru/8.1/data/core", "urn:foreign"),
            source.replace("category=\"TablesManager\"", "category=\"Manager\""),
            source.replace(
                "ExternalDataSourceTablesManager.Source435",
                "ExternalDataSourceTablesManager.Other",
            ),
            source.replace(fixture::PAIRS[2].0, fixture::PAIRS[1].0),
            source.replace(fixture::PAIRS[2].1, fixture::PAIRS[1].1),
            source.replace(fixture::OBJECT_UUID, NIL_UUID),
            source.replace(fixture::PAIRS[0].0, NIL_UUID),
            source.replace(fixture::PAIRS[0].1, NIL_UUID),
            source.replace("<Comment>", "<Comment extra=\"lost\">"),
            source.replace(
                "<ChildObjects/>",
                "<ChildObjects><Table>Unknown</Table></ChildObjects>",
            ),
            source.replace("<ChildObjects/>", ""),
            source.replace("<DataLockControlMode>Automatic</DataLockControlMode>", ""),
            source.replace(
                "<DataLockControlMode>Automatic</DataLockControlMode>",
                "<DataLockControlMode>Foreign</DataLockControlMode>",
            ),
            source.replace("</Properties>", "<Future>lost</Future></Properties>"),
            source.replace("</Properties>", "<Name>Duplicate</Name></Properties>"),
            source.replace("<xr:TypeId>", "<xr:TypeId future=\"lost\">"),
        ];
        for (ordinal, xml) in variants.iter().enumerate() {
            assert!(
                compile(xml, "2.20").is_err(),
                "negative source case {ordinal}"
            );
        }
        assert!(
            compile(&source, "2.21").is_err(),
            "source dialect must match the requested profile"
        );
    }

    const STRING_FUNCTION_ID: &str = "43500000-0000-4000-8000-00000000000b";
    const BOOLEAN_FUNCTION_ID: &str = "43500000-0000-4000-8000-00000000000c";

    fn source_with_functions(version: &str) -> String {
        let functions = format!(
            r#"<ChildObjects>
                <Function uuid="{STRING_FUNCTION_ID}">
                    <Properties>
                        <Name>StringFunction</Name><Synonym/><Comment>Measured shape</Comment>
                        <ReturnValue>true</ReturnValue>
                        <Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Fixed</v8:AllowedLength></v8:StringQualifiers></Type>
                        <ExpressionInDataSource>'A &amp; B'</ExpressionInDataSource>
                    </Properties>
                </Function>
                <Function uuid="{BOOLEAN_FUNCTION_ID}">
                    <Properties>
                        <Name>BooleanFunction</Name><Synonym/><Comment/>
                        <ReturnValue>false</ReturnValue>
                        <Type><v8:Type>xs:boolean</v8:Type></Type>
                        <ExpressionInDataSource/>
                    </Properties>
                </Function>
            </ChildObjects>"#
        );
        fixture::external_data_source(version, "Managed", [0, 1, 2])
            .replace(
                "<MetaDataObject ",
                r#"<MetaDataObject xmlns:xs="http://www.w3.org/2001/XMLSchema" "#,
            )
            .replace("<ChildObjects/>", &functions)
    }

    #[test]
    fn generated_functions_round_trip_in_order_on_both_dialects() -> Result<()> {
        use super::super::export::write_document;

        for version in ["2.20", "2.21"] {
            let source = source_with_functions(version);
            let row = compile(&source, version)?;
            let alternate_prefix = source
                .replace("xmlns:xs=", "xmlns:scalar=")
                .replace(">xs:", ">scalar:");
            assert_eq!(compile(&alternate_prefix, version)?, row);
            assert_eq!(
                names(&row)?.children,
                [
                    (
                        "ExternalDataSource.Source435.Function.StringFunction".to_owned(),
                        STRING_FUNCTION_ID.to_owned()
                    ),
                    (
                        "ExternalDataSource.Source435.Function.BooleanFunction".to_owned(),
                        BOOLEAN_FUNCTION_ID.to_owned()
                    )
                ]
            );

            let render = decode(&row, &NameIndex::default())?;
            let objects = render.child("ChildObjects").unwrap();
            let [string, boolean] = objects.children.as_slice() else {
                panic!("expected two inline functions");
            };
            let string = string.child("Properties").unwrap();
            let boolean = boolean.child("Properties").unwrap();
            assert_eq!(string.child_text("ReturnValue"), Some("true"));
            assert_eq!(boolean.child_text("ReturnValue"), Some("false"));
            assert_eq!(string.child_text("ExpressionInDataSource"), Some("'A & B'"));
            assert_eq!(boolean.child_text("ExpressionInDataSource"), Some(""));
            let string_type = string.child("Type").unwrap();
            assert_eq!(string_type.child_text("Type"), Some("xs:string"));
            let qualifiers = string_type.child("StringQualifiers").unwrap();
            assert_eq!(qualifiers.child_text("Length"), Some("10"));
            assert_eq!(qualifiers.child_text("AllowedLength"), Some("Fixed"));
            assert_eq!(
                boolean.child("Type").unwrap().child_text("Type"),
                Some("xs:boolean")
            );
            assert_eq!(compile(&write_document(&render, version), version)?, row);
        }
        Ok(())
    }

    #[test]
    fn function_source_refuses_ambiguous_bindings_and_unsupported_children() {
        let source = source_with_functions("2.20");
        let variants = [
            source.replacen("<v8:Type>", r#"<v8:Type xmlns:xs="urn:foreign">"#, 1),
            source.replace(BOOLEAN_FUNCTION_ID, STRING_FUNCTION_ID),
            source.replace(BOOLEAN_FUNCTION_ID, fixture::OBJECT_UUID),
            source.replace(BOOLEAN_FUNCTION_ID, fixture::PAIRS[0].1),
            source.replace("BooleanFunction", "stringfunction"),
            source.replace("xs:boolean", "xs:decimal"),
            source.replace("<ReturnValue>false</ReturnValue>", "<Unknown/>"),
            source.replace("</ChildObjects>", "<Table>Other</Table></ChildObjects>"),
            source.replace("</ChildObjects>", "<Cube>Other</Cube></ChildObjects>"),
        ];
        for (ordinal, xml) in variants.iter().enumerate() {
            assert!(compile(xml, "2.20").is_err(), "negative case {ordinal}");
        }
    }

    #[test]
    fn malformed_native_layout_never_promotes_or_exports_a_header_projection() {
        let valid = compile(
            &fixture::external_data_source("2.20", "Automatic", [0, 1, 2]),
            "2.20",
        )
        .unwrap();
        for (path, value) in [
            (vec![0], Brace::num(0)),
            (vec![2], Brace::num(2)),
            (vec![1, 0], Brace::num(3)),
            (vec![1, 8], Brace::num(1)),
            (vec![1, 9], Brace::num(3)),
            (vec![1, 1, 0], Brace::num(1)),
            (vec![1, 1, 1, 1, 0], Brace::num(0)),
            (vec![1, 1, 1, 5], Brace::num(1)),
            (
                vec![1, 1, 1, 3],
                brace_list![
                    Brace::num(2),
                    Brace::str("en"),
                    Brace::str("one"),
                    Brace::str("en"),
                    Brace::str("two")
                ],
            ),
            (vec![1, 2], Brace::str(fixture::PAIRS[0].0)),
            (vec![1, 7], Brace::uuid(fixture::PAIRS[0].1)),
            (vec![3, 0], Brace::uuid(fixture::OBJECT_UUID)),
            (vec![3, 1], Brace::num(1)),
        ] {
            let mut row = valid.clone();
            set(&mut row, &path, value);
            assert!(
                decode(&row, &NameIndex::default()).is_err(),
                "bad slot {path:?}"
            );
            let text = serialize(&row);
            assert_eq!(source_family(&text, fixture::OBJECT_UUID), None);
            assert!(export_source(&text, fixture::OBJECT_UUID, "2.20").is_err());
        }
        let mut row = valid.clone();
        row.as_list_mut().unwrap().push(Brace::num(0));
        assert!(decode(&row, &NameIndex::default()).is_err());
        let mut trailing = serialize_row(&valid);
        trailing.extend_from_slice(b"{0}");
        assert!(parse(std::str::from_utf8(&trailing).unwrap()).is_err());
        let deep = format!("{}0{}", "{".repeat(4096), "}".repeat(4096));
        assert!(parse(&deep).is_err()); // canonical scanner refuses before recursive Brace allocation.
    }

    #[test]
    fn scheduled_job_shared_code_remains_a_different_layout() {
        let row = parse_row(
            &compile_descriptor(
                "ScheduledJob",
                Path::new("ScheduledJobs/Job435.xml"),
                fixture::scheduled_job("2.20").as_bytes(),
                &context("2.20"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(row.as_list().unwrap().len(), 3);
        assert_eq!(row.at(&[1, 0]).unwrap().as_atom(), Some("2"));
        assert_eq!(row.at(&[1]).unwrap().as_list().unwrap().len(), 10);
        assert!(decode(&row, &NameIndex::default()).is_err());
        assert_eq!(source_family(&serialize(&row), fixture::JOB_UUID), None);
    }

    #[test]
    fn corrupt_localized_counts_return_errors_without_panicking() {
        let valid = compile(
            &fixture::external_data_source("2.20", "Automatic", [0, 1, 2]),
            "2.20",
        )
        .unwrap();
        for count in [
            "-1",
            "9223372036854775807",
            "9223372036854775808",
            "18446744073709551615",
        ] {
            let mut row = valid.clone();
            set(&mut row, &[1, 1, 1, 3], brace_list![Brace::atom(count)]);
            assert!(
                decode(&row, &NameIndex::default()).is_err(),
                "bad localized count {count}"
            );
            assert!(names(&row).is_err(), "bad localized count {count}");
            let text = serialize(&row);
            assert_eq!(
                source_family(&text, fixture::OBJECT_UUID),
                None,
                "count {count}"
            );
            assert!(
                export_source(&text, fixture::OBJECT_UUID, "2.20").is_err(),
                "count {count}"
            );
        }
    }

    #[test]
    fn generated_configuration_retains_the_declared_eds_and_job_binary_families() {
        for version in ["2.20", "2.21"] {
            let root = Path::new(".");
            let config = fixture::configuration(version);
            let files = vec![
                (
                    root.join("Configuration.xml"),
                    std::sync::Arc::new(config.as_bytes().to_vec()),
                ),
                (
                    root.join("ExternalDataSources/Source435.xml"),
                    std::sync::Arc::new(
                        fixture::external_data_source(version, "Automatic", [0, 1, 2]).into_bytes(),
                    ),
                ),
                (
                    root.join("ScheduledJobs/Job435.xml"),
                    std::sync::Arc::new(fixture::scheduled_job(version).into_bytes()),
                ),
            ];
            let context = DescriptorContext::with_files(root, version, &files).unwrap();
            // Omitted InternalInfo permits generated identities. An explicit
            // declaration must still include every contained root class.
            let start = config.find("<xr:ContainedObject>").unwrap();
            let closing = "</xr:ContainedObject>";
            let end = start + config[start..].find(closing).unwrap() + closing.len();
            let incomplete = format!("{}{}", &config[..start], &config[end..]);
            let error = compile_descriptor(
                "Configuration",
                &root.join("Configuration.xml"),
                incomplete.as_bytes(),
                &context,
            )
            .unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("Configuration has no <xr:ContainedObject>")
            );
            let row = parse_row(
                &compile_descriptor(
                    "Configuration",
                    &root.join("Configuration.xml"),
                    config.as_bytes(),
                    &context,
                )
                .unwrap(),
            )
            .unwrap();
            let objects = super::super::export::configuration_objects(&row).unwrap();
            assert!(objects.contains(&("ExternalDataSource".into(), fixture::OBJECT_UUID.into())));
            assert!(objects.contains(&("ScheduledJob".into(), fixture::JOB_UUID.into())));
            assert_eq!(objects.len(), 2);
            assert_eq!(
                context.index.configuration_uuid.as_deref(),
                Some(fixture::CONFIGURATION_UUID)
            );
        }
    }

    #[test]
    fn large_comment_has_no_new_source_or_row_byte_ceiling() {
        let comment = "x".repeat(8 * 1_048_576 + 1);
        let source = fixture::external_data_source("2.20", "Automatic", [0, 1, 2])
            .replace("line1&#10;quoted \"text\"", &comment);
        let row = compile(&source, "2.20").unwrap();
        assert_eq!(
            row.at(&[1, 1, 1, 4]).unwrap().as_str().unwrap().len(),
            comment.len()
        );
        let (_, output) = export_source(&serialize(&row), fixture::OBJECT_UUID, "2.20").unwrap();
        assert_eq!(compile(&output, "2.20").unwrap(), row);
    }
}
