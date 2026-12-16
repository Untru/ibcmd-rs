use super::*;
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    initial::InitialDateTime,
    names::DbNames,
    service_cache::{DB_NAMES, EDS_FILE_OWNER_PREFIX, SI_SUFFIX, configuration_rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    plan_file_exchange, plan_mssql_exchange, plan_postgres_first,
};

fn clock() -> InitialDateTime {
    InitialDateTime::from_bcd([0x20, 0x26, 0x12, 3, 0x11, 0x42, 0]).unwrap()
}

#[derive(serde::Deserialize)]
struct Snapshot {
    services: BTreeMap<String, Vec<Part>>,
}

#[derive(serde::Deserialize)]
struct Part {
    name: String,
    part: u64,
    hex: String,
}

fn decode(rows: &[Part]) -> BTreeMap<String, Vec<u8>> {
    let mut result = BTreeMap::new();
    for row in rows {
        assert_eq!(row.part, 0);
        assert!(row.hex.is_ascii() && row.hex.len().is_multiple_of(2));
        let bytes = (0..row.hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&row.hex[i..i + 2], 16).unwrap())
            .collect();
        assert!(result.insert(row.name.clone(), bytes).is_none());
    }
    result
}

#[test]
#[ignore = "requires independent applied File service snapshots on both profiles"]
fn multiple_eds_file_owners_preserve_all_native_service_rows() -> anyhow::Result<()> {
    let base = PathBuf::from(std::env::var_os("IBCMD_TEST_FILE_MULTI_EDS").expect("fixture root"));
    for (build, profile, digest) in [
        (
            "8.3.27.2214",
            BootstrapProfile::Platform83,
            "ef5cf6af4f334a21db18252d99bf4edff294175f0015e73d453b3cf2f48b7b5e",
        ),
        (
            "8.5.1.1529",
            BootstrapProfile::Platform85,
            "2fa204e8c4810a685de63d7ab7160b0758ae489dafdb70763ae53dec4590a1a6",
        ),
    ] {
        let bytes = std::fs::read(base.join(build).join("applied.json"))?;
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
        let snapshot: Snapshot = serde_json::from_slice(&bytes)?;
        let mut staged_rows = decode(&snapshot.services["CONFIG"]);
        let mut expected = decode(&snapshot.services["PARAMS"]);
        expected.retain(|name, _| name == DB_NAMES || name.ends_with(SI_SUFFIX));
        assert_eq!(expected.len(), 17);
        let mut owners = decode(&snapshot.services["FILES"]);
        owners.retain(|name, _| name.starts_with(EDS_FILE_OWNER_PREFIX));
        assert_eq!(owners.len(), 12);

        // The captured empty File has 52 service names, preceding virtual tables.
        let mut names = DbNames::parse(&inflate_complete_row(&expected[DB_NAMES])?)?;
        names.entries.retain(|entry| entry.number <= 52);
        names.max = 52;
        assert_eq!(names.entries.len(), 52);
        staged_rows.remove(configuration_rows::VERSIONS);
        let keys = staged_rows.keys().cloned().collect::<Vec<_>>();
        staged_rows.insert(
            configuration_rows::VERSIONS.to_owned(),
            deflate(&root::versions_row(&keys, || Uuid::new_v4().to_string()))?,
        );
        let mut input = BootstrapInput {
            active_rows: BTreeMap::new(),
            staged_rows,
            params: BTreeMap::from([(DB_NAMES.into(), names.to_row()?)]),
            files: BTreeMap::new(),
            schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
        };
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        assert!(plan(&input, &opts).is_err());
        assert!(
            ibcmd_restructure_engine::restructure::bootstrap::plan_postgres_recovery(&input, &opts)
                .is_err()
        );
        for actual in [
            plan_file_exchange(&input, &opts, clock())?,
            plan_mssql_exchange(&input, &opts, clock())?,
            plan_postgres_first(&input, &opts)?,
        ] {
            let mut expected = expected.clone();
            let mut owners = owners.clone();
            let mut comparisons = 0;
            for (target, rows) in [
                (&mut expected, &actual.params),
                (&mut owners, &actual.files),
            ] {
                for row in rows {
                    if let Some(bytes) = target.remove(&row.name) {
                        assert_eq!(
                            Sha256::digest(inflate_complete_row(&row.bytes)?),
                            Sha256::digest(inflate_complete_row(&bytes)?),
                            "{build} {}",
                            row.name
                        );
                        comparisons += 1;
                    } else {
                        assert!(
                            !row.name.starts_with(EDS_FILE_OWNER_PREFIX)
                                && !row.name.ends_with(SI_SUFFIX)
                                && row.name != DB_NAMES
                        );
                    }
                }
                assert!(target.is_empty());
            }
            assert_eq!(comparisons, 29);
        }
        // Independently loaded CF rows must take the same validation path as
        // XML. A Resource and Dimension share a column despite different tags.
        for (object, old, replacement) in [
            (
                "02d5db5a-ef68-566e-8ad7-1501a327481b",
                "CovResource",
                "covdimension",
            ),
            (
                "4c7e8b2f-5de7-5e8c-ab9d-245bd3b456be",
                "CovField",
                "MEMBER_UNIQUE_NAME",
            ),
            (
                "4c7e8b2f-5de7-5e8c-ab9d-245bd3b456be",
                "CovField",
                "parent_unique_name",
            ),
        ] {
            let row = input.staged_rows.get_mut(object).unwrap();
            let original = row.clone();
            let text = String::from_utf8(inflate_complete_row(row)?)?;
            let edited = text.replace(&format!("\"{old}\""), &format!("\"{replacement}\""));
            assert_ne!(text, edited);
            *row = deflate(edited.as_bytes())?;
            for plan in [
                plan_file_exchange(&input, &opts, clock()),
                plan_mssql_exchange(&input, &opts, clock()),
                plan_postgres_first(&input, &opts),
            ] {
                let failure = plan.expect_err("projected column collision accepted");
                let diagnostic = format!("{failure:#}");
                assert!(
                    diagnostic.contains("ambiguous EDS projected column name"),
                    "{diagnostic}"
                );
            }
            input.staged_rows.insert(object.to_string(), original);
        }
        // A type's value ID cannot reuse a non-module section of Configuration.
        let owner = "aec490cd-e283-58f4-817b-202c949beef1";
        let value = "24568534-aa54-5004-8419-e1ec6bb5f702";
        let section = match profile {
            BootstrapProfile::Platform83 => "114a3176-e483-4480-8856-321a560e3a21",
            BootstrapProfile::Platform85 => "e21fd8e3-f459-44c9-9fba-daf147554cc4",
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
        };
        let original = input.staged_rows[owner].clone();
        let text = String::from_utf8(inflate_complete_row(&original)?)?;
        let edited = text.replace(value, section);
        assert_ne!(text, edited);
        input
            .staged_rows
            .insert(owner.to_owned(), deflate(edited.as_bytes())?);
        for plan in [
            plan_file_exchange(&input, &opts, clock()),
            plan_mssql_exchange(&input, &opts, clock()),
            plan_postgres_first(&input, &opts),
        ] {
            let Err(failure) = plan else {
                panic!("section alias accepted");
            };
            let diagnostic = format!("{failure:#}");
            assert!(
                diagnostic.contains("generated type identity aliases"),
                "{diagnostic}"
            );
        }
        input.staged_rows.insert(owner.to_owned(), original);
        // A missing descriptor must fail even with an internally consistent versions row.
        let omitted = "2f441b89-e78b-5f9b-9082-d752312c92bb";
        assert!(input.staged_rows.remove(omitted).is_some());
        input.staged_rows.remove(configuration_rows::VERSIONS);
        let remaining = input.staged_rows.keys().cloned().collect::<Vec<_>>();
        input.staged_rows.insert(
            configuration_rows::VERSIONS.to_owned(),
            deflate(&root::versions_row(&remaining, || {
                Uuid::new_v4().to_string()
            }))?,
        );
        assert!(plan_file_exchange(&input, &opts, clock()).is_err());
        assert!(plan_mssql_exchange(&input, &opts, clock()).is_err());
        assert!(plan_postgres_first(&input, &opts).is_err());
    }
    Ok(())
}
