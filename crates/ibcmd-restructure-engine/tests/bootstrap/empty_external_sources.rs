use super::*;
use ibcmd_restructure::configuration_service::parse_versions_plain;
use ibcmd_restructure::{
    schema::{Column, IndexDef, SqlType},
    service_cache::{CONSTANTS_GROUP_KIND, rows},
};
use ibcmd_restructure_engine::restructure::caches::{root::kind_of_class, type_index::TypeIndex};
use std::path::Path;

#[test]
#[ignore = "requires the independent compact PostgreSQL staged/applied bootstrap oracle"]
fn captured_nested_external_graph_reconstructs_native_service_state() -> anyhow::Result<()> {
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::{
            DB_NAMES, EDS_FILE_OWNER_PREFIX, EDS_FILE_OWNER_VECTOR, SI_SUFFIX, configuration_rows,
        },
    };
    use std::collections::BTreeSet;

    #[derive(serde::Deserialize)]
    struct Initial {
        active_rows: BTreeMap<String, Vec<u8>>,
        staged_rows: BTreeMap<String, Vec<u8>>,
        params: BTreeMap<String, Vec<u8>>,
        files: BTreeMap<String, Vec<u8>>,
        schema: Vec<u8>,
    }
    #[derive(serde::Deserialize)]
    struct Expected {
        params: BTreeMap<String, Vec<u8>>,
        files: BTreeMap<String, Vec<u8>>,
        schema: Vec<u8>,
    }
    #[derive(serde::Deserialize)]
    struct Case {
        profile: String,
        initial: Initial,
        expected: Expected,
    }

    let path = std::env::var_os("IBCMD_TEST_PG_EDS_BOOTSTRAP_GRAPH")
        .ok_or_else(|| anyhow::anyhow!("missing compact staged/applied bootstrap fixture"))?;
    let cases: Vec<Case> = serde_json::from_slice(&std::fs::read(path)?)?;
    assert_eq!(cases.len(), 2);
    for case in cases {
        let profile = match case.profile.as_str() {
            "8.3.27.2214" => BootstrapProfile::Platform83,
            "8.5.1.1529" => BootstrapProfile::Platform85,
            _ => anyhow::bail!("unverified retained bootstrap profile"),
        };
        let mut staged_rows = case.initial.staged_rows;
        if let Some(deleted) = staged_rows.remove(configuration_rows::DELETED) {
            let deleted = inflate_complete_row(&deleted)?;
            assert_eq!(
                std::str::from_utf8(&deleted)?
                    .trim_start_matches('\u{feff}')
                    .trim(),
                "0"
            );
        }
        let input = BootstrapInput {
            active_rows: case.initial.active_rows,
            staged_rows,
            params: case.initial.params,
            files: case.initial.files,
            schema: case.initial.schema,
        };
        let options = BootstrapOptions {
            profile,
            ..Default::default()
        };
        assert!(
            plan(&input, &options).is_err(),
            "ordinary bootstrap must stay closed"
        );
        let actual = ibcmd_restructure_engine::restructure::bootstrap::plan_postgres_recovery(
            &input, &options,
        )
        .map_err(|error| anyhow::anyhow!("{}: {error:#}", case.profile))?;
        assert_eq!(
            Sha256::digest(actual.schema.to_text()),
            Sha256::digest(&case.expected.schema),
            "{} complete logical schema",
            case.profile,
        );
        let params: BTreeMap<_, _> = actual
            .params
            .iter()
            .filter(|row| row.name == DB_NAMES || row.name.ends_with(SI_SUFFIX))
            .map(|row| (row.name.as_str(), &row.bytes))
            .collect();
        assert_eq!(
            params.keys().copied().collect::<BTreeSet<_>>(),
            case.expected.params.keys().map(String::as_str).collect(),
            "{} complete DBNames/SI census",
            case.profile,
        );
        for (name, raw) in &case.expected.params {
            let planned = inflate_complete_row(params[name.as_str()])?;
            let expected = inflate_complete_row(raw)?;
            assert_eq!(
                Sha256::digest(&planned),
                Sha256::digest(&expected),
                "{} cache {} (bytes {} versus {})",
                case.profile,
                name,
                planned.len(),
                expected.len(),
            );
        }
        let files: BTreeMap<_, _> = actual
            .files
            .iter()
            .filter(|row| {
                row.name.starts_with(EDS_FILE_OWNER_PREFIX) || row.name == EDS_FILE_OWNER_VECTOR
            })
            .map(|row| (row.name.as_str(), &row.bytes))
            .collect();
        assert_eq!(
            files.keys().copied().collect::<BTreeSet<_>>(),
            case.expected.files.keys().map(String::as_str).collect(),
            "{} complete external-source Files census",
            case.profile,
        );
        for (name, raw) in &case.expected.files {
            let planned = files[name.as_str()];
            if name == EDS_FILE_OWNER_VECTOR {
                assert_eq!(planned, raw, "{} raw owner vector", case.profile);
            } else {
                assert_eq!(
                    inflate_complete_row(planned)?,
                    inflate_complete_row(raw)?,
                    "{} complete owner virtual schema",
                    case.profile,
                );
            }
        }
    }
    Ok(())
}

fn identity(owner: usize, offset: usize) -> Uuid {
    Uuid::from_u128(0x43500000_0000_4000_8000_000000000000 + (owner * 8 + offset + 1) as u128)
}

pub(super) fn append_source(
    source: &Path,
    version: &str,
    count: usize,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    for owner in 0..count {
        let name = format!("EmptySource{owner}");
        let uuid = identity(owner, 0);
        let mode = ["Managed", "Automatic", "AutomaticAndManaged"][owner % 3];
        let mut generated = String::new();
        for (index, (category, stem)) in [
            ("Manager", "ExternalDataSourceManager"),
            ("TablesManager", "ExternalDataSourceTablesManager"),
            ("CubesManager", "ExternalDataSourceCubesManager"),
        ]
        .into_iter()
        .enumerate()
        {
            let type_id = identity(owner, index * 2 + 1);
            let value_id = identity(owner, index * 2 + 2);
            generated.push_str(&format!(r#"<xr:GeneratedType name="{stem}.{name}" category="{category}"><xr:TypeId>{type_id}</xr:TypeId><xr:ValueId>{value_id}</xr:ValueId></xr:GeneratedType>"#));
        }
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="{version}"><ExternalDataSource uuid="{uuid}"><InternalInfo>{generated}</InternalInfo><Properties><Name>{name}</Name><Synonym/><Comment>Empty declaration</Comment><DataLockControlMode>{mode}</DataLockControlMode></Properties><ChildObjects/></ExternalDataSource></MetaDataObject>"#
        );
        *configuration = String::from_utf8(std::mem::take(configuration))
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<ExternalDataSource>{name}</ExternalDataSource></ChildObjects>"),
            )
            .into_bytes();
        files.push((
            source.join(format!("ExternalDataSources/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
}

fn source(profile: BootstrapProfile, count: usize, mixed: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        mixed.then_some(MemberSource {
            line_length: 5,
            full_types: false,
        }),
        SourceAdditions {
            external_sources: count,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn measured_empty_external_sources_first_generation() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for (count, mixed) in [(1, false), (12, false), (1, true), (13, true)] {
            let before = plan(&source(profile, 0, mixed), &options).unwrap();
            let stage = source(profile, count, mixed);
            let generation =
                parse_versions_plain(&inflate(&stage.staged_rows["versions"]).unwrap())
                    .unwrap()
                    .generation;
            let after = plan(&stage, &options).unwrap();
            assert_eq!(after.created_tables.len(), before.created_tables.len() + 1);
            let relation = after
                .created_tables
                .iter()
                .find(|t| t.name == "_ExtDataSrcPrms")
                .unwrap();
            assert_eq!(
                relation.columns,
                [
                    Column {
                        name: "_UserId".into(),
                        sql_type: SqlType::Binary(16),
                        nullable: false,
                        identity: false,
                    },
                    Column {
                        name: "_ExtDataSrcId".into(),
                        sql_type: SqlType::Binary(16),
                        nullable: false,
                        identity: false,
                    },
                    Column {
                        name: "_ConnectPrms".into(),
                        sql_type: SqlType::VarBinaryMax,
                        nullable: true,
                        identity: false,
                    }
                ]
            );
            assert_eq!(
                relation.indexes,
                [IndexDef {
                    name: "_ExtDataSrcPrms_1".into(),
                    unique: true,
                    clustered: true,
                    columns: vec!["_UserId".into(), "_ExtDataSrcId".into()],
                }]
            );
            assert_eq!(relation.inline_pk, None);
            assert_eq!(after.initial_rows, before.initial_rows);
            let number = after
                .names
                .number_of(&Uuid::nil().to_string(), "ExtDataSrcPrms")
                .unwrap();
            if !mixed {
                assert_eq!(number, before.names.max + 1);
                assert_eq!(
                    after
                        .names
                        .number_of(&Uuid::nil().to_string(), CONSTANTS_GROUP_KIND),
                    Some(number + 1)
                );
            } else {
                let position = after
                    .created_tables
                    .iter()
                    .position(|t| t.name == "_ExtDataSrcPrms")
                    .unwrap();
                assert!(
                    after.created_tables[..position]
                        .iter()
                        .all(|t| t.name.starts_with("_Reference"))
                );
                assert!(
                    after.created_tables[position + 1..]
                        .iter()
                        .all(|t| t.name.starts_with("_Document"))
                );
                let catalogs = after.names.entries.iter().filter(|n| n.kind == "Reference");
                let documents = after.names.entries.iter().filter(|n| n.kind == "Document");
                assert!(catalogs.chain(documents).all(|n| n.number < number));
            }
            let get_cache =
                |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan,
                 name: &str| {
                    inflate(&plan.params.iter().find(|p| p.name == name).unwrap().bytes).unwrap()
                };
            assert_eq!(
                get_cache(&before, rows::TYPE_SETS),
                get_cache(&after, rows::TYPE_SETS)
            );
            let index = TypeIndex::parse(&get_cache(&after, rows::TYPE_INDEX)).unwrap();
            let section = index
                .sections
                .iter()
                .find(|s| kind_of_class(&s.class) == Some("ExternalDataSource"))
                .unwrap();
            assert_eq!(section.entries.len(), count);
            for owner in 0..count {
                let entry = section
                    .entries
                    .iter()
                    .find(|e| e.object == identity(owner, 0).to_string())
                    .unwrap();
                assert_eq!(entry.types.len(), 3);
                for (index, pair) in entry.types.iter().enumerate() {
                    assert_eq!(pair.type_id, identity(owner, index * 2 + 1).to_string());
                    assert_eq!(pair.value_id, identity(owner, index * 2 + 2).to_string());
                    assert_eq!(pair.index, index as u32);
                }
            }
            let mut vector = if count == 1 {
                vec![0x42]
            } else {
                vec![0x4b, count as u8]
            };
            for owner in 0..count {
                let id = identity(owner, 0);
                vector.push(0x95);
                vector.extend(id.to_bytes_le());
                let name = format!("EDB_{id}_{}", Uuid::nil());
                let row = after.files.iter().find(|r| r.name == name).unwrap();
                assert_eq!(
                    inflate(&row.bytes).unwrap(),
                    "\u{feff}{1,\r\n{0,\r\n{0}\r\n}\r\n}".as_bytes()
                );
                assert_eq!(
                    row.bytes,
                    [
                        0x7b, 0xbf, 0x7b, 0x7f, 0xb5, 0xa1, 0x0e, 0x2f, 0x57, 0xb5, 0x01, 0x98,
                        0xa8, 0xe5, 0xe5, 0x02, 0x21, 0x00
                    ]
                );
            }
            vector.extend([0x81, 0x95]);
            vector.extend(Uuid::parse_str(&generation).unwrap().to_bytes_le());
            vector.push(0x20);
            let row = after
                .files
                .iter()
                .find(|r| r.name == "{B938CB6A-A220-433D-9459-39751741348C}")
                .unwrap();
            assert_eq!(row.bytes, vector);
            assert_eq!(after.files.len(), before.files.len() + count + 1);
        }
    }
}

#[test]
fn mixed_empty_sources_bind_the_same_parameter_boundary_on_first_publication() {
    use ibcmd_restructure::initial::InitialDateTime;
    use ibcmd_restructure_engine::restructure::bootstrap::{
        plan_file_exchange, plan_mssql_exchange, plan_postgres_first, plan_postgres_recovery,
    };
    let clock = InitialDateTime::from_bcd([0x20, 0x26, 0x12, 0x01, 0, 0, 0]).unwrap();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let stage = source_with_additions(
            profile,
            false,
            Some(1),
            true,
            Some(MemberSource {
                line_length: 5,
                full_types: false,
            }),
            SourceAdditions {
                external_sources: 2,
                enums: true,
                ..Default::default()
            },
        )
        .0;
        assert!(plan(&stage, &options).is_err());
        assert!(plan_postgres_recovery(&stage, &options).is_err());
        let first = plan_postgres_first(&stage, &options).unwrap();
        let number = first
            .names
            .number_of(&Uuid::nil().to_string(), "ExtDataSrcPrms")
            .unwrap();
        let member = |id| {
            first
                .names
                .number_of(&Uuid::from_u128(id).to_string(), "Fld")
                .unwrap()
        };
        assert!(member(1001) < number && number < member(2001));
        assert_eq!(
            first
                .created_tables
                .iter()
                .filter(|t| t.name == "_ExtDataSrcPrms")
                .count(),
            1
        );
        assert!(!first.initial_rows.is_empty());
        assert!(
            first
                .initial_rows
                .iter()
                .all(|rows| rows.table().starts_with("_Enum"))
        );
        let types = first
            .params
            .iter()
            .find(|p| p.name == rows::TYPE_INDEX)
            .unwrap();
        let index = TypeIndex::parse(&inflate(&types.bytes).unwrap()).unwrap();
        for kind in ["ExternalDataSource", "Enum"] {
            let owners = index
                .sections
                .iter()
                .find(|s| kind_of_class(&s.class) == Some(kind))
                .unwrap();
            assert_eq!(owners.entries.len(), 2);
        }
        for other in [
            plan_file_exchange(&stage, &options, clock).unwrap(),
            plan_mssql_exchange(&stage, &options, clock).unwrap(),
        ] {
            assert_eq!(other.created_tables, first.created_tables);
            assert_eq!(other.initial_rows, first.initial_rows);
            assert_eq!(other.schema.to_text(), first.schema.to_text());
            assert_eq!(other.files, first.files);
        }
        let mut retained = stage;
        retained.files.insert(
            ibcmd_restructure::service_cache::EDS_FILE_OWNER_VECTOR.to_owned(),
            Vec::new(),
        );
        let error = plan_postgres_first(&retained, &options).unwrap_err();
        assert!(format!("{error:#}").contains("existing external source registry"));
    }
}

#[test]
fn existing_or_unrepresented_external_source_state_refused() {
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        schema::external_data_source_layout as layout,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for name in ["edb_unknown", "{b938cb6a-a220-433d-9459-39751741348c}"] {
            let mut stage = source(profile, 1, false);
            stage.files.insert(name.into(), Vec::new());
            let error = plan(&stage, &options).unwrap_err();
            assert!(
                format!("{error:#}").contains("existing external source registry"),
                "{error:#}"
            );
        }
        let mut stage = source(profile, 1, false);
        stage
            .staged_rows
            .insert(format!("{}.1", identity(0, 0)), deflate(b"{0}").unwrap());
        regenerate_versions(&mut stage);
        let error = plan(&stage, &options).unwrap_err();
        assert!(
            format!("{error:#}").contains("unmeasured auxiliary asset"),
            "{error:#}"
        );
        let original = source(profile, 2, false);
        for replacement in [
            identity(0, 1).to_string(),
            identity(1, 6).to_string(),
            identity(1, 0).to_string(),
            ibcmd_restructure::service_cache::ALL_REFERENCE_TYPE_SET.into(),
        ] {
            let owner = identity(0, 0).to_string();
            let mut stage = original.clone();
            let changed = String::from_utf8(inflate(&stage.staged_rows[&owner]).unwrap())
                .unwrap()
                .replace(&identity(0, 6).to_string(), &replacement);
            stage
                .staged_rows
                .insert(owner, deflate(changed.as_bytes()).unwrap());
            regenerate_versions(&mut stage);
            let error = plan(&stage, &options).unwrap_err();
            assert!(format!("{error:#}").contains("identity"), "{error:#}");
        }
        let mut nested = original.clone();
        let id = identity(0, 0).to_string();
        let mut tree = parse_row_strict(&inflate(&nested.staged_rows[&id]).unwrap()).unwrap();
        let collection = tree
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find_map(|node| match node {
                Brace::List(fields)
                    if fields.first().and_then(Brace::as_atom)
                        == Some(layout::EMPTY_COLLECTIONS[0]) =>
                {
                    Some(fields)
                }
                _ => None,
            })
            .unwrap();
        collection[1] = Brace::num(1);
        collection.push(Brace::atom(Uuid::from_u128(0x817ed5).to_string()));
        nested
            .staged_rows
            .insert(id, deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(&mut nested);
        assert!(
            plan(&nested, &options).is_err(),
            "unrepresented nested source accepted"
        );
        let mixed = source_with_additions(
            profile,
            false,
            None,
            false,
            None,
            SourceAdditions {
                external_sources: 1,
                enums: true,
                ..Default::default()
            },
        )
        .0;
        let error = plan(&mixed, &options).unwrap_err();
        assert!(
            format!("{error:#}").contains("unmeasured metadata cohort"),
            "{error:#}"
        );
    }
}

#[test]
fn existing_case_variant_external_parameter_relation_refused_at_admission() {
    use ibcmd_restructure::{
        brace::Brace,
        schema::{DbSchema, external_data_source_parameters_entry},
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for relation_name in ["ExtDataSrcPrms", "extdatasrcprms"] {
            // Synthetic empty relation: intentionally no corresponding DBNames allocation.
            let mut stage = source(profile, 1, false);
            let mut schema = DbSchema::parse_strict(&stage.schema).unwrap();
            let mut relation = external_data_source_parameters_entry(52).unwrap();
            relation.as_list_mut().unwrap()[0] = Brace::str(relation_name);
            schema.append_initial(relation).unwrap();
            stage.schema = schema.to_text();
            let error = plan(&stage, &options).expect_err("existing relation accepted");
            assert!(
                ibcmd_restructure_engine::restructure::bootstrap::plan_postgres_first(
                    &stage, &options
                )
                .is_err()
            );
            assert!(
                format!("{error:#}").contains("existing external parameter relation"),
                "{error:#}"
            );
        }
    }
}

#[test]
fn unmeasured_external_source_compatibility_refused_at_admission() {
    for (profile, compatibility) in [
        (BootstrapProfile::Platform83, "Version8_3_24"),
        (BootstrapProfile::Platform85, "Version8_3_27"),
    ] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let stage = source_with_additions(
            profile,
            false,
            None,
            false,
            None,
            SourceAdditions {
                external_sources: 1,
                compatibility_override: Some(compatibility),
                ..Default::default()
            },
        )
        .0;
        let error = plan(&stage, &options).expect_err("unmeasured compatibility accepted");
        assert!(
            ibcmd_restructure_engine::restructure::bootstrap::plan_postgres_first(&stage, &options)
                .is_err()
        );
        assert!(
            format!("{error:#}").contains("unmeasured external source compatibility"),
            "{error:#}"
        );
    }
}
